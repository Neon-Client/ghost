mod command;
mod convert;
mod error;
mod resource;
mod shared;
mod sync;

use std::{ops::Range, ptr::NonNull, rc::Rc};

pub use command::{VulkanComputePass, VulkanEncoder, VulkanRenderPass};
pub use error::VulkanError;
use neon_render::{
    Backend,
    backend::{BackendResult, BindingResource},
    buffer::{BufferDescriptor, MapMode},
    command::{
        ComputePassDescriptor, DebugMarker, ImageCopyBuffer, ImageCopyTexture,
        RenderPassDescriptor, ScissorRect, TextureDataLayout, Viewport,
    },
    device::{DeviceDescriptor, DeviceInfo, GraphicsApi},
    external::{
        ExternalContext, ExternalLayout, ExternalRenderTargetDescriptor, ExternalTextureDescriptor,
    },
    memory::IndexFormat,
    pipeline::{
        BindingLayout, ComputePipelineDescriptor, PipelineBinding, RenderPipelineDescriptor,
        VertexBufferLayout,
    },
    query::{TimestampPeriod, TimestampQueryPoolDescriptor},
    sampler::SamplerDescriptor,
    shader::{ShaderModuleDescriptor, ShaderStage},
    texture::{Extent3d, ResolvedTextureView, TextureDescriptor},
};
pub use resource::{
    VulkanBuffer, VulkanPipeline, VulkanSampler, VulkanShaderModule, VulkanTexture,
    VulkanTextureView, VulkanTimestamps,
};
pub use shared::FRAMES_IN_FLIGHT;

pub type Device = neon_render::hal::Device<VulkanBackend>;

#[derive(Debug)]
pub struct VulkanBackend;

pub struct VulkanDevice {
    pub(crate) shared: Rc<shared::Shared>,
}

impl std::fmt::Debug for VulkanDevice {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("VulkanDevice")
            .field("renderer", &self.shared.info.renderer)
            .finish()
    }
}

impl VulkanDevice {
    pub fn device(&self) -> &ash::Device {
        &self.shared.device
    }

    pub fn instance(&self) -> &ash::Instance {
        &self.shared.instance
    }
}

impl Drop for VulkanDevice {
    fn drop(&mut self) {
        let pending = self.shared.take_pending_uploads();

        drop(pending);
    }
}

unsafe impl Backend for VulkanBackend {
    const API: GraphicsApi = GraphicsApi::Vulkan;

    type Device = VulkanDevice;
    type Buffer = VulkanBuffer;
    type Texture = VulkanTexture;
    type TextureView = VulkanTextureView;
    type Sampler = VulkanSampler;
    type ShaderModule = VulkanShaderModule;
    type RenderPipeline = VulkanPipeline;
    type ComputePipeline = VulkanPipeline;
    type CommandEncoder = VulkanEncoder;
    type RenderPass = VulkanRenderPass;
    type ComputePass = VulkanComputePass;
    type TimestampQueryPool = VulkanTimestamps;
    type Error = VulkanError;

    fn create_device(
        context: ExternalContext,
        descriptor: &DeviceDescriptor<'_>,
    ) -> BackendResult<VulkanDevice, Self> {
        Ok(VulkanDevice {
            shared: shared::Shared::new(context, descriptor)?,
        })
    }

    fn device_info(device: &VulkanDevice) -> DeviceInfo {
        device.shared.info.clone()
    }

    fn supports_timestamp_queries(device: &VulkanDevice) -> bool {
        device.shared.timestamp_valid_bits > 0
    }

    fn create_buffer(
        device: &VulkanDevice,
        descriptor: &BufferDescriptor<'_>,
    ) -> BackendResult<VulkanBuffer, Self> {
        device.create_buffer(descriptor)
    }

    fn create_texture(
        device: &VulkanDevice,
        descriptor: &TextureDescriptor<'_>,
    ) -> BackendResult<VulkanTexture, Self> {
        device.create_texture(descriptor)
    }

