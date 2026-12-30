use std::{collections::BTreeMap, ffi::CString, ops::Range, rc::Rc};

use ash::vk;
use neon_render::{
    backend::BindingResource,
    command::{
        ComputePassDescriptor, DebugMarker, ImageCopyBuffer, ImageCopyTexture,
        RenderPassDescriptor, ScissorRect, TextureDataLayout, Viewport,
    },
    external::ExternalLayout,
    memory::IndexFormat,
    pipeline::PipelineBinding,
    shader::{ResourceAccess, ResourceKind, ShaderStage},
    texture::{Extent3d, Origin3d, TextureDimension},
};

use crate::{
    VulkanBackend, convert,
    error::{Check, VulkanError},
    resource::{
        BufferInner, ImageInner, PipelineInner, VulkanBuffer, VulkanPipeline, VulkanTexture,
        VulkanTimestamps,
    },
    shared::{AttachmentKey, Garbage, RenderPassKey, Shared, Upload},
    sync::{Barriers, Usage},
};

const DEPTH_STAGES: vk::PipelineStageFlags = vk::PipelineStageFlags::from_raw(
    vk::PipelineStageFlags::EARLY_FRAGMENT_TESTS.as_raw()
        | vk::PipelineStageFlags::LATE_FRAGMENT_TESTS.as_raw(),
);

pub struct VulkanEncoder {
    pub(crate) shared: Rc<Shared>,
    pub(crate) cmd: vk::CommandBuffer,
    pub(crate) borrowed: bool,
    pub(crate) uploads: Vec<Upload>,
    pub(crate) binds: BindState,
}

#[derive(Clone)]
enum Bound {
    Buffer {
        buffer: Rc<BufferInner>,
        offset: u64,
        size: u64,
    },
    View {
        view: vk::ImageView,
        image: Rc<ImageInner>,
    },
    Sampler(vk::Sampler),
}

#[derive(Default)]
pub(crate) struct BindState {
    pipeline: Option<Rc<PipelineInner>>,
    bound: BTreeMap<u32, Bound>,
    dirty: bool,
}

struct Attachment {
    view: vk::ImageView,
    image: Rc<ImageInner>,
    format: vk::Format,
    layout: vk::ImageLayout,
    usage: Usage,
    load: vk::AttachmentLoadOp,
    clear: vk::ClearValue,
    final_layout: Option<vk::ImageLayout>,
}

pub struct VulkanRenderPass {
    colors: Vec<Attachment>,
    depth: Option<Attachment>,
    extent: vk::Extent2D,
    rendering: bool,
    resumed: bool,
    vertex_buffers: BTreeMap<u32, Rc<BufferInner>>,
    index_buffer: Option<Rc<BufferInner>>,
    timestamp_end: Option<(vk::QueryPool, u32)>,
    labelled: bool,
}

pub struct VulkanComputePass {
    timestamp_end: Option<(vk::QueryPool, u32)>,
    labelled: bool,
}

impl VulkanEncoder {
    pub fn command_buffer(&self) -> vk::CommandBuffer {
        self.cmd
    }

    pub(crate) fn device(&self) -> &ash::Device {
        &self.shared.device
    }

    pub(crate) fn open(shared: &Rc<Shared>) -> Result<Self, VulkanError> {
        let opened = shared.open_encoder()?;

        shared.record_uploads(opened.cmd, &opened.uploads);

        Ok(VulkanEncoder {
            shared: Rc::clone(shared),
            cmd: opened.cmd,
            borrowed: opened.borrowed,
            uploads: opened.uploads,
            binds: BindState::default(),
        })
    }

    pub(crate) fn finish(self) -> Result<(), VulkanError> {
        let VulkanEncoder {
            shared,
            cmd,
            borrowed,
            uploads,
            binds,
        } = self;

        let result = shared.finish_encoder(cmd, borrowed);

        drop(binds);
        drop(uploads);

        result
    }

    pub(crate) fn set_pipeline(&mut self, pipeline: &VulkanPipeline) {
        self.binds
            .set_pipeline(&self.shared.device, self.cmd, pipeline);
    }

    pub(crate) fn bind_resource(
        &mut self,
        binding: &PipelineBinding,
        resource: BindingResource<'_, VulkanBackend>,
    ) {
        self.binds.bind(binding, resource);
    }

    pub(crate) fn push_constants(&mut self, stages: ShaderStage, offset: u32, data: &[u8]) {
        self.binds
            .push_constants(&self.shared.device, self.cmd, stages, offset, data);
    }

