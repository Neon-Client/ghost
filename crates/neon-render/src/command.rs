use std::{mem::ManuallyDrop, ops::Range, sync::Arc};

use crate::{
    backend::{Backend, BindingResource},
    buffer::{Buffer, BufferSlice, BufferUsage},
    device::{Device, require_format_match},
    error::{
        Error, PassError, ResourceError, TextureError, TimestampError, check_alignment, check_range,
    },
    external::ExternalLayout,
    memory::IndexFormat,
    pipeline::{BindingLayout, ComputePipeline, PipelineBinding, RenderPipeline},
    query::{TimestampQueryPool, TimestampWrites},
    sampler::Sampler,
    shader::{ResourceKind, ShaderStage},
    texture::{
        Extent3d, Origin3d, Texture, TextureAspect, TextureFormat, TextureUsage, TextureView,
    },
};

pub const BUFFER_BINDING_ALIGNMENT: u64 = 256;
pub const COPY_BYTES_PER_ROW_ALIGNMENT: u64 = 256;
pub const COPY_BUFFER_OFFSET_ALIGNMENT: u64 = 512;
pub const PUSH_CONSTANT_ALIGNMENT: u64 = 4;
pub const INDIRECT_OFFSET_ALIGNMENT: u64 = 4;
pub const DRAW_INDIRECT_SIZE: u32 = 16;
pub const DRAW_INDEXED_INDIRECT_SIZE: u32 = 20;
pub const DISPATCH_INDIRECT_SIZE: u64 = 12;
pub const DEFAULT_CLEAR_COLOR: [f32; 4] = [0.0, 0.0, 0.0, 1.0];

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum LoadOp {
    #[default]
    Clear,
    Load,
    DontCare,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum StoreOp {
    #[default]
    Store,
    DontCare,
}

pub struct ColorAttachment<'a, B: Backend> {
    pub view: &'a TextureView<B>,
    pub load: LoadOp,
    pub store: StoreOp,
    pub clear_color: [f32; 4],
}

pub struct DepthAttachment<'a, B: Backend> {
    pub view: &'a TextureView<B>,
    pub load: LoadOp,
    pub store: StoreOp,
    pub clear_depth: f32,
    pub read_only: bool,
}

pub struct RenderPassDescriptor<'a, B: Backend> {
    pub label: Option<&'a str>,
    pub color_attachments: &'a [ColorAttachment<'a, B>],
    pub depth_attachment: Option<DepthAttachment<'a, B>>,
    pub timestamp_writes: Option<TimestampWrites<'a, B>>,
}

pub struct ComputePassDescriptor<'a, B: Backend> {
    pub label: Option<&'a str>,
    pub timestamp_writes: Option<TimestampWrites<'a, B>>,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct TextureDataLayout {
    pub offset: u64,
    pub bytes_per_row: u32,
    pub rows_per_image: u32,
}

pub struct ImageCopyBuffer<'a, B: Backend> {
    pub buffer: &'a Buffer<B>,
    pub layout: TextureDataLayout,
}

pub struct ImageCopyTexture<'a, B: Backend> {
    pub texture: &'a Texture<B>,
    pub mip_level: u32,
    pub origin: Origin3d,
    pub aspect: TextureAspect,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub min_depth: f32,
    pub max_depth: f32,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct ScissorRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum DebugMarker<'a> {
    Insert(&'a str),
    Push(&'a str),
    Pop,
}

pub struct CommandEncoder<'d, B: Backend> {
    device: &'d Device<B>,
    raw: ManuallyDrop<B::CommandEncoder>,
}

struct AttachmentTargets {
    color_formats: Vec<TextureFormat>,
    depth_format: Option<TextureFormat>,
}

struct PassState {
    debug: bool,
    layout: Option<Arc<BindingLayout>>,
    debug_depth: u32,
    pipeline_group: bool,
}

pub struct RenderPass<'e, B: Backend> {
    encoder: &'e mut B::CommandEncoder,
    raw: ManuallyDrop<B::RenderPass>,
    state: PassState,
    color_formats: Vec<TextureFormat>,
    depth_format: Option<TextureFormat>,
    index_format: Option<IndexFormat>,
}

pub struct ComputePass<'e, B: Backend> {
    encoder: &'e mut B::CommandEncoder,
    raw: ManuallyDrop<B::ComputePass>,
    state: PassState,
}

