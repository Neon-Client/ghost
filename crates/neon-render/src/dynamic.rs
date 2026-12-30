use std::{any::Any, ops::Range, sync::Arc};

use crate::{
    backend::Backend,
    buffer::{Buffer as HalBuffer, BufferDescriptor, BufferSlice as HalBufferSlice},
    command::{
        ColorAttachment as HalColorAttachment, CommandEncoder as HalCommandEncoder,
        DEFAULT_CLEAR_COLOR, ImageCopyTexture as HalImageCopyTexture, LoadOp,
        RenderPass as HalRenderPass, RenderPassDescriptor as HalRenderPassDescriptor, ScissorRect,
        StoreOp, TextureDataLayout,
    },
    device::{Device as HalDevice, DeviceDescriptor, DeviceInfo},
    external::{ExternalContext, ExternalRenderTargetDescriptor},
    memory::IndexFormat,
    pipeline::{
        ColorTargetState, DepthState, PrimitiveState, RenderPipeline as HalRenderPipeline,
        RenderPipelineDescriptor as HalRenderPipelineDescriptor, VertexBufferLayout,
    },
    query::{
        TimestampQueryPool as HalTimestampQueryPool, TimestampQueryPoolDescriptor, TimestampState,
        TimestampWrites as HalTimestampWrites,
    },
    sampler::{Sampler as HalSampler, SamplerDescriptor},
    shader::{ShaderModule as HalShaderModule, ShaderModuleDescriptor, ShaderStage},
    texture::{
        Extent3d, Origin3d, Texture as HalTexture, TextureAspect, TextureDescriptor, TextureFormat,
        TextureView as HalTextureView,
    },
};

#[derive(Debug, thiserror::Error)]
#[error("resource belongs to a different backend than the device")]
pub struct BackendMismatch;

#[derive(Debug)]
pub struct Error {
    source: Box<dyn std::error::Error + Send + Sync + 'static>,
}

pub trait TextureApi: Any {
    fn format(&self) -> TextureFormat;
    fn create_default_view(&self) -> Result<TextureView, Error>;
}

pub struct Buffer(Arc<dyn Any>);

pub struct Sampler(Arc<dyn Any>);

pub struct ShaderModule(Arc<dyn Any>);

pub struct RenderPipeline(Arc<dyn Any>);

pub struct TextureView(Arc<dyn Any>);

pub struct Texture(Arc<dyn TextureApi>);

#[derive(Clone, Copy)]
pub struct BufferSlice<'a> {
    buffer: &'a Buffer,
    offset: u64,
    size: Option<u64>,
}

pub struct ColorAttachment<'a> {
    pub view: &'a TextureView,
    pub load: LoadOp,
    pub store: StoreOp,
    pub clear_color: [f32; 4],
}

pub struct RenderPassDescriptor<'a> {
    pub label: Option<&'a str>,
    pub color_attachments: &'a [ColorAttachment<'a>],
    pub timestamp_writes: Option<TimestampWrites<'a>>,
}

pub struct RenderPipelineDescriptor<'a> {
    pub label: Option<&'a str>,
    pub vertex: &'a ShaderModule,
    pub fragment: Option<&'a ShaderModule>,
    pub primitive: PrimitiveState,
    pub depth: Option<DepthState>,
    pub depth_format: Option<TextureFormat>,
    pub color_targets: &'a [ColorTargetState],
    pub vertex_buffers: &'a [VertexBufferLayout],
}

pub struct ImageCopyTexture<'a> {
    pub texture: &'a Texture,
    pub mip_level: u32,
    pub origin: Origin3d,
    pub aspect: TextureAspect,
}

pub trait TimestampQueryPoolApi: Any {
    fn count(&self) -> u32;

    fn state(&self) -> TimestampState;

    fn try_read_elapsed_ms(
        &self,
        first_query: u32,
        pair_count: u32,
        milliseconds: &mut [f64],
    ) -> Result<bool, Error>;
}

pub struct TimestampQueryPool(Arc<dyn TimestampQueryPoolApi>);

#[derive(Clone, Copy)]
pub struct TimestampWrites<'a> {
    pub pool: &'a TimestampQueryPool,
    pub beginning_index: u32,
    pub end_index: u32,
}

pub trait DeviceApi: Any {
    fn info(&self) -> &DeviceInfo;

