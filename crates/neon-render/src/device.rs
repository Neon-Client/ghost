use std::collections::BTreeSet;

use crate::{
    backend::Backend,
    buffer::{Buffer, BufferDescriptor, BufferUsage},
    command::{
        CommandEncoder, ImageCopyTexture, TextureDataLayout, validate_linear_layout,
        validate_texture_region,
    },
    error::{
        Error, Label, PipelineError, ResourceError, SamplerError, TextureError, TimestampError,
        check_range,
    },
    external::{ExternalContext, ExternalRenderTargetDescriptor, ExternalTextureDescriptor},
    pipeline::{
        BindingLayout, ComputePipeline, ComputePipelineDescriptor, MAX_COLOR_TARGETS,
        RenderPipeline, RenderPipelineDescriptor, VertexBufferLayout,
    },
    query::{MIN_TIMESTAMP_COUNT, TimestampQueryPool, TimestampQueryPoolDescriptor},
    sampler::{Sampler, SamplerDescriptor},
    shader::{SPIRV_MAGIC, ShaderModule, ShaderModuleDescriptor, ShaderStage, infer_vertex_layout},
    texture::{
        Extent3d, Texture, TextureDescriptor, TextureDimension, TextureFormat, TextureUsage,
        TextureView,
    },
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceDescriptor<'a> {
    pub label: Option<&'a str>,
    pub debug: bool,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum GraphicsApi {
    Vulkan,
    OpenGl,
}

#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub struct DeviceInfo {
    pub api: GraphicsApi,
    pub renderer: String,
    pub vendor: String,
    pub version: String,
}

#[derive(Debug)]
pub struct Device<B: Backend> {
    raw: B::Device,
    label: Label,
    debug: bool,
    info: DeviceInfo,
}

impl Default for DeviceDescriptor<'_> {
    fn default() -> Self {
        Self {
            label: None,
            debug: true,
        }
    }
}