macro_rules! pass_common {
    ($pass:ident, $raw:ident, $end:ident) => {
        impl<'e, B: Backend> $pass<'e, B> {
            pub fn raw(&self) -> &B::$raw {
                &self.raw
            }

            fn emit(&mut self, marker: Option<DebugMarker<'_>>) {
                if let Some(marker) = marker {
                    B::debug_marker(self.encoder, marker);
                }
            }

            fn bind(
                &mut self,
                binding: PipelineBinding,
                resource: BindingResource<'_, B>,
            ) -> Result<(), Error<B>> {
                B::bind_resource(self.encoder, &binding, resource).map_err(Error::Backend)
            }

            pub fn bind_uniform_buffer(
                &mut self,
                name: &str,
                slice: BufferSlice<'_, B>,
            ) -> Result<(), Error<B>> {
                let (binding, resource) = self.state.buffer_binding(
                    name,
                    &slice,
                    ResourceKind::UniformBuffer,
                    BufferUsage::UNIFORM,
                )?;

                self.bind(binding, resource)
            }

            pub fn bind_storage_buffer(
                &mut self,
                name: &str,
                slice: BufferSlice<'_, B>,
            ) -> Result<(), Error<B>> {
                let (binding, resource) = self.state.buffer_binding(
                    name,
                    &slice,
                    ResourceKind::StorageBuffer,
                    BufferUsage::STORAGE,
                )?;

                self.bind(binding, resource)
            }

            pub fn bind_texture(
                &mut self,
                name: &str,
                view: &TextureView<B>,
            ) -> Result<(), Error<B>> {
                let (binding, resource) = self.state.view_binding(
                    name,
                    view,
                    ResourceKind::SampledTexture,
                    TextureUsage::TEXTURE_BINDING,
                )?;

                self.bind(binding, resource)
            }

            pub fn bind_storage_texture(
                &mut self,
                name: &str,
                view: &TextureView<B>,
            ) -> Result<(), Error<B>> {
                let (binding, resource) = self.state.view_binding(
                    name,
                    view,
                    ResourceKind::StorageTexture,
                    TextureUsage::STORAGE_BINDING,
                )?;

                self.bind(binding, resource)
            }

            pub fn bind_sampler(
                &mut self,
                name: &str,
                sampler: &Sampler<B>,
            ) -> Result<(), Error<B>> {
                let binding = self
                    .state
                    .binding::<B>(name, ResourceKind::Sampler)?
                    .clone();

                self.bind(binding, BindingResource::Sampler(sampler.raw()))
            }

            pub fn set_push_constants(
                &mut self,
                stages: ShaderStage,
                offset: u32,
                data: &[u8],
            ) -> Result<(), Error<B>> {
                self.state.check_push_constants::<B>(stages, offset, data)?;

                B::set_push_constants(self.encoder, stages, offset, data).map_err(Error::Backend)
            }

            pub fn insert_debug_marker(&mut self, label: &str) {
                let marker = self.state.insert_marker(label);
                self.emit(marker);
            }

            pub fn push_debug_group(&mut self, label: &str) {
                let marker = self.state.push_group(label);
                self.emit(marker);
            }

            pub fn pop_debug_group(&mut self) {
                let marker = self.state.pop_group();
                self.emit(marker);
            }

            pub fn end(self) {}

            fn require_pipeline(&self) -> Result<(), Error<B>> {
                self.state.layout::<B>().map(|_| ())
            }

            fn enter_pipeline(&mut self, label: Option<&str>, fallback: &str) {
                let markers = self.state.pipeline_markers(pipeline_label(label, fallback));
                for marker in markers {
                    self.emit(marker);
                }
            }
        }

        impl<B: Backend> Drop for $pass<'_, B> {
            fn drop(&mut self) {
                for _ in 0..self.state.close_groups() {
                    self.emit(Some(DebugMarker::Pop));
                }

                let raw = unsafe { ManuallyDrop::take(&mut self.raw) };
                B::$end(self.encoder, raw);
            }
        }
    };
}

impl<'a, B: Backend> ColorAttachment<'a, B> {
    pub fn new(view: &'a TextureView<B>) -> Self {
        Self::clear_store(view, DEFAULT_CLEAR_COLOR)
    }

    pub fn load_store(view: &'a TextureView<B>) -> Self {
        Self {
            load: LoadOp::Load,
            ..Self::new(view)
        }
    }