    fn create_buffer(&self, descriptor: &BufferDescriptor<'_>) -> Result<Buffer, Error>;

    fn create_texture(&self, descriptor: &TextureDescriptor<'_>) -> Result<Texture, Error>;

    fn create_sampler(&self, descriptor: &SamplerDescriptor<'_>) -> Result<Sampler, Error>;

    fn create_shader_module(
        &self,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> Result<ShaderModule, Error>;

    fn create_render_pipeline(
        &self,
        descriptor: &RenderPipelineDescriptor<'_>,
    ) -> Result<RenderPipeline, Error>;
    fn create_command_encoder(&self) -> Result<CommandEncoder<'_>, Error>;

    fn create_timestamp_query_pool(
        &self,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> Result<TimestampQueryPool, Error>;

    fn write_buffer(&self, buffer: &Buffer, offset: u64, data: &[u8]) -> Result<(), Error>;

    fn write_texture(
        &self,
        destination: &ImageCopyTexture<'_>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> Result<(), Error>;

    fn wrap_external_render_target(
        &self,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> Result<TextureView, Error>;

    fn supports_timestamp_queries(&self) -> bool;
}

pub struct Device(Arc<dyn DeviceApi>);

pub trait CommandEncoderApi {
    fn begin_render_pass<'p>(
        &'p mut self,
        descriptor: &RenderPassDescriptor<'_>,
    ) -> Result<RenderPass<'p>, Error>;

    fn copy_render_target_to_texture(
        &mut self,
        src: &TextureView,
        dst: &Texture,
    ) -> Result<(), Error>;

    fn reset_timestamps(&mut self, pool: &TimestampQueryPool) -> Result<(), Error>;

    fn resolve_timestamps(&mut self, pool: &TimestampQueryPool) -> Result<(), Error>;

    fn submit(self: Box<Self>) -> Result<(), Error>;
}

pub struct CommandEncoder<'d>(Box<dyn CommandEncoderApi + 'd>);

pub trait RenderPassApi {
    fn set_pipeline(&mut self, pipeline: &RenderPipeline) -> Result<(), Error>;

    fn set_push_constants(
        &mut self,
        stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) -> Result<(), Error>;

    fn bind_uniform_buffer(&mut self, name: &str, slice: BufferSlice<'_>) -> Result<(), Error>;

    fn bind_sampler(&mut self, name: &str, sampler: &Sampler) -> Result<(), Error>;

    fn bind_texture(&mut self, name: &str, view: &TextureView) -> Result<(), Error>;

    fn set_vertex_buffer(&mut self, slot: u32, buffer: &Buffer, offset: u64) -> Result<(), Error>;

    fn set_index_buffer(
        &mut self,
        buffer: &Buffer,
        format: IndexFormat,
        offset: u64,
    ) -> Result<(), Error>;

    fn set_scissor(&mut self, scissor: &ScissorRect) -> Result<(), Error>;

    fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) -> Result<(), Error>;

    fn draw_indexed(
        &mut self,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> Result<(), Error>;

    fn push_debug_group(&mut self, label: &str);

    fn pop_debug_group(&mut self);
}

pub struct RenderPass<'e>(Box<dyn RenderPassApi + 'e>);

impl std::fmt::Display for Error {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.source.fmt(formatter)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.source.as_ref())
    }
}

impl From<BackendMismatch> for Error {
    fn from(error: BackendMismatch) -> Self {
        Self {
            source: Box::new(error),
        }
    }
}

impl<B: Backend> From<crate::error::Error<B>> for Error {
    fn from(error: crate::error::Error<B>) -> Self {
        Self {
            source: Box::new(error),
        }
    }
}

impl<B: Backend> TextureApi for HalTexture<B> {
    fn format(&self) -> TextureFormat {
        HalTexture::format(self)
    }

    fn create_default_view(&self) -> Result<TextureView, Error> {
        Ok(TextureView(Arc::new(HalTexture::create_default_view(
            self,
        )?)))
    }
}

impl Buffer {
    pub fn whole(&self) -> BufferSlice<'_> {
        BufferSlice {
            buffer: self,
            offset: 0,
            size: None,
        }
    }

    pub fn slice(&self, offset: u64, size: u64) -> BufferSlice<'_> {
        BufferSlice {
            buffer: self,
            offset,
            size: Some(size),
        }
    }

    fn hal<B: Backend>(&self) -> Result<&HalBuffer<B>, Error> {
        downcast(&*self.0)
    }
}

impl BufferSlice<'_> {
    fn hal<B: Backend>(&self) -> Result<HalBufferSlice<'_, B>, Error> {
        let buffer = self.buffer.hal::<B>()?;