    pub(crate) fn copy_buffer_to_buffer(
        &mut self,
        src: &VulkanBuffer,
        src_offset: u64,
        dst: &VulkanBuffer,
        dst_offset: u64,
        size: u64,
    ) {
        let mut barriers = Barriers::default();

        barriers.buffer(src.handle(), &src.inner.tracked.state, Usage::TRANSFER_READ);
        barriers.buffer(
            dst.handle(),
            &dst.inner.tracked.state,
            Usage::TRANSFER_WRITE,
        );
        barriers.record(self.device(), self.cmd);

        let region = vk::BufferCopy {
            src_offset,
            dst_offset,
            size,
        };

        unsafe {
            self.device()
                .cmd_copy_buffer(self.cmd, src.handle(), dst.handle(), &[region]);
        }
    }

    pub(crate) fn copy_buffer_to_texture(
        &mut self,
        src: &ImageCopyBuffer<'_, VulkanBackend>,
        dst: &ImageCopyTexture<'_, VulkanBackend>,
        size: Extent3d,
    ) {
        let buffer = src.buffer.raw();
        let (image, layers, offset, extent) = copy_target(dst, size);
        let texel = dst.texture.format().bytes_per_block();

        let mut barriers = Barriers::default();

        barriers.buffer(
            buffer.handle(),
            &buffer.inner.tracked.state,
            Usage::TRANSFER_READ,
        );
        barriers.image(
            image.tracked.image,
            image.tracked.aspect,
            &image.tracked.state,
            Usage::TRANSFER_WRITE.in_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL),
        );
        barriers.record(self.device(), self.cmd);

        let region = vk::BufferImageCopy {
            buffer_offset: src.layout.offset,
            buffer_row_length: src.layout.bytes_per_row / texel,
            buffer_image_height: src.layout.rows_per_image,
            image_subresource: layers,
            image_offset: offset,
            image_extent: extent,
        };

        unsafe {
            self.device().cmd_copy_buffer_to_image(
                self.cmd,
                buffer.handle(),
                image.tracked.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
        }
    }

    pub(crate) fn copy_texture_to_texture(
        &mut self,
        src: &ImageCopyTexture<'_, VulkanBackend>,
        dst: &ImageCopyTexture<'_, VulkanBackend>,
        size: Extent3d,
    ) {
        let (source, src_layers, src_offset, extent) = copy_target(src, size);
        let (target, dst_layers, dst_offset, _) = copy_target(dst, size);

        let mut barriers = Barriers::default();

        barriers.image(
            source.tracked.image,
            source.tracked.aspect,
            &source.tracked.state,
            Usage::TRANSFER_READ.in_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL),
        );
        barriers.image(
            target.tracked.image,
            target.tracked.aspect,
            &target.tracked.state,
            Usage::TRANSFER_WRITE.in_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL),
        );
        barriers.record(self.device(), self.cmd);

        let region = vk::ImageCopy {
            src_subresource: src_layers,
            src_offset,
            dst_subresource: dst_layers,
            dst_offset,
            extent,
        };

        unsafe {
            self.device().cmd_copy_image(
                self.cmd,
                source.tracked.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                target.tracked.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
        }
    }

    pub(crate) fn copy_render_target_to_texture(
        &mut self,
        src: &crate::VulkanTextureView,
        dst: &VulkanTexture,
    ) {
        let source = &src.image;
        let target = &dst.inner;
        let extent = vk::Extent3D {
            width: src.extent.width.min(target.size.width),
            height: src.extent.height.min(target.size.height),
            depth: 1,
        };
        let mut barriers = Barriers::default();

        barriers.image(
            source.tracked.image,
            source.tracked.aspect,
            &source.tracked.state,
            Usage::TRANSFER_READ.in_layout(vk::ImageLayout::TRANSFER_SRC_OPTIMAL),
        );
        barriers.image(
            target.tracked.image,
            target.tracked.aspect,
            &target.tracked.state,
            Usage::TRANSFER_WRITE.in_layout(vk::ImageLayout::TRANSFER_DST_OPTIMAL),
        );
        barriers.record(self.device(), self.cmd);

        let subresource = vk::ImageSubresourceLayers {
            aspect_mask: vk::ImageAspectFlags::COLOR,
            mip_level: 0,
            base_array_layer: 0,
            layer_count: 1,
        };
        let region = vk::ImageCopy {
            src_subresource: subresource,
            src_offset: vk::Offset3D::default(),
            dst_subresource: subresource,
            dst_offset: vk::Offset3D::default(),
            extent,
        };

        unsafe {
            self.device().cmd_copy_image(
                self.cmd,
                source.tracked.image,
                vk::ImageLayout::TRANSFER_SRC_OPTIMAL,
                target.tracked.image,
                vk::ImageLayout::TRANSFER_DST_OPTIMAL,
                &[region],
            );
        }

        if let Some(external) = src.external {
            let mut restore = Barriers::default();

            restore.image(
                source.tracked.image,
                source.tracked.aspect,
                &source.tracked.state,
                Usage::write(
                    vk::PipelineStageFlags::ALL_COMMANDS,
                    vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE,
                )
                .in_layout(external.final_layout),
            );
            restore.record(self.device(), self.cmd);
        }
    }

    pub(crate) fn transition_texture(&mut self, texture: &VulkanTexture, layout: ExternalLayout) {
        let usage = Usage::write(
            vk::PipelineStageFlags::ALL_COMMANDS,
            vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE,
        )
        .in_layout(convert::external_layout(layout));

        let mut barriers = Barriers::default();

        barriers.image(
            texture.inner.tracked.image,
            texture.inner.tracked.aspect,
            &texture.inner.tracked.state,
            usage,
        );
        barriers.record(self.device(), self.cmd);
    }

    pub(crate) fn reset_timestamps(&mut self, pool: &VulkanTimestamps) -> Result<(), VulkanError> {
        unsafe {
            self.device()
                .reset_event(pool.event)
                .check("vkResetEvent")?;
            self.device()
                .cmd_reset_query_pool(self.cmd, pool.pool, 0, pool.count);
        }

        Ok(())
    }

    pub(crate) fn resolve_timestamps(&mut self, pool: &VulkanTimestamps) {
        unsafe {
            self.device()
                .cmd_set_event(self.cmd, pool.event, vk::PipelineStageFlags::ALL_COMMANDS);
        }
    }

    pub(crate) fn set_viewport(&mut self, viewport: &Viewport) {
        let viewport = vk::Viewport {
            x: viewport.x,
            y: viewport.y,
            width: viewport.width,
            height: viewport.height,
            min_depth: viewport.min_depth,
            max_depth: viewport.max_depth,
        };

        unsafe { self.device().cmd_set_viewport(self.cmd, 0, &[viewport]) };
    }

    pub(crate) fn set_scissor(&mut self, scissor: &ScissorRect) {
        let rect = vk::Rect2D {
            offset: vk::Offset2D {
                x: scissor.x as i32,
                y: scissor.y as i32,
            },
            extent: vk::Extent2D {
                width: scissor.width,
                height: scissor.height,
            },
        };

        unsafe { self.device().cmd_set_scissor(self.cmd, 0, &[rect]) };
    }

    pub(crate) fn memory_barrier(&mut self) {
        let barrier = vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::SHADER_WRITE)
            .dst_access_mask(vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE);

        unsafe {
            self.device().cmd_pipeline_barrier(
                self.cmd,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::PipelineStageFlags::COMPUTE_SHADER,
                vk::DependencyFlags::empty(),
                &[barrier],
                &[],
                &[],
            );
        }
    }
}