    pub fn clear_store(view: &'a TextureView<B>, clear_color: [f32; 4]) -> Self {
        Self {
            view,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear_color,
        }
    }
}

impl<'a, B: Backend> DepthAttachment<'a, B> {
    pub fn new(view: &'a TextureView<B>) -> Self {
        Self {
            view,
            load: LoadOp::Clear,
            store: StoreOp::Store,
            clear_depth: 1.0,
            read_only: false,
        }
    }
}

impl<'a, B: Backend> RenderPassDescriptor<'a, B> {
    pub fn new(color_attachments: &'a [ColorAttachment<'a, B>]) -> Self {
        Self {
            label: None,
            color_attachments,
            depth_attachment: None,
            timestamp_writes: None,
        }
    }
}

impl<B: Backend> Default for ComputePassDescriptor<'_, B> {
    fn default() -> Self {
        Self {
            label: None,
            timestamp_writes: None,
        }
    }
}

impl<'a, B: Backend> ImageCopyTexture<'a, B> {
    pub fn new(texture: &'a Texture<B>) -> Self {
        Self {
            texture,
            mip_level: 0,
            origin: Origin3d::ZERO,
            aspect: texture.format().aspect(),
        }
    }
}

impl Viewport {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            min_depth: 0.0,
            max_depth: 1.0,
        }
    }
}

impl<'d, B: Backend> CommandEncoder<'d, B> {
    pub(crate) fn new(device: &'d Device<B>, raw: B::CommandEncoder) -> Self {
        Self {
            device,
            raw: ManuallyDrop::new(raw),
        }
    }