        match self.size {
            Some(size) => Ok(buffer.slice(self.offset, size)?),
            None => Ok(buffer.whole()),
        }
    }
}

impl Sampler {
    fn hal<B: Backend>(&self) -> Result<&HalSampler<B>, Error> {
        downcast(&*self.0)
    }
}

impl ShaderModule {
    fn hal<B: Backend>(&self) -> Result<&HalShaderModule<B>, Error> {
        downcast(&*self.0)
    }
}

impl RenderPipeline {
    fn hal<B: Backend>(&self) -> Result<&HalRenderPipeline<B>, Error> {
        downcast(&*self.0)
    }
}

impl TextureView {
    fn hal<B: Backend>(&self) -> Result<&HalTextureView<B>, Error> {
        downcast(&*self.0)
    }
}

impl Texture {
    fn hal<B: Backend>(&self) -> Result<&HalTexture<B>, Error> {
        downcast(&*self.0)
    }
}

impl<'a> ColorAttachment<'a> {
    pub fn new(view: &'a TextureView) -> Self {
        Self::clear_store(view, DEFAULT_CLEAR_COLOR)
    }

    pub fn load_store(view: &'a TextureView) -> Self {
        Self {
            load: LoadOp::Load,
            ..Self::new(view)
        }
    }

    pub fn clear_store(view: &'a TextureView, clear_color: [f32; 4]) -> Self {
        Self {
            view,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear_color,
        }
    }
}

impl<'a> RenderPassDescriptor<'a> {
    pub fn new(color_attachments: &'a [ColorAttachment<'a>]) -> Self {
        Self {
            label: None,
            color_attachments,
            timestamp_writes: None,
        }
    }
}

impl<'a> RenderPipelineDescriptor<'a> {
    pub fn new(vertex: &'a ShaderModule, fragment: Option<&'a ShaderModule>) -> Self {
        Self {
            label: None,
            vertex,
            fragment,
            primitive: PrimitiveState::default(),
            depth: None,
            depth_format: None,
            color_targets: &[],
            vertex_buffers: &[],
        }
    }
}

impl<'a> ImageCopyTexture<'a> {
    pub fn new(texture: &'a Texture) -> Self {
        Self {
            texture,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: texture.format().aspect(),
        }
    }
}

impl<B: Backend> TimestampQueryPoolApi for HalTimestampQueryPool<B> {
    fn count(&self) -> u32 {
        HalTimestampQueryPool::count(self)
    }

    fn state(&self) -> TimestampState {
        HalTimestampQueryPool::state(self)
    }

    fn try_read_elapsed_ms(
        &self,
        first_query: u32,
        pair_count: u32,
        milliseconds: &mut [f64],
    ) -> Result<bool, Error> {
        Ok(HalTimestampQueryPool::try_read_elapsed_ms(
            self,
            first_query,
            pair_count,
            milliseconds,
        )?)
    }
}

impl TimestampQueryPool {
    fn hal<B: Backend>(&self) -> Result<&HalTimestampQueryPool<B>, Error> {
        downcast(&*self.0)
    }
}

impl<B: Backend> DeviceApi for HalDevice<B> {
    fn info(&self) -> &DeviceInfo {
        HalDevice::info(self)
    }

    fn create_buffer(&self, descriptor: &BufferDescriptor<'_>) -> Result<Buffer, Error> {
        Ok(Buffer(Arc::new(HalDevice::create_buffer(
            self, descriptor,
        )?)))
    }

    fn create_texture(&self, descriptor: &TextureDescriptor<'_>) -> Result<Texture, Error> {
        Ok(Texture(Arc::new(HalDevice::create_texture(
            self, descriptor,
        )?)))
    }

    fn create_sampler(&self, descriptor: &SamplerDescriptor<'_>) -> Result<Sampler, Error> {
        Ok(Sampler(Arc::new(HalDevice::create_sampler(
            self, descriptor,
        )?)))
    }