impl std::fmt::Debug for VulkanEncoder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_tuple("VulkanEncoder")
            .field(&self.cmd)
            .finish()
    }
}

impl Shared {
    pub(crate) fn write_buffer(
        &self,
        buffer: &VulkanBuffer,
        offset: u64,
        data: &[u8],
    ) -> Result<(), VulkanError> {
        let size = data.len() as u64;
        let (src, src_offset, pointer) = self.stage(size, 4)?;

        unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), pointer.as_ptr(), data.len()) };

        self.queue_upload(Upload::Buffer {
            dst: Rc::clone(&buffer.inner) as Rc<dyn crate::shared::AsTrackedBuffer>,
            src,
            region: vk::BufferCopy {
                src_offset,
                dst_offset: offset,
                size,
            },
        });

        Ok(())
    }

    pub(crate) fn write_texture(
        &self,
        destination: &ImageCopyTexture<'_, VulkanBackend>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> Result<(), VulkanError> {
        let format = destination.texture.format();
        let row = size.width as usize * format.bytes_per_block() as usize;
        let pitch = match layout.bytes_per_row {
            0 => row,
            explicit => explicit as usize,
        };
        let rows_per_image = match layout.rows_per_image {
            0 => size.height as usize,
            explicit => explicit as usize,
        };
        let height = size.height as usize;
        let images = size.depth_or_array_layers as usize;

        let packed = row * height * images;
        let start = layout.offset as usize;

        let (src, src_offset, pointer) = self.stage(packed as u64, 16)?;

        for image in 0..images {
            for line in 0..height {
                let from = start + (image * rows_per_image + line) * pitch;
                let to = (image * height + line) * row;

                let Some(source) = data.get(from..from + row) else {
                    return Err(VulkanError::TextureDataTooShort {
                        required: from + row,
                        available: data.len(),
                    });
                };

                unsafe {
                    std::ptr::copy_nonoverlapping(source.as_ptr(), pointer.as_ptr().add(to), row)
                };
            }
        }

        let (image, layers, offset, extent) = copy_target(destination, size);

        self.queue_upload(Upload::Texture {
            dst: Rc::clone(image) as Rc<dyn crate::shared::AsTrackedImage>,
            src,
            region: vk::BufferImageCopy {
                buffer_offset: src_offset,
                buffer_row_length: 0,
                buffer_image_height: 0,
                image_subresource: layers,
                image_offset: offset,
                image_extent: extent,
            },
        });

        Ok(())
    }
}