    pub fn device(&self) -> &'d Device<B> {
        self.device
    }

    pub fn raw(&self) -> &B::CommandEncoder {
        &self.raw
    }

    pub fn begin_render_pass(
        &mut self,
        descriptor: &RenderPassDescriptor<'_, B>,
    ) -> Result<RenderPass<'_, B>, Error<B>> {
        let targets = validate_attachments(descriptor)?;

        if let Some(writes) = &descriptor.timestamp_writes {
            validate_timestamp_writes(writes)?;
        }

        let raw = B::begin_render_pass(&mut self.raw, descriptor).map_err(Error::Backend)?;

        if let Some(writes) = &descriptor.timestamp_writes {
            mark_timestamp_writes(writes);
        }

        Ok(RenderPass {
            encoder: &mut self.raw,
            raw: ManuallyDrop::new(raw),
            state: PassState::new(self.device.debug()),
            color_formats: targets.color_formats,
            depth_format: targets.depth_format,
            index_format: None,
        })
    }

    pub fn begin_compute_pass(
        &mut self,
        descriptor: &ComputePassDescriptor<'_, B>,
    ) -> Result<ComputePass<'_, B>, Error<B>> {
        if let Some(writes) = &descriptor.timestamp_writes {
            validate_timestamp_writes(writes)?;
        }

        let raw = B::begin_compute_pass(&mut self.raw, descriptor).map_err(Error::Backend)?;

        if let Some(writes) = &descriptor.timestamp_writes {
            mark_timestamp_writes(writes);
        }

        Ok(ComputePass {
            encoder: &mut self.raw,
            raw: ManuallyDrop::new(raw),
            state: PassState::new(self.device.debug()),
        })
    }

    pub fn copy_buffer_to_buffer(
        &mut self,
        src: &Buffer<B>,
        src_offset: u64,
        dst: &Buffer<B>,
        dst_offset: u64,
        size: u64,
    ) -> Result<(), Error<B>> {
        src.require_gpu_use(BufferUsage::COPY_SRC)?;
        dst.require_gpu_use(BufferUsage::COPY_DST)?;

        if size == 0 {
            return Err(ResourceError::ZeroSize {
                label: src.label().map(str::to_owned),
            }
            .into());
        }

        check_range(src_offset, size, src.size())?;
        check_range(dst_offset, size, dst.size())?;

        B::copy_buffer_to_buffer(
            &mut self.raw,
            src.raw(),
            src_offset,
            dst.raw(),
            dst_offset,
            size,
        )
        .map_err(Error::Backend)
    }

    pub fn copy_buffer_to_texture(
        &mut self,
        src: &ImageCopyBuffer<'_, B>,
        dst: &ImageCopyTexture<'_, B>,
        size: Extent3d,
    ) -> Result<(), Error<B>> {
        src.buffer.require_gpu_use(BufferUsage::COPY_SRC)?;
        dst.texture.require_usage(TextureUsage::COPY_DST)?;

        validate_texture_region(dst, size)?;

        let pitch = row_pitch(dst.texture.format(), &src.layout, size);

        check_alignment(pitch, COPY_BYTES_PER_ROW_ALIGNMENT)?;
        check_alignment(src.layout.offset, COPY_BUFFER_OFFSET_ALIGNMENT)?;

        validate_linear_layout::<B>(dst.texture.format(), &src.layout, size, src.buffer.size())?;

        B::copy_buffer_to_texture(&mut self.raw, src, dst, size).map_err(Error::Backend)
    }

    pub fn copy_texture_to_texture(
        &mut self,
        src: &ImageCopyTexture<'_, B>,
        dst: &ImageCopyTexture<'_, B>,
        size: Extent3d,
    ) -> Result<(), Error<B>> {
        src.texture.require_usage(TextureUsage::COPY_SRC)?;
        dst.texture.require_usage(TextureUsage::COPY_DST)?;

        require_format_match::<B>(src.texture.format(), dst.texture.format())?;

        validate_texture_region(src, size)?;
        validate_texture_region(dst, size)?;

        B::copy_texture_to_texture(&mut self.raw, src, dst, size).map_err(Error::Backend)
    }

    pub fn copy_render_target_to_texture(
        &mut self,
        src: &TextureView<B>,
        dst: &Texture<B>,
    ) -> Result<(), Error<B>> {
        dst.require_usage(TextureUsage::COPY_DST)?;

        B::copy_render_target_to_texture(&mut self.raw, src.raw(), dst.raw())
            .map_err(Error::Backend)
    }

    pub fn transition_texture(
        &mut self,
        texture: &Texture<B>,
        layout: ExternalLayout,
    ) -> Result<(), Error<B>> {
        B::transition_texture(&mut self.raw, texture.raw(), layout).map_err(Error::Backend)
    }

    pub fn reset_timestamps(&mut self, pool: &TimestampQueryPool<B>) -> Result<(), Error<B>> {
        pool.begin_recording()?;

        B::reset_timestamps(&mut self.raw, pool.raw()).map_err(Error::Backend)
    }

    pub fn write_timestamp(
        &mut self,
        pool: &TimestampQueryPool<B>,
        index: u32,
    ) -> Result<(), Error<B>> {
        pool.check_writable(index)?;

        B::write_timestamp(&mut self.raw, pool.raw(), index).map_err(Error::Backend)?;
        pool.mark_written(index);

        Ok(())
    }

    pub fn resolve_timestamps(&mut self, pool: &TimestampQueryPool<B>) -> Result<(), Error<B>> {
        pool.check_resolvable()?;

        B::resolve_timestamps(&mut self.raw, pool.raw()).map_err(Error::Backend)?;
        pool.finish_recording();

        Ok(())
    }

    pub fn submit(self) -> Result<(), Error<B>> {
        let mut encoder = ManuallyDrop::new(self);

        let raw = unsafe { ManuallyDrop::take(&mut encoder.raw) };

        B::submit(encoder.device.raw(), raw).map_err(Error::Backend)
    }
}

impl<B: Backend> Drop for CommandEncoder<'_, B> {
    fn drop(&mut self) {
        let raw = unsafe { ManuallyDrop::take(&mut self.raw) };

        B::discard_encoder(self.device.raw(), raw);
    }
}

impl PassState {
    fn new(debug: bool) -> Self {
        Self {
            debug,
            layout: None,
            debug_depth: 0,
            pipeline_group: false,
        }
    }

    fn is_current(&self, layout: &Arc<BindingLayout>) -> bool {
        self.layout
            .as_ref()
            .is_some_and(|current| Arc::ptr_eq(current, layout))
    }

    fn layout<B: Backend>(&self) -> Result<&BindingLayout, Error<B>> {
        self.layout
            .as_deref()
            .ok_or(PassError::NoPipelineBound.into())
    }

    fn binding<B: Backend>(
        &self,
        name: &str,
        actual: ResourceKind,
    ) -> Result<&PipelineBinding, Error<B>> {
        let binding =
            self.layout::<B>()?
                .binding(name)
                .ok_or_else(|| PassError::UnknownBinding {
                    name: name.to_owned(),
                })?;

        if binding.kind != actual {
            return Err(PassError::BindingKindMismatch {
                name: name.to_owned(),
                expected: binding.kind,
                actual,
            }
            .into());
        }

        Ok(binding)
    }

