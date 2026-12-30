use std::{fmt::Debug, ops::Range, ptr::NonNull};

use crate::{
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

pub enum BindingResource<'a, B: Backend> {
    Buffer {
        buffer: &'a B::Buffer,
        offset: u64,
        size: u64,
    },
    TextureView(&'a B::TextureView),
    Sampler(&'a B::Sampler),
}

pub type BackendResult<T, B> = Result<T, <B as Backend>::Error>;

pub unsafe trait Backend: Sized + Debug + 'static {
    const API: GraphicsApi;

    type Device;
    type Buffer;
    type Texture;
    type TextureView;
    type Sampler;
    type ShaderModule;
    type RenderPipeline;
    type ComputePipeline;
    type CommandEncoder;
    type RenderPass;
    type ComputePass;
    type TimestampQueryPool;
    type Error: std::error::Error + Send + Sync + 'static;

    fn create_device(
        context: ExternalContext,
        descriptor: &DeviceDescriptor<'_>,
    ) -> BackendResult<Self::Device, Self>;

    fn device_info(device: &Self::Device) -> DeviceInfo;

    fn supports_timestamp_queries(device: &Self::Device) -> bool;

    fn create_buffer(
        device: &Self::Device,
        descriptor: &BufferDescriptor<'_>,
    ) -> BackendResult<Self::Buffer, Self>;

    fn create_texture(
        device: &Self::Device,
        descriptor: &TextureDescriptor<'_>,
    ) -> BackendResult<Self::Texture, Self>;

    fn create_texture_view(
        texture: &Self::Texture,
        descriptor: &ResolvedTextureView<'_>,
    ) -> BackendResult<Self::TextureView, Self>;

    fn create_sampler(
        device: &Self::Device,
        descriptor: &SamplerDescriptor<'_>,
    ) -> BackendResult<Self::Sampler, Self>;

    fn create_shader_module(
        device: &Self::Device,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> BackendResult<Self::ShaderModule, Self>;

    fn create_render_pipeline(
        device: &Self::Device,
        descriptor: &RenderPipelineDescriptor<'_, Self>,
        layout: &BindingLayout,
        vertex_buffers: &[VertexBufferLayout],
    ) -> BackendResult<Self::RenderPipeline, Self>;

    fn create_compute_pipeline(
        device: &Self::Device,
        descriptor: &ComputePipelineDescriptor<'_, Self>,
        layout: &BindingLayout,
    ) -> BackendResult<Self::ComputePipeline, Self>;

    fn create_timestamp_query_pool(
        device: &Self::Device,
        descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> BackendResult<Self::TimestampQueryPool, Self>;

    fn wrap_external_texture(
        device: &Self::Device,
        descriptor: &ExternalTextureDescriptor<'_>,
    ) -> BackendResult<Self::Texture, Self>;

    fn wrap_external_render_target(
        device: &Self::Device,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> BackendResult<Self::TextureView, Self>;

    fn write_buffer(
        device: &Self::Device,
        buffer: &Self::Buffer,
        offset: u64,
        data: &[u8],
    ) -> BackendResult<(), Self>;

    fn write_texture(
        device: &Self::Device,
        destination: &ImageCopyTexture<'_, Self>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> BackendResult<(), Self>;

    fn map_buffer(
        buffer: &Self::Buffer,
        offset: u64,
        size: u64,
        mode: MapMode,
    ) -> BackendResult<NonNull<u8>, Self>;

    fn unmap_buffer(buffer: &Self::Buffer);

    fn try_read_timestamps(
        pool: &Self::TimestampQueryPool,
        first_query: u32,
        ticks: &mut [u64],
    ) -> BackendResult<Option<TimestampPeriod>, Self>;

    fn create_command_encoder(device: &Self::Device) -> BackendResult<Self::CommandEncoder, Self>;

    fn submit(device: &Self::Device, encoder: Self::CommandEncoder) -> BackendResult<(), Self>;

    fn discard_encoder(device: &Self::Device, encoder: Self::CommandEncoder);

    fn copy_buffer_to_buffer(
        encoder: &mut Self::CommandEncoder,
        src: &Self::Buffer,
        src_offset: u64,
        dst: &Self::Buffer,
        dst_offset: u64,
        size: u64,
    ) -> BackendResult<(), Self>;

    fn copy_buffer_to_texture(
        encoder: &mut Self::CommandEncoder,
        src: &ImageCopyBuffer<'_, Self>,
        dst: &ImageCopyTexture<'_, Self>,
        size: Extent3d,
    ) -> BackendResult<(), Self>;

    fn copy_texture_to_texture(
        encoder: &mut Self::CommandEncoder,
        src: &ImageCopyTexture<'_, Self>,
        dst: &ImageCopyTexture<'_, Self>,
        size: Extent3d,
    ) -> BackendResult<(), Self>;

    fn copy_render_target_to_texture(
        encoder: &mut Self::CommandEncoder,
        src: &Self::TextureView,
        dst: &Self::Texture,
    ) -> BackendResult<(), Self>;

    fn transition_texture(
        encoder: &mut Self::CommandEncoder,
        texture: &Self::Texture,
        layout: ExternalLayout,
    ) -> BackendResult<(), Self>;

    fn reset_timestamps(
        encoder: &mut Self::CommandEncoder,
        pool: &Self::TimestampQueryPool,
    ) -> BackendResult<(), Self>;

    fn write_timestamp(
        encoder: &mut Self::CommandEncoder,
        pool: &Self::TimestampQueryPool,
        index: u32,
    ) -> BackendResult<(), Self>;

    fn resolve_timestamps(
        encoder: &mut Self::CommandEncoder,
        pool: &Self::TimestampQueryPool,
    ) -> BackendResult<(), Self>;

    fn bind_resource(
        encoder: &mut Self::CommandEncoder,
        binding: &PipelineBinding,
        resource: BindingResource<'_, Self>,
    ) -> BackendResult<(), Self>;

    fn set_push_constants(
        encoder: &mut Self::CommandEncoder,
        stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) -> BackendResult<(), Self>;

    fn debug_marker(encoder: &mut Self::CommandEncoder, marker: DebugMarker<'_>);

    fn begin_render_pass(
        encoder: &mut Self::CommandEncoder,
        descriptor: &RenderPassDescriptor<'_, Self>,
    ) -> BackendResult<Self::RenderPass, Self>;

    fn end_render_pass(encoder: &mut Self::CommandEncoder, pass: Self::RenderPass);

    fn set_render_pipeline(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        pipeline: &Self::RenderPipeline,
    ) -> BackendResult<(), Self>;

    fn set_vertex_buffer(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        slot: u32,
        buffer: &Self::Buffer,
        offset: u64,
    ) -> BackendResult<(), Self>;

    fn set_index_buffer(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        buffer: &Self::Buffer,
        format: IndexFormat,
        offset: u64,
    ) -> BackendResult<(), Self>;

    fn set_viewport(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        viewport: &Viewport,
    ) -> BackendResult<(), Self>;

    fn set_scissor(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        scissor: &ScissorRect,
    ) -> BackendResult<(), Self>;

    fn draw(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        vertices: Range<u32>,
        instances: Range<u32>,
    ) -> BackendResult<(), Self>;

    fn draw_indexed(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> BackendResult<(), Self>;

    fn draw_indirect(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        buffer: &Self::Buffer,
        offset: u64,
        draw_count: u32,
        stride: u32,
    ) -> BackendResult<(), Self>;

    fn draw_indexed_indirect(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::RenderPass,
        buffer: &Self::Buffer,
        offset: u64,
        draw_count: u32,
        stride: u32,
    ) -> BackendResult<(), Self>;

    fn begin_compute_pass(
        encoder: &mut Self::CommandEncoder,
        descriptor: &ComputePassDescriptor<'_, Self>,
    ) -> BackendResult<Self::ComputePass, Self>;

    fn end_compute_pass(encoder: &mut Self::CommandEncoder, pass: Self::ComputePass);

    fn set_compute_pipeline(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::ComputePass,
        pipeline: &Self::ComputePipeline,
    ) -> BackendResult<(), Self>;

    fn dispatch(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::ComputePass,
        workgroups: [u32; 3],
    ) -> BackendResult<(), Self>;

    fn dispatch_indirect(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::ComputePass,
        buffer: &Self::Buffer,
        offset: u64,
    ) -> BackendResult<(), Self>;

    fn memory_barrier(
        encoder: &mut Self::CommandEncoder,
        pass: &mut Self::ComputePass,
    ) -> BackendResult<(), Self>;
}