    fn create_shader_module(
        &self,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> Result<ShaderModule, Error> {
        Ok(ShaderModule(Arc::new(HalDevice::create_shader_module(
            self, descriptor,
        )?)))
    }

    fn create_render_pipeline(
        &self,
        descriptor: &RenderPipelineDescriptor<'_>,
    ) -> Result<RenderPipeline, Error> {
        let vertex = descriptor.vertex.hal::<B>()?;
        let fragment = match descriptor.fragment {
            Some(fragment) => Some(fragment.hal::<B>()?),
            None => None,
        };

        let hal = HalRenderPipelineDescriptor {
            label: descriptor.label,
            vertex,
            fragment,
            primitive: descriptor.primitive,
            depth: descriptor.depth,
            depth_format: descriptor.depth_format,
            color_targets: descriptor.color_targets,
            vertex_buffers: descriptor.vertex_buffers,
        };

        Ok(RenderPipeline(Arc::new(HalDevice::create_render_pipeline(
            self, &hal,
        )?)))
    }

    fn create_command_encoder(&self) -> Result<CommandEncoder<'_>, Error> {
        Ok(CommandEncoder(Box::new(HalDevice::create_command_encoder(
            self,
        )?)))
    }

    fn create_timestamp_query_pool(
        &self,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> Result<TimestampQueryPool, Error> {
        Ok(TimestampQueryPool(Arc::new(
            HalDevice::create_timestamp_query_pool(self, descriptor)?,
        )))
    }

    fn write_buffer(&self, buffer: &Buffer, offset: u64, data: &[u8]) -> Result<(), Error> {
        Ok(HalDevice::write_buffer(
            self,
            buffer.hal::<B>()?,
            offset,
            data,
        )?)
    }

    fn write_texture(
        &self,
        destination: &ImageCopyTexture<'_>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> Result<(), Error> {
        let texture = destination.texture.hal::<B>()?;
        let hal = HalImageCopyTexture {
            texture,
            mip_level: destination.mip_level,
            origin: destination.origin,
            aspect: destination.aspect,
        };

        Ok(HalDevice::write_texture(self, &hal, data, layout, size)?)
    }

    fn wrap_external_render_target(
        &self,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> Result<TextureView, Error> {
        Ok(TextureView(Arc::new(
            HalDevice::wrap_external_render_target(self, descriptor)?,
        )))
    }

    fn supports_timestamp_queries(&self) -> bool {
        HalDevice::supports_timestamp_queries(self)
    }
}

impl Device {
    pub fn new<B: Backend>(
        context: ExternalContext,
        descriptor: &DeviceDescriptor<'_>,
    ) -> Result<Self, Error> {
        Ok(Self(Arc::new(HalDevice::<B>::new(context, descriptor)?)))
    }

    pub fn from_hal<B: Backend>(device: HalDevice<B>) -> Self {
        Self(Arc::new(device))
    }

    pub fn hal<B: Backend>(&self) -> Option<&HalDevice<B>> {
        (&*self.0 as &dyn Any).downcast_ref()
    }
}

impl<'d, B: Backend> CommandEncoderApi for HalCommandEncoder<'d, B> {
    fn begin_render_pass<'p>(
        &'p mut self,
        descriptor: &RenderPassDescriptor<'_>,
    ) -> Result<RenderPass<'p>, Error> {
        let color_attachments = descriptor
            .color_attachments
            .iter()
            .map(|attachment| {
                Ok(HalColorAttachment {
                    view: attachment.view.hal::<B>()?,
                    load: attachment.load,
                    store: attachment.store,
                    clear_color: attachment.clear_color,
                })
            })
            .collect::<Result<Vec<_>, Error>>()?;

        let timestamp_writes = match &descriptor.timestamp_writes {
            Some(writes) => Some(HalTimestampWrites {
                pool: writes.pool.hal::<B>()?,
                beginning_index: writes.beginning_index,
                end_index: writes.end_index,
            }),
            None => None,
        };

        let hal = HalRenderPassDescriptor {
            label: descriptor.label,
            color_attachments: &color_attachments,
            depth_attachment: None,
            timestamp_writes,
        };

        Ok(RenderPass(Box::new(HalCommandEncoder::begin_render_pass(
            self, &hal,
        )?)))
    }