    fn buffer_binding<'r, B: Backend>(
        &self,
        name: &str,
        slice: &BufferSlice<'r, B>,
        kind: ResourceKind,
        usage: BufferUsage,
    ) -> Result<(PipelineBinding, BindingResource<'r, B>), Error<B>> {
        let binding = self.binding::<B>(name, kind)?.clone();

        slice.buffer().require_gpu_use(usage)?;

        check_alignment(slice.offset(), BUFFER_BINDING_ALIGNMENT)?;

        let resource = BindingResource::Buffer {
            buffer: slice.buffer().raw(),
            offset: slice.offset(),
            size: slice.size(),
        };

        Ok((binding, resource))
    }

    fn view_binding<'r, B: Backend>(
        &self,
        name: &str,
        view: &'r TextureView<B>,
        kind: ResourceKind,
        usage: TextureUsage,
    ) -> Result<(PipelineBinding, BindingResource<'r, B>), Error<B>> {
        let binding = self.binding::<B>(name, kind)?.clone();

        view.require_usage(usage)?;

        Ok((binding, BindingResource::TextureView(view.raw())))
    }

    fn check_push_constants<B: Backend>(
        &self,
        stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) -> Result<u32, Error<B>> {
        let layout = self.layout::<B>()?;

        let len = u32::try_from(data.len()).unwrap_or(u32::MAX);

        if len == 0 {
            return Err(ResourceError::ZeroSize { label: None }.into());
        }

        check_alignment(u64::from(offset), PUSH_CONSTANT_ALIGNMENT)?;
        check_alignment(u64::from(len), PUSH_CONSTANT_ALIGNMENT)?;
        check_range(
            u64::from(offset),
            u64::from(len),
            u64::from(layout.push_constant_size()),
        )?;

        let end = offset + len;
        let covered = layout
            .push_constant_ranges
            .iter()
            .filter(|range| range.offset <= offset && end <= range.end())
            .fold(ShaderStage::empty(), |stages, range| stages | range.stages);

        if stages.is_empty() || !covered.contains(stages) {
            return Err(PassError::PushConstantStagesUncovered {
                stages,
                offset,
                len,
            }
            .into());
        }

        let required = layout
            .push_constant_ranges
            .iter()
            .filter(|range| range.offset < end && offset < range.end())
            .fold(ShaderStage::empty(), |stages, range| stages | range.stages);

        if !stages.contains(required) {
            return Err(PassError::PushConstantStagesIncomplete { stages, required }.into());
        }

        Ok(len)
    }

    fn push_group<'a>(&mut self, label: &'a str) -> Option<DebugMarker<'a>> {
        if !self.debug {
            return None;
        }

        self.debug_depth += 1;
        Some(DebugMarker::Push(label))
    }

    fn pop_group(&mut self) -> Option<DebugMarker<'static>> {
        if !self.debug || self.debug_depth == 0 {
            return None;
        }

        self.debug_depth -= 1;
        Some(DebugMarker::Pop)
    }

    fn insert_marker<'a>(&self, label: &'a str) -> Option<DebugMarker<'a>> {
        if !self.debug {
            return None;
        }

        Some(DebugMarker::Insert(label))
    }

    fn pipeline_markers<'a>(&mut self, label: &'a str) -> [Option<DebugMarker<'a>>; 2] {
        if !self.debug {
            return [None, None];
        }

        let pop = if self.pipeline_group {
            self.pop_group()
        } else {
            None
        };

        self.pipeline_group = true;

        [pop, self.push_group(label)]
    }

    fn close_groups(&mut self) -> u32 {
        let depth = if self.debug { self.debug_depth } else { 0 };

        self.debug_depth = 0;
        self.pipeline_group = false;

        depth
    }
}

pass_common!(RenderPass, RenderPass, end_render_pass);