impl BindState {
    pub(crate) fn clear(&mut self) {
        self.pipeline = None;
        self.bound.clear();
        self.dirty = false;
    }

    pub(crate) fn set_pipeline(
        &mut self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        pipeline: &VulkanPipeline,
    ) {
        unsafe {
            device.cmd_bind_pipeline(cmd, pipeline.inner.bind_point, pipeline.inner.pipeline);
        }

        self.pipeline = Some(Rc::clone(&pipeline.inner));
        self.dirty = true;
    }

    pub(crate) fn bind(
        &mut self,
        binding: &PipelineBinding,
        resource: BindingResource<'_, VulkanBackend>,
    ) {
        let bound = match resource {
            BindingResource::Buffer {
                buffer,
                offset,
                size,
            } => Bound::Buffer {
                buffer: Rc::clone(&buffer.inner),
                offset,
                size,
            },
            BindingResource::TextureView(view) => Bound::View {
                view: view.view,
                image: Rc::clone(&view.image),
            },
            BindingResource::Sampler(sampler) => Bound::Sampler(sampler.sampler),
        };

        self.bound.insert(binding.binding, bound);
        self.dirty = true;
    }

    fn collect(&self, barriers: &mut Barriers) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };

        for slot in &pipeline.slots {
            let (Some(bound), Some(usage)) = (
                self.bound.get(&slot.binding),
                slot_usage(slot.kind, slot.access, slot.stages),
            ) else {
                continue;
            };

            match bound {
                Bound::Buffer { buffer, .. } => {
                    barriers.buffer(buffer.tracked.buffer, &buffer.tracked.state, usage)
                }

                Bound::View { image, .. } => barriers.image(
                    image.tracked.image,
                    image.tracked.aspect,
                    &image.tracked.state,
                    usage,
                ),
                Bound::Sampler(_) => {}
            }
        }
    }

    fn push(&mut self, shared: &Shared, cmd: vk::CommandBuffer) -> Result<(), VulkanError> {
        let Some(pipeline) = &self.pipeline else {
            return Ok(());
        };

        if !self.dirty {
            return Ok(());
        }

        self.dirty = false;

        let entries: Vec<(&crate::resource::PipelineSlot, &Bound)> = pipeline
            .slots
            .iter()
            .filter_map(|slot| self.bound.get(&slot.binding).map(|bound| (slot, bound)))
            .collect();

        if entries.is_empty() {
            return Ok(());
        }

        let set = shared.allocate_descriptor_set(pipeline.set_layout)?;
        let buffer_infos: Vec<vk::DescriptorBufferInfo> = entries
            .iter()
            .map(|(_, bound)| match bound {
                Bound::Buffer {
                    buffer,
                    offset,
                    size,
                } => vk::DescriptorBufferInfo {
                    buffer: buffer.tracked.buffer,
                    offset: *offset,
                    range: *size,
                },
                Bound::View { .. } | Bound::Sampler(_) => vk::DescriptorBufferInfo::default(),
            })
            .collect();

        let image_infos: Vec<vk::DescriptorImageInfo> = entries
            .iter()
            .map(|(slot, bound)| match bound {
                Bound::View { view, .. } => vk::DescriptorImageInfo {
                    sampler: vk::Sampler::null(),
                    image_view: *view,
                    image_layout: image_layout(slot.kind),
                },
                Bound::Sampler(sampler) => vk::DescriptorImageInfo {
                    sampler: *sampler,
                    image_view: vk::ImageView::null(),
                    image_layout: vk::ImageLayout::UNDEFINED,
                },
                Bound::Buffer { .. } => vk::DescriptorImageInfo::default(),
            })
            .collect();

        let writes: Vec<vk::WriteDescriptorSet<'_>> = entries
            .iter()
            .enumerate()
            .filter(|(_, (slot, bound))| {
                matches!(
                    (slot.kind, bound),
                    (
                        ResourceKind::UniformBuffer | ResourceKind::StorageBuffer,
                        Bound::Buffer { .. }
                    ) | (
                        ResourceKind::SampledTexture | ResourceKind::StorageTexture,
                        Bound::View { .. }
                    ) | (ResourceKind::Sampler, Bound::Sampler(_))
                )
            })
            .map(|(index, (slot, bound))| {
                let write = vk::WriteDescriptorSet::default()
                    .dst_set(set)
                    .dst_binding(slot.binding)
                    .descriptor_type(convert::descriptor_type(slot.kind));

                match bound {
                    Bound::Buffer { .. } => {
                        write.buffer_info(std::slice::from_ref(&buffer_infos[index]))
                    }

                    Bound::View { .. } | Bound::Sampler(_) => {
                        write.image_info(std::slice::from_ref(&image_infos[index]))
                    }
                }
            })
            .collect();

        if writes.is_empty() {
            return Ok(());
        }

        unsafe {
            shared.device.update_descriptor_sets(&writes, &[]);
            shared.device.cmd_bind_descriptor_sets(
                cmd,
                pipeline.bind_point,
                pipeline.layout,
                0,
                &[set],
                &[],
            );
        }

        Ok(())
    }

    pub(crate) fn push_constants(
        &self,
        device: &ash::Device,
        cmd: vk::CommandBuffer,
        stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) {
        let Some(pipeline) = &self.pipeline else {
            return;
        };

        unsafe {
            device.cmd_push_constants(
                cmd,
                pipeline.layout,
                convert::shader_stages(stages),
                offset,
                data,
            );
        }
    }
}