    fn copy_render_target_to_texture(
        &mut self,
        src: &TextureView,
        dst: &Texture,
    ) -> Result<(), Error> {
        Ok(HalCommandEncoder::copy_render_target_to_texture(
            self,
            src.hal::<B>()?,
            dst.hal::<B>()?,
        )?)
    }

    fn reset_timestamps(&mut self, pool: &TimestampQueryPool) -> Result<(), Error> {
        Ok(HalCommandEncoder::reset_timestamps(self, pool.hal::<B>()?)?)
    }

    fn resolve_timestamps(&mut self, pool: &TimestampQueryPool) -> Result<(), Error> {
        Ok(HalCommandEncoder::resolve_timestamps(
            self,
            pool.hal::<B>()?,
        )?)
    }

    fn submit(self: Box<Self>) -> Result<(), Error> {
        Ok((*self).submit()?)
    }
}

impl CommandEncoder<'_> {
    pub fn submit(self) -> Result<(), Error> {
        self.0.submit()
    }
}

impl<B: Backend> RenderPassApi for HalRenderPass<'_, B> {
    fn set_pipeline(&mut self, pipeline: &RenderPipeline) -> Result<(), Error> {
        Ok(HalRenderPass::set_pipeline(self, pipeline.hal::<B>()?)?)
    }

    fn set_push_constants(
        &mut self,
        stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) -> Result<(), Error> {
        Ok(HalRenderPass::set_push_constants(
            self, stages, offset, data,
        )?)
    }

    fn bind_uniform_buffer(&mut self, name: &str, slice: BufferSlice<'_>) -> Result<(), Error> {
        Ok(HalRenderPass::bind_uniform_buffer(
            self,
            name,
            slice.hal::<B>()?,
        )?)
    }

    fn bind_sampler(&mut self, name: &str, sampler: &Sampler) -> Result<(), Error> {
        Ok(HalRenderPass::bind_sampler(
            self,
            name,
            sampler.hal::<B>()?,
        )?)
    }

    fn bind_texture(&mut self, name: &str, view: &TextureView) -> Result<(), Error> {
        Ok(HalRenderPass::bind_texture(self, name, view.hal::<B>()?)?)
    }

    fn set_vertex_buffer(&mut self, slot: u32, buffer: &Buffer, offset: u64) -> Result<(), Error> {
        Ok(HalRenderPass::set_vertex_buffer(
            self,
            slot,
            buffer.hal::<B>()?,
            offset,
        )?)
    }

    fn set_index_buffer(
        &mut self,
        buffer: &Buffer,
        format: IndexFormat,
        offset: u64,
    ) -> Result<(), Error> {
        Ok(HalRenderPass::set_index_buffer(
            self,
            buffer.hal::<B>()?,
            format,
            offset,
        )?)
    }

    fn set_scissor(&mut self, scissor: &ScissorRect) -> Result<(), Error> {
        Ok(HalRenderPass::set_scissor(self, scissor)?)
    }

    fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) -> Result<(), Error> {
        Ok(HalRenderPass::draw(self, vertices, instances)?)
    }

    fn draw_indexed(
        &mut self,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> Result<(), Error> {
        Ok(HalRenderPass::draw_indexed(
            self,
            indices,
            base_vertex,
            instances,
        )?)
    }

    fn push_debug_group(&mut self, label: &str) {
        HalRenderPass::push_debug_group(self, label);
    }

    fn pop_debug_group(&mut self) {
        HalRenderPass::pop_debug_group(self);
    }
}

impl std::ops::Deref for Texture {
    type Target = dyn TextureApi;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl std::ops::Deref for TimestampQueryPool {
    type Target = dyn TimestampQueryPoolApi;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl std::ops::Deref for Device {
    type Target = dyn DeviceApi;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl<'d> std::ops::Deref for CommandEncoder<'d> {
    type Target = dyn CommandEncoderApi + 'd;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl<'d> std::ops::DerefMut for CommandEncoder<'d> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.0
    }
}

impl<'e> std::ops::Deref for RenderPass<'e> {
    type Target = dyn RenderPassApi + 'e;

    fn deref(&self) -> &Self::Target {
        &*self.0
    }
}

impl<'e> std::ops::DerefMut for RenderPass<'e> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut *self.0
    }
}

fn downcast<T: Any>(any: &dyn Any) -> Result<&T, Error> {
    any.downcast_ref().ok_or_else(|| BackendMismatch.into())
}