impl<B: Backend> RenderPass<'_, B> {
    pub fn set_pipeline(&mut self, pipeline: &RenderPipeline<B>) -> Result<(), Error<B>> {
        const DEFAULT_RENDER_GROUP: &str = "Render Pipeline";

        if self.state.is_current(pipeline.shared_layout()) {
            return Ok(());
        }

        self.check_targets(pipeline)?;

        self.enter_pipeline(pipeline.label(), DEFAULT_RENDER_GROUP);
        B::set_render_pipeline(self.encoder, &mut self.raw, pipeline.raw())
            .map_err(Error::Backend)?;
        self.state.layout = Some(Arc::clone(pipeline.shared_layout()));

        Ok(())
    }

    fn check_targets(&self, pipeline: &RenderPipeline<B>) -> Result<(), Error<B>> {
        let pipeline_formats = pipeline.color_formats();
        let count = pipeline_formats.len().max(self.color_formats.len());

        for index in 0..count {
            let expected = pipeline_formats.get(index).copied();
            let attachment = self.color_formats.get(index).copied();

            if expected != attachment {
                return Err(PassError::ColorTargetMismatch {
                    index,
                    pipeline: expected,
                    attachment,
                }
                .into());
            }
        }

        if pipeline.depth_format() != self.depth_format {
            return Err(PassError::DepthTargetMismatch {
                pipeline: pipeline.depth_format(),
                attachment: self.depth_format,
            }
            .into());
        }

        Ok(())
    }

    pub fn set_vertex_buffer(
        &mut self,
        slot: u32,
        buffer: &Buffer<B>,
        offset: u64,
    ) -> Result<(), Error<B>> {
        buffer.require_gpu_use(BufferUsage::VERTEX)?;
        check_range(offset, 1, buffer.size())?;

        B::set_vertex_buffer(self.encoder, &mut self.raw, slot, buffer.raw(), offset)
            .map_err(Error::Backend)
    }

    pub fn set_index_buffer(
        &mut self,
        buffer: &Buffer<B>,
        format: IndexFormat,
        offset: u64,
    ) -> Result<(), Error<B>> {
        buffer.require_gpu_use(BufferUsage::INDEX)?;

        check_range(offset, 1, buffer.size())?;
        check_alignment(offset, format.byte_size())?;

        B::set_index_buffer(self.encoder, &mut self.raw, buffer.raw(), format, offset)
            .map_err(Error::Backend)?;

        self.index_format = Some(format);
        Ok(())
    }

    pub fn set_viewport(&mut self, viewport: &Viewport) -> Result<(), Error<B>> {
        let positive = viewport.width > 0.0 && viewport.height > 0.0;

        if !positive {
            return Err(PassError::InvalidViewport {
                width: viewport.width,
                height: viewport.height,
            }
            .into());
        }

        let depth_range = 0.0..=1.0;
        let depth_valid =
            depth_range.contains(&viewport.min_depth) && depth_range.contains(&viewport.max_depth);

        if !depth_valid {
            return Err(PassError::InvalidDepthRange {
                min: viewport.min_depth,
                max: viewport.max_depth,
            }
            .into());
        }

        B::set_viewport(self.encoder, &mut self.raw, viewport).map_err(Error::Backend)
    }

    pub fn set_scissor(&mut self, scissor: &ScissorRect) -> Result<(), Error<B>> {
        B::set_scissor(self.encoder, &mut self.raw, scissor).map_err(Error::Backend)
    }

    pub fn draw(&mut self, vertices: Range<u32>, instances: Range<u32>) -> Result<(), Error<B>> {
        self.require_pipeline()?;
        require_nonempty_draw::<B>(&vertices, &instances)?;

        B::draw(self.encoder, &mut self.raw, vertices, instances).map_err(Error::Backend)
    }

    pub fn draw_indexed(
        &mut self,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> Result<(), Error<B>> {
        self.require_pipeline()?;

        if self.index_format.is_none() {
            return Err(PassError::NoIndexBuffer.into());
        }

        require_nonempty_draw::<B>(&indices, &instances)?;

        B::draw_indexed(self.encoder, &mut self.raw, indices, base_vertex, instances)
            .map_err(Error::Backend)
    }

    pub fn draw_indirect(
        &mut self,
        buffer: &Buffer<B>,
        offset: u64,
        draw_count: u32,
        stride: u32,
    ) -> Result<(), Error<B>> {
        self.require_pipeline()?;

        check_indirect(buffer, offset, draw_count, stride, DRAW_INDIRECT_SIZE)?;

        B::draw_indirect(
            self.encoder,
            &mut self.raw,
            buffer.raw(),
            offset,
            draw_count,
            stride,
        )
        .map_err(Error::Backend)
    }

    pub fn draw_indexed_indirect(
        &mut self,
        buffer: &Buffer<B>,
        offset: u64,
        draw_count: u32,
        stride: u32,
    ) -> Result<(), Error<B>> {
        self.require_pipeline()?;

        if self.index_format.is_none() {
            return Err(PassError::NoIndexBuffer.into());
        }

        check_indirect(
            buffer,
            offset,
            draw_count,
            stride,
            DRAW_INDEXED_INDIRECT_SIZE,
        )?;

        B::draw_indexed_indirect(
            self.encoder,
            &mut self.raw,
            buffer.raw(),
            offset,
            draw_count,
            stride,
        )
        .map_err(Error::Backend)
    }
}