impl Attachment {
    fn effective_load(&self, resumed: bool) -> vk::AttachmentLoadOp {
        if resumed {
            vk::AttachmentLoadOp::LOAD
        } else {
            self.load
        }
    }

    fn key(&self, resumed: bool) -> AttachmentKey {
        AttachmentKey {
            format: self.format,
            layout: self.layout,
            load_op: self.effective_load(resumed),
        }
    }

    fn info(&self, resumed: bool) -> vk::RenderingAttachmentInfo<'static> {
        vk::RenderingAttachmentInfo::default()
            .image_view(self.view)
            .image_layout(self.layout)
            .load_op(self.effective_load(resumed))
            .store_op(vk::AttachmentStoreOp::STORE)
            .clear_value(self.clear)
    }
}

impl VulkanRenderPass {
    pub(crate) fn begin(
        encoder: &mut VulkanEncoder,
        descriptor: &RenderPassDescriptor<'_, VulkanBackend>,
    ) -> Self {
        const COLOR_WRITE: Usage = Usage::write(
            vk::PipelineStageFlags::COLOR_ATTACHMENT_OUTPUT,
            vk::AccessFlags::from_raw(
                vk::AccessFlags::COLOR_ATTACHMENT_READ.as_raw()
                    | vk::AccessFlags::COLOR_ATTACHMENT_WRITE.as_raw(),
            ),
        );

        let colors: Vec<Attachment> = descriptor
            .color_attachments
            .iter()
            .map(|color| {
                let view = color.view.raw();
                let layout = view
                    .external
                    .map_or(vk::ImageLayout::COLOR_ATTACHMENT_OPTIMAL, |external| {
                        external.render_layout
                    });
                Attachment {
                    view: view.view,
                    image: Rc::clone(&view.image),
                    format: view.format,
                    layout,
                    usage: COLOR_WRITE.in_layout(layout),
                    load: convert::load_op(color.load),
                    clear: vk::ClearValue {
                        color: vk::ClearColorValue {
                            float32: color.clear_color,
                        },
                    },
                    final_layout: view.external.map(|external| external.final_layout),
                }
            })
            .collect();

        let depth = descriptor.depth_attachment.as_ref().map(|depth| {
            let view = depth.view.raw();
            let (layout, usage) = if depth.read_only {
                let layout = vk::ImageLayout::DEPTH_STENCIL_READ_ONLY_OPTIMAL;
                (
                    layout,
                    Usage::read(DEPTH_STAGES, vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ)
                        .in_layout(layout),
                )
            } else {
                let layout = vk::ImageLayout::DEPTH_STENCIL_ATTACHMENT_OPTIMAL;
                let access = vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_READ
                    | vk::AccessFlags::DEPTH_STENCIL_ATTACHMENT_WRITE;
                (layout, Usage::write(DEPTH_STAGES, access).in_layout(layout))
            };
            Attachment {
                view: view.view,
                image: Rc::clone(&view.image),
                format: view.format,
                layout,
                usage,
                load: convert::load_op(depth.load),
                clear: vk::ClearValue {
                    depth_stencil: vk::ClearDepthStencilValue {
                        depth: depth.clear_depth,
                        stencil: 0,
                    },
                },
                final_layout: None,
            }
        });

        let extent = descriptor
            .color_attachments
            .first()
            .map(|color| color.view.raw().extent)
            .or_else(|| {
                descriptor
                    .depth_attachment
                    .as_ref()
                    .map(|depth| depth.view.raw().extent)
            })
            .unwrap_or_default();

        if let Some(writes) = &descriptor.timestamp_writes {
            write_timestamp(
                encoder,
                writes.pool.raw().pool,
                writes.beginning_index,
                vk::PipelineStageFlags::TOP_OF_PIPE,
            );
        }

        let labelled = push_label(encoder, descriptor.label, "render pass");

        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: extent.width as f32,
            height: extent.height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };

        let scissor = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent,
        };

        unsafe {
            encoder
                .device()
                .cmd_set_viewport(encoder.cmd, 0, &[viewport]);
            encoder.device().cmd_set_scissor(encoder.cmd, 0, &[scissor]);
        }

        encoder.binds.clear();

        VulkanRenderPass {
            colors,
            depth,
            extent,
            rendering: false,
            resumed: false,
            vertex_buffers: BTreeMap::new(),
            index_buffer: None,
            timestamp_end: descriptor
                .timestamp_writes
                .as_ref()
                .map(|writes| (writes.pool.raw().pool, writes.end_index)),
            labelled,
        }
    }

    fn attachments(&self) -> impl Iterator<Item = &Attachment> {
        self.colors.iter().chain(self.depth.as_ref())
    }

    pub(crate) fn prepare(
        &mut self,
        encoder: &mut VulkanEncoder,
        indirect: Option<&BufferInner>,
    ) -> Result<(), VulkanError> {
        let mut barriers = Barriers::default();

        encoder.binds.collect(&mut barriers);

        let vertex_read = Usage::read(
            vk::PipelineStageFlags::VERTEX_INPUT,
            vk::AccessFlags::VERTEX_ATTRIBUTE_READ,
        );

        for buffer in self.vertex_buffers.values() {
            barriers.buffer(buffer.tracked.buffer, &buffer.tracked.state, vertex_read);
        }

        if let Some(buffer) = &self.index_buffer {
            let index_read = Usage::read(
                vk::PipelineStageFlags::VERTEX_INPUT,
                vk::AccessFlags::INDEX_READ,
            );

            barriers.buffer(buffer.tracked.buffer, &buffer.tracked.state, index_read);
        }

        if let Some(buffer) = indirect {
            let indirect_read = Usage::read(
                vk::PipelineStageFlags::DRAW_INDIRECT,
                vk::AccessFlags::INDIRECT_COMMAND_READ,
            );

            barriers.buffer(buffer.tracked.buffer, &buffer.tracked.state, indirect_read);
        }

        if self.rendering && !barriers.is_empty() {
            self.end_rendering(encoder);
        }

        if !self.rendering {
            for attachment in self.attachments() {
                barriers.image(
                    attachment.image.tracked.image,
                    attachment.image.tracked.aspect,
                    &attachment.image.tracked.state,
                    attachment.usage,
                );
            }

            barriers.record(encoder.device(), encoder.cmd);
            self.begin_rendering(encoder)?;
        }

        encoder.binds.push(&encoder.shared, encoder.cmd)
    }

    fn begin_rendering(&mut self, encoder: &VulkanEncoder) -> Result<(), VulkanError> {
        let render_area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent: self.extent,
        };

        if encoder.shared.dynamic_rendering {
            let colors: Vec<vk::RenderingAttachmentInfo<'_>> = self
                .colors
                .iter()
                .map(|color| color.info(self.resumed))
                .collect();

            let depth = self.depth.as_ref().map(|depth| depth.info(self.resumed));

            let mut info = vk::RenderingInfo::default()
                .render_area(render_area)
                .layer_count(1)
                .color_attachments(&colors);

            if let Some(depth) = &depth {
                info = info.depth_attachment(depth);
            }

            unsafe { encoder.device().cmd_begin_rendering(encoder.cmd, &info) };
        } else {
            let key = RenderPassKey {
                colors: self
                    .colors
                    .iter()
                    .map(|color| color.key(self.resumed))
                    .collect(),
                depth: self.depth.as_ref().map(|depth| depth.key(self.resumed)),
            };
            let render_pass = encoder.shared.render_pass(key)?;
            let views: Vec<vk::ImageView> = self
                .attachments()
                .map(|attachment| attachment.view)
                .collect();
            let clear_values: Vec<vk::ClearValue> = self
                .attachments()
                .map(|attachment| attachment.clear)
                .collect();

            let fb_info = vk::FramebufferCreateInfo::default()
                .render_pass(render_pass)
                .attachments(&views)
                .width(self.extent.width.max(1))
                .height(self.extent.height.max(1))
                .layers(1);
            let framebuffer = unsafe { encoder.device().create_framebuffer(&fb_info, None) }
                .check("vkCreateFramebuffer")?;

            encoder.shared.retire(Garbage::Framebuffer(framebuffer));

            let begin_info = vk::RenderPassBeginInfo::default()
                .render_pass(render_pass)
                .framebuffer(framebuffer)
                .render_area(render_area)
                .clear_values(&clear_values);

            unsafe {
                encoder.device().cmd_begin_render_pass(
                    encoder.cmd,
                    &begin_info,
                    vk::SubpassContents::INLINE,
                );
            }
        }

        self.rendering = true;
        self.resumed = true;

        Ok(())
    }

    fn end_rendering(&mut self, encoder: &VulkanEncoder) {
        unsafe {
            if encoder.shared.dynamic_rendering {
                encoder.device().cmd_end_rendering(encoder.cmd);
            } else {
                encoder.device().cmd_end_render_pass(encoder.cmd);
            }
        }

        self.rendering = false;
    }

    pub(crate) fn end(mut self, encoder: &mut VulkanEncoder) {
        if !self.resumed {
            let _ = self.prepare(encoder, None);
        }

        if self.rendering {
            self.end_rendering(encoder);
        }

        let mut barriers = Barriers::default();

        for color in &self.colors {
            let Some(final_layout) = color.final_layout else {
                continue;
            };

            let usage = Usage::read(
                vk::PipelineStageFlags::ALL_COMMANDS,
                vk::AccessFlags::MEMORY_READ | vk::AccessFlags::MEMORY_WRITE,
            )
            .in_layout(final_layout);

            barriers.image(
                color.image.tracked.image,
                color.image.tracked.aspect,
                &color.image.tracked.state,
                usage,
            );
        }

        barriers.record(encoder.device(), encoder.cmd);

        if let Some((pool, index)) = self.timestamp_end {
            write_timestamp(encoder, pool, index, vk::PipelineStageFlags::BOTTOM_OF_PIPE);
        }

        if self.labelled {
            marker(encoder, DebugMarker::Pop);
        }

        encoder.binds.clear();
    }

    pub(crate) fn set_vertex_buffer(
        &mut self,
        encoder: &mut VulkanEncoder,
        slot: u32,
        buffer: &VulkanBuffer,
        offset: u64,
    ) {
        unsafe {
            encoder.device().cmd_bind_vertex_buffers(
                encoder.cmd,
                slot,
                &[buffer.handle()],
                &[offset],
            );
        }

        self.vertex_buffers.insert(slot, Rc::clone(&buffer.inner));
    }

    pub(crate) fn set_index_buffer(
        &mut self,
        encoder: &mut VulkanEncoder,
        buffer: &VulkanBuffer,
        format: IndexFormat,
        offset: u64,
    ) {
        unsafe {
            encoder.device().cmd_bind_index_buffer(
                encoder.cmd,
                buffer.handle(),
                offset,
                convert::index_type(format),
            );
        }

        self.index_buffer = Some(Rc::clone(&buffer.inner));
    }
}