impl<B: Backend> Device<B> {
    pub fn new(
        context: ExternalContext,
        descriptor: &DeviceDescriptor<'_>,
    ) -> Result<Self, Error<B>> {
        require_api::<B>(context.api())?;

        let raw = B::create_device(context, descriptor).map_err(Error::Backend)?;
        let info = B::device_info(&raw);

        Ok(Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            debug: descriptor.debug,
            info,
        })
    }

    pub fn raw(&self) -> &B::Device {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn debug(&self) -> bool {
        self.debug
    }

    pub fn info(&self) -> &DeviceInfo {
        &self.info
    }

    pub fn supports_timestamp_queries(&self) -> bool {
        B::supports_timestamp_queries(&self.raw)
    }

    pub fn create_buffer(&self, descriptor: &BufferDescriptor<'_>) -> Result<Buffer<B>, Error<B>> {
        let label = || descriptor.label.map(str::to_owned);

        if descriptor.size == 0 {
            return Err(ResourceError::ZeroSize { label: label() }.into());
        }

        if descriptor.usage.is_empty() {
            return Err(ResourceError::EmptyUsage { label: label() }.into());
        }

        let raw = B::create_buffer(&self.raw, descriptor).map_err(Error::Backend)?;

        Ok(Buffer::new(raw, descriptor))
    }

    pub fn create_texture(
        &self,
        descriptor: &TextureDescriptor<'_>,
    ) -> Result<Texture<B>, Error<B>> {
        validate_texture_shape(
            descriptor.label,
            descriptor.size,
            descriptor.mip_levels,
            descriptor.dimension,
            descriptor.usage,
        )?;

        let raw = B::create_texture(&self.raw, descriptor).map_err(Error::Backend)?;

        Ok(Texture::new(raw, descriptor))
    }

    pub fn create_sampler(
        &self,
        descriptor: &SamplerDescriptor<'_>,
    ) -> Result<Sampler<B>, Error<B>> {
        let (min, max) = (descriptor.lod_min_clamp, descriptor.lod_max_clamp);

        if min.is_nan() || max.is_nan() || min < 0.0 || min > max {
            return Err(SamplerError::InvalidLodRange { min, max }.into());
        }

        if descriptor.max_anisotropy == 0 {
            return Err(SamplerError::InvalidAnisotropy {
                value: descriptor.max_anisotropy,
            }
            .into());
        }

        let raw = B::create_sampler(&self.raw, descriptor).map_err(Error::Backend)?;

        Ok(Sampler::new(raw, descriptor))
    }

    pub fn create_shader_module(
        &self,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> Result<ShaderModule<B>, Error<B>> {
        if !descriptor.stage.is_single() {
            return Err(PipelineError::InvalidShaderStage {
                stage: descriptor.stage,
            }
            .into());
        }

        if descriptor.entry_point.is_empty() {
            return Err(PipelineError::EmptyEntryPoint.into());
        }

        let magic = descriptor.spirv.first().copied();

        if magic != Some(SPIRV_MAGIC) {
            return Err(PipelineError::InvalidSpirv { found: magic }.into());
        }

        if descriptor.hlsl.trim().is_empty() {
            return Err(PipelineError::EmptyHlsl.into());
        }

        let raw = B::create_shader_module(&self.raw, descriptor).map_err(Error::Backend)?;

        Ok(ShaderModule::new(raw, descriptor))
    }

    pub fn create_render_pipeline(
        &self,
        descriptor: &RenderPipelineDescriptor<'_, B>,
    ) -> Result<RenderPipeline<B>, Error<B>> {
        require_stage::<B>(descriptor.vertex, ShaderStage::VERTEX)?;

        if let Some(fragment) = descriptor.fragment {
            require_stage::<B>(fragment, ShaderStage::FRAGMENT)?;
        }

        let count = descriptor.color_targets.len();

        if count > MAX_COLOR_TARGETS {
            return Err(PipelineError::TooManyColorTargets {
                count,
                max: MAX_COLOR_TARGETS,
            }
            .into());
        }

        if let Some(target) = descriptor
            .color_targets
            .iter()
            .find(|target| !target.format.is_color())
        {
            return Err(TextureError::NotColorFormat {
                format: target.format,
            }
            .into());
        }

        validate_depth_target::<B>(descriptor)?;

        let mut modules = vec![descriptor.vertex];

        modules.extend(descriptor.fragment);

        let layout = BindingLayout::from_modules(&modules)?;
        let vertex_buffers = resolve_vertex_buffers(descriptor)?;

        let raw = B::create_render_pipeline(&self.raw, descriptor, &layout, &vertex_buffers)
            .map_err(Error::Backend)?;

        Ok(RenderPipeline::new(raw, descriptor, layout))
    }

    pub fn create_compute_pipeline(
        &self,
        descriptor: &ComputePipelineDescriptor<'_, B>,
    ) -> Result<ComputePipeline<B>, Error<B>> {
        require_stage::<B>(descriptor.module, ShaderStage::COMPUTE)?;

        let layout = BindingLayout::from_modules(&[descriptor.module])?;
        let raw =
            B::create_compute_pipeline(&self.raw, descriptor, &layout).map_err(Error::Backend)?;

        Ok(ComputePipeline::new(raw, descriptor, layout))
    }

    pub fn create_timestamp_query_pool(
        &self,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> Result<TimestampQueryPool<B>, Error<B>> {
        if descriptor.count < MIN_TIMESTAMP_COUNT {
            return Err(TimestampError::CountTooSmall {
                count: descriptor.count,
            }
            .into());
        }

        if !self.supports_timestamp_queries() {
            return Err(TimestampError::Unsupported.into());
        }

        let raw = B::create_timestamp_query_pool(&self.raw, descriptor).map_err(Error::Backend)?;

        Ok(TimestampQueryPool::new(raw, descriptor))
    }

    pub fn create_command_encoder(&self) -> Result<CommandEncoder<'_, B>, Error<B>> {
        let raw = B::create_command_encoder(&self.raw).map_err(Error::Backend)?;

        Ok(CommandEncoder::new(self, raw))
    }

    pub fn wrap_external_texture(
        &self,
        descriptor: &ExternalTextureDescriptor<'_>,
    ) -> Result<Texture<B>, Error<B>> {
        require_api::<B>(descriptor.handle.api())?;
        validate_texture_shape(
            descriptor.label,
            descriptor.size,
            descriptor.mip_levels,
            descriptor.dimension,
            descriptor.usage,
        )?;

        let raw = B::wrap_external_texture(&self.raw, descriptor).map_err(Error::Backend)?;
        let shape = TextureDescriptor {
            label: descriptor.label,
            size: descriptor.size,
            mip_levels: descriptor.mip_levels,
            format: descriptor.format,
            dimension: descriptor.dimension,
            usage: descriptor.usage,
        };

        Ok(Texture::new(raw, &shape))
    }

    pub fn wrap_external_render_target(
        &self,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> Result<TextureView<B>, Error<B>> {
        require_api::<B>(descriptor.handle.api())?;

        let size = Extent3d::d2(descriptor.width, descriptor.height);

        if size.is_empty() {
            return Err(ResourceError::ZeroExtent {
                label: descriptor.label.map(str::to_owned),
                extent: size,
            }
            .into());
        }

        if !descriptor.format.is_color() {
            return Err(TextureError::NotColorFormat {
                format: descriptor.format,
            }
            .into());
        }

        let raw = B::wrap_external_render_target(&self.raw, descriptor).map_err(Error::Backend)?;

        Ok(TextureView::external(
            raw,
            descriptor.label,
            descriptor.format,
            size,
        ))
    }

    pub fn write_buffer(
        &self,
        buffer: &Buffer<B>,
        offset: u64,
        data: &[u8],
    ) -> Result<(), Error<B>> {
        buffer.require_gpu_use(BufferUsage::COPY_DST)?;

        let len = data.len() as u64;

        check_range(offset, len, buffer.size())?;

        B::write_buffer(&self.raw, buffer.raw(), offset, data).map_err(Error::Backend)
    }

    pub fn write_texture(
        &self,
        destination: &ImageCopyTexture<'_, B>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> Result<(), Error<B>> {
        destination.texture.require_usage(TextureUsage::COPY_DST)?;

        validate_texture_region(destination, size)?;
        validate_linear_layout::<B>(
            destination.texture.format(),
            layout,
            size,
            data.len() as u64,
        )?;

        B::write_texture(&self.raw, destination, data, layout, size).map_err(Error::Backend)
    }
}

fn require_api<B: Backend>(actual: GraphicsApi) -> Result<(), Error<B>> {
    if actual == B::API {
        return Ok(());
    }

    Err(Error::ApiMismatch {
        expected: B::API,
        actual,
    })
}

fn require_stage<B: Backend>(
    module: &ShaderModule<B>,
    expected: ShaderStage,
) -> Result<(), Error<B>> {
    if module.stage() == expected {
        return Ok(());
    }

    Err(PipelineError::StageMismatch {
        expected,
        actual: module.stage(),
    }
    .into())
}

fn validate_texture_shape<B: Backend>(
    label: Option<&str>,
    size: Extent3d,
    mip_levels: u32,
    dimension: TextureDimension,
    usage: TextureUsage,
) -> Result<(), Error<B>> {
    let label = || label.map(str::to_owned);

    if size.is_empty() {
        return Err(ResourceError::ZeroExtent {
            label: label(),
            extent: size,
        }
        .into());
    }

    if usage.is_empty() {
        return Err(ResourceError::EmptyUsage { label: label() }.into());
    }

    let max = size.max_mip_levels(dimension);

    if mip_levels == 0 || mip_levels > max {
        return Err(TextureError::InvalidMipLevelCount {
            count: mip_levels,
            max,
        }
        .into());
    }

    Ok(())
}

fn validate_depth_target<B: Backend>(
    descriptor: &RenderPipelineDescriptor<'_, B>,
) -> Result<(), Error<B>> {
    match (descriptor.depth, descriptor.depth_format) {
        (Some(_), None) => Err(TextureError::MissingDepthFormat.into()),

        (_, Some(format)) if !format.is_depth() => {
            Err(TextureError::NotDepthFormat { format }.into())
        }

        _ => Ok(()),
    }
}

fn resolve_vertex_buffers<B: Backend>(
    descriptor: &RenderPipelineDescriptor<'_, B>,
) -> Result<Vec<VertexBufferLayout>, Error<B>> {
    let reflection = descriptor.vertex.reflection();
    let buffers = if descriptor.vertex_buffers.is_empty() {
        infer_vertex_layout(reflection)?
    } else {
        descriptor.vertex_buffers.to_vec()
    };

    let fed_locations: BTreeSet<u32> = buffers
        .iter()
        .flat_map(|buffer| buffer.attributes.iter())
        .map(|attribute| attribute.shader_location)
        .collect();
    let missing = reflection
        .vertex_inputs
        .iter()
        .find(|input| !fed_locations.contains(&input.location));

    if let Some(input) = missing {
        return Err(PipelineError::MissingVertexAttribute {
            location: input.location,
        }
        .into());
    }

    Ok(buffers)
}

pub(crate) fn require_format_match<B: Backend>(
    src: TextureFormat,
    dst: TextureFormat,
) -> Result<(), Error<B>> {
    if src == dst {
        return Ok(());
    }

    Err(TextureError::FormatMismatch { src, dst }.into())
}