pass_common!(ComputePass, ComputePass, end_compute_pass);

impl<B: Backend> ComputePass<'_, B> {
    pub fn set_pipeline(&mut self, pipeline: &ComputePipeline<B>) -> Result<(), Error<B>> {
        const DEFAULT_COMPUTE_GROUP: &str = "Compute Pipeline";

        if self.state.is_current(pipeline.shared_layout()) {
            return Ok(());
        }

        self.enter_pipeline(pipeline.label(), DEFAULT_COMPUTE_GROUP);
        B::set_compute_pipeline(self.encoder, &mut self.raw, pipeline.raw())
            .map_err(Error::Backend)?;
        self.state.layout = Some(Arc::clone(pipeline.shared_layout()));

        Ok(())
    }

    pub fn dispatch(&mut self, x: u32, y: u32, z: u32) -> Result<(), Error<B>> {
        self.require_pipeline()?;

        if x == 0 || y == 0 || z == 0 {
            return Err(PassError::EmptyDispatch { x, y, z }.into());
        }

        B::dispatch(self.encoder, &mut self.raw, [x, y, z]).map_err(Error::Backend)
    }

    pub fn dispatch_indirect(&mut self, buffer: &Buffer<B>, offset: u64) -> Result<(), Error<B>> {
        self.require_pipeline()?;

        buffer.require_gpu_use(BufferUsage::INDIRECT)?;

        check_alignment(offset, INDIRECT_OFFSET_ALIGNMENT)?;
        check_range(offset, DISPATCH_INDIRECT_SIZE, buffer.size())?;

        B::dispatch_indirect(self.encoder, &mut self.raw, buffer.raw(), offset)
            .map_err(Error::Backend)
    }

    pub fn memory_barrier(&mut self) -> Result<(), Error<B>> {
        B::memory_barrier(self.encoder, &mut self.raw).map_err(Error::Backend)
    }
}

pub(crate) fn validate_texture_region<B: Backend>(
    copy: &ImageCopyTexture<'_, B>,
    size: Extent3d,
) -> Result<(), Error<B>> {
    let texture = copy.texture;

    if copy.mip_level >= texture.mip_levels() {
        return Err(TextureError::MipLevelOutOfBounds {
            mip_level: copy.mip_level,
            mip_levels: texture.mip_levels(),
        }
        .into());
    }

    if size.is_empty() {
        return Err(ResourceError::ZeroExtent {
            label: texture.label().map(str::to_owned),
            extent: size,
        }
        .into());
    }

    if copy.aspect != texture.format().aspect() {
        return Err(TextureError::AspectMismatch {
            format: texture.format(),
            aspect: copy.aspect,
        }
        .into());
    }

    let mip_extent = texture
        .size()
        .mip_level(copy.mip_level, texture.dimension());

    let fits = |origin: u32, extent: u32, limit: u32| {
        origin.checked_add(extent).is_some_and(|end| end <= limit)
    };

    let inside = fits(copy.origin.x, size.width, mip_extent.width)
        && fits(copy.origin.y, size.height, mip_extent.height)
        && fits(
            copy.origin.z,
            size.depth_or_array_layers,
            mip_extent.depth_or_array_layers,
        );

    if !inside {
        return Err(TextureError::CopyOutOfBounds {
            origin: copy.origin,
            extent: size,
            mip_extent,
        }
        .into());
    }

    Ok(())
}

fn row_size(format: TextureFormat, size: Extent3d) -> u64 {
    u64::from(size.width) * u64::from(format.bytes_per_block())
}

fn row_pitch(format: TextureFormat, layout: &TextureDataLayout, size: Extent3d) -> u64 {
    match layout.bytes_per_row {
        0 => row_size(format, size),
        explicit => u64::from(explicit),
    }
}