impl std::fmt::Debug for VulkanRenderPass {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VulkanRenderPass")
            .field("extent", &self.extent)
            .field("rendering", &self.rendering)
            .finish()
    }
}

impl VulkanComputePass {
    pub(crate) fn begin(
        encoder: &mut VulkanEncoder,
        descriptor: &ComputePassDescriptor<'_, VulkanBackend>,
    ) -> Self {
        if let Some(writes) = &descriptor.timestamp_writes {
            write_timestamp(
                encoder,
                writes.pool.raw().pool,
                writes.beginning_index,
                vk::PipelineStageFlags::TOP_OF_PIPE,
            );
        }

        encoder.binds.clear();

        VulkanComputePass {
            timestamp_end: descriptor
                .timestamp_writes
                .as_ref()
                .map(|writes| (writes.pool.raw().pool, writes.end_index)),
            labelled: push_label(encoder, descriptor.label, "compute pass"),
        }
    }

    pub(crate) fn end(self, encoder: &mut VulkanEncoder) {
        if let Some((pool, index)) = self.timestamp_end {
            write_timestamp(encoder, pool, index, vk::PipelineStageFlags::BOTTOM_OF_PIPE);
        }

        if self.labelled {
            marker(encoder, DebugMarker::Pop);
        }

        encoder.binds.clear();
    }
}

impl std::fmt::Debug for VulkanComputePass {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.debug_struct("VulkanComputePass").finish()
    }
}

fn subresource(
    aspect: vk::ImageAspectFlags,
    mip_level: u32,
    origin: Origin3d,
    size: Extent3d,
    dimension: TextureDimension,
) -> (vk::ImageSubresourceLayers, vk::Offset3D, vk::Extent3D) {
    let (base_layer, layers, z, depth) = match dimension {
        TextureDimension::D3 => (0, 1, origin.z, size.depth_or_array_layers),
        TextureDimension::D1 | TextureDimension::D2 => (origin.z, size.depth_or_array_layers, 0, 1),
    };

    let layers = vk::ImageSubresourceLayers {
        aspect_mask: aspect,
        mip_level,
        base_array_layer: base_layer,
        layer_count: layers,
    };

    let offset = vk::Offset3D {
        x: origin.x as i32,
        y: origin.y as i32,
        z: z as i32,
    };

    let extent = vk::Extent3D {
        width: size.width,
        height: size.height,
        depth,
    };

    (layers, offset, extent)
}