    fn create_texture_view(
        texture: &VulkanTexture,
        descriptor: &ResolvedTextureView<'_>,
    ) -> BackendResult<VulkanTextureView, Self> {
        texture.create_view(descriptor)
    }

    fn create_sampler(
        device: &VulkanDevice,
        descriptor: &SamplerDescriptor<'_>,
    ) -> BackendResult<VulkanSampler, Self> {
        device.create_sampler(descriptor)
    }

    fn create_shader_module(
        device: &VulkanDevice,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> BackendResult<VulkanShaderModule, Self> {
        device.create_shader_module(descriptor)
    }

    fn create_render_pipeline(
        device: &VulkanDevice,
        descriptor: &RenderPipelineDescriptor<'_, Self>,
        layout: &BindingLayout,
        vertex_buffers: &[VertexBufferLayout],
    ) -> BackendResult<VulkanPipeline, Self> {
        device.create_render_pipeline(descriptor, layout, vertex_buffers)
    }

    fn create_compute_pipeline(
        device: &VulkanDevice,
        descriptor: &ComputePipelineDescriptor<'_, Self>,
        layout: &BindingLayout,
    ) -> BackendResult<VulkanPipeline, Self> {
        device.create_compute_pipeline(descriptor, layout)
    }

    fn create_timestamp_query_pool(
        device: &VulkanDevice,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> BackendResult<VulkanTimestamps, Self> {
        device.create_timestamps(descriptor)
    }

    fn wrap_external_texture(
        device: &VulkanDevice,
        descriptor: &ExternalTextureDescriptor<'_>,
    ) -> BackendResult<VulkanTexture, Self> {
        device.wrap_texture(descriptor)
    }

    fn wrap_external_render_target(
        device: &VulkanDevice,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> BackendResult<VulkanTextureView, Self> {
        device.wrap_render_target(descriptor)
    }

    fn write_buffer(
        device: &VulkanDevice,
        buffer: &VulkanBuffer,
        offset: u64,
        data: &[u8],
    ) -> BackendResult<(), Self> {
        device.shared.write_buffer(buffer, offset, data)
    }

    fn write_texture(
        device: &VulkanDevice,
        destination: &ImageCopyTexture<'_, Self>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> BackendResult<(), Self> {
        device.shared.write_texture(destination, data, layout, size)
    }

    fn map_buffer(
        buffer: &VulkanBuffer,
        offset: u64,
        size: u64,
        mode: MapMode,
    ) -> BackendResult<NonNull<u8>, Self> {
        buffer.map(offset, size, mode)
    }

    fn unmap_buffer(buffer: &VulkanBuffer) {
        buffer.unmap();
    }

    fn try_read_timestamps(
        pool: &VulkanTimestamps,
        first_query: u32,
        ticks: &mut [u64],
    ) -> BackendResult<Option<TimestampPeriod>, Self> {
        pool.try_read(first_query, ticks)
    }

    fn create_command_encoder(device: &VulkanDevice) -> BackendResult<VulkanEncoder, Self> {
        VulkanEncoder::open(&device.shared)
    }

    fn submit(_device: &VulkanDevice, encoder: VulkanEncoder) -> BackendResult<(), Self> {
        encoder.finish()
    }

    fn discard_encoder(_device: &VulkanDevice, encoder: VulkanEncoder) {
        encoder.finish().unwrap_or_default();
    }

    fn copy_buffer_to_buffer(
        encoder: &mut VulkanEncoder,
        src: &VulkanBuffer,
        src_offset: u64,
        dst: &VulkanBuffer,
        dst_offset: u64,
        size: u64,
    ) -> BackendResult<(), Self> {
        encoder.copy_buffer_to_buffer(src, src_offset, dst, dst_offset, size);
        Ok(())
    }

    fn copy_buffer_to_texture(
        encoder: &mut VulkanEncoder,
        src: &ImageCopyBuffer<'_, Self>,
        dst: &ImageCopyTexture<'_, Self>,
        size: Extent3d,
    ) -> BackendResult<(), Self> {
        encoder.copy_buffer_to_texture(src, dst, size);
        Ok(())
    }

    fn copy_texture_to_texture(
        encoder: &mut VulkanEncoder,
        src: &ImageCopyTexture<'_, Self>,
        dst: &ImageCopyTexture<'_, Self>,
        size: Extent3d,
    ) -> BackendResult<(), Self> {
        encoder.copy_texture_to_texture(src, dst, size);
        Ok(())
    }

    fn copy_render_target_to_texture(
        encoder: &mut VulkanEncoder,
        src: &VulkanTextureView,
        dst: &VulkanTexture,
    ) -> BackendResult<(), Self> {
        encoder.copy_render_target_to_texture(src, dst);
        Ok(())
    }

    fn transition_texture(
        encoder: &mut VulkanEncoder,
        texture: &VulkanTexture,
        layout: ExternalLayout,
    ) -> BackendResult<(), Self> {
        encoder.transition_texture(texture, layout);
        Ok(())
    }

    fn reset_timestamps(
        encoder: &mut VulkanEncoder,
        pool: &VulkanTimestamps,
    ) -> BackendResult<(), Self> {
        encoder.reset_timestamps(pool)
    }

    fn write_timestamp(
        encoder: &mut VulkanEncoder,
        pool: &VulkanTimestamps,
        index: u32,
    ) -> BackendResult<(), Self> {
        command::write_timestamp(
            encoder,
            pool.pool,
            index,
            ash::vk::PipelineStageFlags::BOTTOM_OF_PIPE,
        );
        Ok(())
    }

    fn resolve_timestamps(
        encoder: &mut VulkanEncoder,
        pool: &VulkanTimestamps,
    ) -> BackendResult<(), Self> {
        encoder.resolve_timestamps(pool);
        Ok(())
    }

    fn bind_resource(
        encoder: &mut VulkanEncoder,
        binding: &PipelineBinding,
        resource: BindingResource<'_, Self>,
    ) -> BackendResult<(), Self> {
        encoder.bind_resource(binding, resource);
        Ok(())
    }

    fn set_push_constants(
        encoder: &mut VulkanEncoder,
        stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) -> BackendResult<(), Self> {
        encoder.push_constants(stages, offset, data);
        Ok(())
    }

    fn debug_marker(encoder: &mut VulkanEncoder, marker: DebugMarker<'_>) {
        command::marker(encoder, marker);
    }

    fn begin_render_pass(
        encoder: &mut VulkanEncoder,
        descriptor: &RenderPassDescriptor<'_, Self>,
    ) -> BackendResult<VulkanRenderPass, Self> {
        Ok(VulkanRenderPass::begin(encoder, descriptor))
    }

    fn end_render_pass(encoder: &mut VulkanEncoder, pass: VulkanRenderPass) {
        pass.end(encoder);
    }

    fn set_render_pipeline(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanRenderPass,
        pipeline: &VulkanPipeline,
    ) -> BackendResult<(), Self> {
        encoder.set_pipeline(pipeline);
        Ok(())
    }

    fn set_vertex_buffer(
        encoder: &mut VulkanEncoder,
        pass: &mut VulkanRenderPass,
        slot: u32,
        buffer: &VulkanBuffer,
        offset: u64,
    ) -> BackendResult<(), Self> {
        pass.set_vertex_buffer(encoder, slot, buffer, offset);
        Ok(())
    }

    fn set_index_buffer(
        encoder: &mut VulkanEncoder,
        pass: &mut VulkanRenderPass,
        buffer: &VulkanBuffer,
        format: IndexFormat,
        offset: u64,
    ) -> BackendResult<(), Self> {
        pass.set_index_buffer(encoder, buffer, format, offset);
        Ok(())
    }

    fn set_viewport(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanRenderPass,
        viewport: &Viewport,
    ) -> BackendResult<(), Self> {
        encoder.set_viewport(viewport);
        Ok(())
    }

    fn set_scissor(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanRenderPass,
        scissor: &ScissorRect,
    ) -> BackendResult<(), Self> {
        encoder.set_scissor(scissor);
        Ok(())
    }

    fn draw(
        encoder: &mut VulkanEncoder,
        pass: &mut VulkanRenderPass,
        vertices: Range<u32>,
        instances: Range<u32>,
    ) -> BackendResult<(), Self> {
        pass.prepare(encoder, None)?;

        unsafe {
            encoder.device().cmd_draw(
                encoder.cmd,
                command::count(&vertices),
                command::count(&instances),
                vertices.start,
                instances.start,
            );
        }

        Ok(())
    }

    fn draw_indexed(
        encoder: &mut VulkanEncoder,
        pass: &mut VulkanRenderPass,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> BackendResult<(), Self> {
        pass.prepare(encoder, None)?;

        unsafe {
            encoder.device().cmd_draw_indexed(
                encoder.cmd,
                command::count(&indices),
                command::count(&instances),
                indices.start,
                base_vertex,
                instances.start,
            );
        }

        Ok(())
    }

    fn draw_indirect(
        encoder: &mut VulkanEncoder,
        pass: &mut VulkanRenderPass,
        buffer: &VulkanBuffer,
        offset: u64,
        draw_count: u32,
        stride: u32,
    ) -> BackendResult<(), Self> {
        pass.prepare(encoder, Some(&buffer.inner))?;

        unsafe {
            encoder.device().cmd_draw_indirect(
                encoder.cmd,
                buffer.handle(),
                offset,
                draw_count,
                stride,
            );
        }

        Ok(())
    }

    fn draw_indexed_indirect(
        encoder: &mut VulkanEncoder,
        pass: &mut VulkanRenderPass,
        buffer: &VulkanBuffer,
        offset: u64,
        draw_count: u32,
        stride: u32,
    ) -> BackendResult<(), Self> {
        pass.prepare(encoder, Some(&buffer.inner))?;

        unsafe {
            encoder.device().cmd_draw_indexed_indirect(
                encoder.cmd,
                buffer.handle(),
                offset,
                draw_count,
                stride,
            );
        }

        Ok(())
    }

    fn begin_compute_pass(
        encoder: &mut VulkanEncoder,
        descriptor: &ComputePassDescriptor<'_, Self>,
    ) -> BackendResult<VulkanComputePass, Self> {
        Ok(VulkanComputePass::begin(encoder, descriptor))
    }

    fn end_compute_pass(encoder: &mut VulkanEncoder, pass: VulkanComputePass) {
        pass.end(encoder);
    }

    fn set_compute_pipeline(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanComputePass,
        pipeline: &VulkanPipeline,
    ) -> BackendResult<(), Self> {
        encoder.set_pipeline(pipeline);
        Ok(())
    }

    fn dispatch(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanComputePass,
        [x, y, z]: [u32; 3],
    ) -> BackendResult<(), Self> {
        command::prepare_dispatch(encoder, None)?;

        unsafe { encoder.device().cmd_dispatch(encoder.cmd, x, y, z) };

        Ok(())
    }

    fn dispatch_indirect(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanComputePass,
        buffer: &VulkanBuffer,
        offset: u64,
    ) -> BackendResult<(), Self> {
        command::prepare_dispatch(encoder, Some(&buffer.inner))?;

        unsafe {
            encoder
                .device()
                .cmd_dispatch_indirect(encoder.cmd, buffer.handle(), offset);
        }

        Ok(())
    }

    fn memory_barrier(
        encoder: &mut VulkanEncoder,
        _pass: &mut VulkanComputePass,
    ) -> BackendResult<(), Self> {
        encoder.memory_barrier();
        Ok(())
    }
}