pub(crate) fn validate_linear_layout<B: Backend>(
    format: TextureFormat,
    layout: &TextureDataLayout,
    size: Extent3d,
    available: u64,
) -> Result<(), Error<B>> {
    let row = row_size(format, size);
    let bytes_per_row = row_pitch(format, layout, size);

    if bytes_per_row < row {
        return Err(TextureError::BytesPerRowTooSmall {
            bytes_per_row: layout.bytes_per_row,
            required: row,
        }
        .into());
    }

    let rows_per_image = match layout.rows_per_image {
        0 => size.height,
        explicit => explicit,
    };

    if rows_per_image < size.height {
        return Err(TextureError::RowsPerImageTooSmall {
            rows_per_image,
            height: size.height,
        }
        .into());
    }

    let image = bytes_per_row.saturating_mul(u64::from(rows_per_image));
    let len = image
        .saturating_mul(u64::from(size.depth_or_array_layers - 1))
        .saturating_add(bytes_per_row.saturating_mul(u64::from(size.height - 1)))
        .saturating_add(row);

    Ok(check_range(layout.offset, len, available)?)
}

fn validate_attachments<B: Backend>(
    descriptor: &RenderPassDescriptor<'_, B>,
) -> Result<AttachmentTargets, Error<B>> {
    let depth_view = descriptor.depth_attachment.as_ref().map(|depth| depth.view);
    let mut views = descriptor
        .color_attachments
        .iter()
        .map(|color| color.view)
        .chain(depth_view);

    let Some(first) = views.next() else {
        return Err(PassError::NoAttachments.into());
    };

    let expected = (first.size().width, first.size().height);

    for view in std::iter::once(first).chain(views) {
        view.require_usage(TextureUsage::RENDER_ATTACHMENT)?;

        let actual = (view.size().width, view.size().height);

        if actual != expected {
            return Err(PassError::AttachmentSizeMismatch { expected, actual }.into());
        }
    }

    if let Some(color) = descriptor
        .color_attachments
        .iter()
        .find(|color| !color.view.format().is_color())
    {
        return Err(TextureError::NotColorFormat {
            format: color.view.format(),
        }
        .into());
    }

    if let Some(view) = depth_view.filter(|view| !view.format().is_depth()) {
        return Err(TextureError::NotDepthFormat {
            format: view.format(),
        }
        .into());
    }

    Ok(AttachmentTargets {
        color_formats: descriptor
            .color_attachments
            .iter()
            .map(|color| color.view.format())
            .collect(),
        depth_format: depth_view.map(TextureView::format),
    })
}

fn validate_timestamp_writes<B: Backend>(writes: &TimestampWrites<'_, B>) -> Result<(), Error<B>> {
    if writes.beginning_index == writes.end_index {
        return Err(TimestampError::IndicesEqual {
            index: writes.beginning_index,
        }
        .into());
    }

    writes.pool.check_writable(writes.beginning_index)?;
    writes.pool.check_writable(writes.end_index)
}

fn mark_timestamp_writes<B: Backend>(writes: &TimestampWrites<'_, B>) {
    writes.pool.mark_written(writes.beginning_index);
    writes.pool.mark_written(writes.end_index);
}

fn pipeline_label<'a>(label: Option<&'a str>, fallback: &'a str) -> &'a str {
    label
        .filter(|label| !label.trim().is_empty())
        .unwrap_or(fallback)
}

fn check_indirect<B: Backend>(
    buffer: &Buffer<B>,
    offset: u64,
    draw_count: u32,
    stride: u32,
    command_size: u32,
) -> Result<(), Error<B>> {
    buffer.require_gpu_use(BufferUsage::INDIRECT)?;

    check_alignment(offset, INDIRECT_OFFSET_ALIGNMENT)?;

    if stride < command_size {
        return Err(PassError::IndirectStrideTooSmall {
            stride,
            min: command_size,
        }
        .into());
    }

    Ok(check_range(
        offset,
        u64::from(draw_count) * u64::from(stride),
        buffer.size(),
    )?)
}

fn require_nonempty_draw<B: Backend>(
    elements: &Range<u32>,
    instances: &Range<u32>,
) -> Result<(), Error<B>> {
    if !elements.is_empty() && !instances.is_empty() {
        return Ok(());
    }

    Err(PassError::EmptyDraw {
        count: elements.end.saturating_sub(elements.start),
        instances: instances.end.saturating_sub(instances.start),
    }
    .into())
}