fn copy_target<'a>(
    copy: &ImageCopyTexture<'a, VulkanBackend>,
    size: Extent3d,
) -> (
    &'a Rc<ImageInner>,
    vk::ImageSubresourceLayers,
    vk::Offset3D,
    vk::Extent3D,
) {
    let image = &copy.texture.raw().inner;
    let (layers, offset, extent) = subresource(
        convert::aspect(copy.aspect),
        copy.mip_level,
        copy.origin,
        size,
        image.dimension,
    );

    (image, layers, offset, extent)
}

pub(crate) fn write_timestamp(
    encoder: &mut VulkanEncoder,
    pool: vk::QueryPool,
    index: u32,
    stage: vk::PipelineStageFlags,
) {
    unsafe {
        encoder
            .device()
            .cmd_write_timestamp(encoder.cmd, stage, pool, index)
    };
}

pub(crate) fn marker(encoder: &mut VulkanEncoder, marker: DebugMarker<'_>) {
    let Some(debug_utils) = &encoder.shared.debug_utils else {
        return;
    };

    let label = match marker {
        DebugMarker::Insert(text) | DebugMarker::Push(text) => CString::new(text).ok(),
        DebugMarker::Pop => None,
    };

    let info = label
        .as_deref()
        .map(|name| vk::DebugUtilsLabelEXT::default().label_name(name));

    unsafe {
        match (marker, info) {
            (DebugMarker::Insert(_), Some(info)) => {
                debug_utils.cmd_insert_debug_utils_label(encoder.cmd, &info)
            }

            (DebugMarker::Push(_), Some(info)) => {
                debug_utils.cmd_begin_debug_utils_label(encoder.cmd, &info)
            }

            (DebugMarker::Pop, _) => debug_utils.cmd_end_debug_utils_label(encoder.cmd),
            (DebugMarker::Insert(_) | DebugMarker::Push(_), None) => {}
        }
    }
}

fn push_label(encoder: &mut VulkanEncoder, label: Option<&str>, fallback: &str) -> bool {
    let (true, true) = (encoder.shared.debug, encoder.shared.debug_utils.is_some()) else {
        return false;
    };

    marker(encoder, DebugMarker::Push(label.unwrap_or(fallback)));

    true
}

fn slot_usage(
    kind: ResourceKind,
    access: ResourceAccess,
    stages: vk::PipelineStageFlags,
) -> Option<Usage> {
    let read_write = vk::AccessFlags::SHADER_READ | vk::AccessFlags::SHADER_WRITE;
    let storage = |layout| match access {
        ResourceAccess::ReadOnly => {
            Usage::read(stages, vk::AccessFlags::SHADER_READ).in_layout(layout)
        }

        ResourceAccess::WriteOnly | ResourceAccess::ReadWrite => {
            Usage::write(stages, read_write).in_layout(layout)
        }
    };

    match kind {
        ResourceKind::UniformBuffer => Some(Usage::read(stages, vk::AccessFlags::UNIFORM_READ)),
        ResourceKind::StorageBuffer => Some(storage(vk::ImageLayout::UNDEFINED)),
        ResourceKind::SampledTexture => Some(
            Usage::read(stages, vk::AccessFlags::SHADER_READ)
                .in_layout(vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL),
        ),
        ResourceKind::StorageTexture => Some(storage(vk::ImageLayout::GENERAL)),
        ResourceKind::Sampler => None,
    }
}

fn image_layout(kind: ResourceKind) -> vk::ImageLayout {
    match kind {
        ResourceKind::StorageTexture => vk::ImageLayout::GENERAL,
        ResourceKind::UniformBuffer
        | ResourceKind::StorageBuffer
        | ResourceKind::SampledTexture
        | ResourceKind::Sampler => vk::ImageLayout::SHADER_READ_ONLY_OPTIMAL,
    }
}

pub(crate) fn count(range: &Range<u32>) -> u32 {
    range.end.saturating_sub(range.start)
}

pub(crate) fn prepare_dispatch(
    encoder: &mut VulkanEncoder,
    indirect: Option<&BufferInner>,
) -> Result<(), VulkanError> {
    let mut barriers = Barriers::default();

    encoder.binds.collect(&mut barriers);

    if let Some(buffer) = indirect {
        let indirect_read = Usage::read(
            vk::PipelineStageFlags::DRAW_INDIRECT,
            vk::AccessFlags::INDIRECT_COMMAND_READ,
        );

        barriers.buffer(buffer.tracked.buffer, &buffer.tracked.state, indirect_read);
    }

    barriers.record(encoder.device(), encoder.cmd);
    encoder.binds.push(&encoder.shared, encoder.cmd)
}
