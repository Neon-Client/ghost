mod command;
mod context;
mod convert;
mod error;
mod resource;
mod state;

use std::{ops::Range, ptr::NonNull, rc::Rc};

use neon_render::{
    Backend, BufferDescriptor, DeviceDescriptor, DeviceInfo, GraphicsApi, IndexFormat, MapMode,
    backend::{BackendResult, BindingResource},
    command::{
        ComputePassDescriptor, DebugMarker, ImageCopyBuffer, ImageCopyTexture,
        RenderPassDescriptor, ScissorRect, TextureDataLayout, Viewport,
    },
    external::{
        ExternalContext, ExternalLayout, ExternalRenderTarget, ExternalRenderTargetDescriptor,
        ExternalTextureDescriptor,
    },
    pipeline::{
        BindingLayout, ComputePipelineDescriptor, PipelineBinding, RenderPipelineDescriptor,
        VertexBufferLayout,
    },
    query::{TimestampPeriod, TimestampQueryPoolDescriptor},
    sampler::SamplerDescriptor,
    shader::{ShaderModuleDescriptor, ShaderStage},
    texture::{Extent3d, ResolvedTextureView, TextureDescriptor},
};

use crate::context::Context;
pub use crate::{
    command::{OpenGlEncoder, OpenGlRenderPass},
    error::OpenGlError,
    resource::{
        OpenGlBuffer, OpenGlFramebuffer, OpenGlPipeline, OpenGlSampler, OpenGlShader,
        OpenGlTexture, OpenGlTextureView,
    },
};

#[derive(Debug)]
pub struct OpenGlBackend;

pub struct OpenGlDevice(Rc<Context>);

unsafe impl Backend for OpenGlBackend {
    const API: GraphicsApi = GraphicsApi::OpenGl;

    type Device = OpenGlDevice;
    type Buffer = OpenGlBuffer;
    type Texture = Rc<OpenGlTexture>;
    type TextureView = OpenGlTextureView;
    type Sampler = OpenGlSampler;
    type ShaderModule = OpenGlShader;
    type RenderPipeline = OpenGlPipeline;
    type ComputePipeline = ();
    type CommandEncoder = OpenGlEncoder;
    type RenderPass = OpenGlRenderPass;
    type ComputePass = ();
    type TimestampQueryPool = ();
    type Error = OpenGlError;

    fn create_device(
        context: ExternalContext,
        descriptor: &DeviceDescriptor<'_>,
    ) -> BackendResult<OpenGlDevice, Self> {
        Ok(OpenGlDevice(Rc::new(Context::new(context, descriptor)?)))
    }

    fn device_info(device: &OpenGlDevice) -> DeviceInfo {
        device.0.info.clone()
    }

    fn supports_timestamp_queries(_device: &OpenGlDevice) -> bool {
        false
    }

    fn create_buffer(
        device: &OpenGlDevice,
        descriptor: &BufferDescriptor<'_>,
    ) -> BackendResult<OpenGlBuffer, Self> {
        OpenGlBuffer::new(&device.0, descriptor)
    }

    fn create_texture(
        device: &OpenGlDevice,
        descriptor: &TextureDescriptor<'_>,
    ) -> BackendResult<Rc<OpenGlTexture>, Self> {
        OpenGlTexture::new(&device.0, descriptor).map(Rc::new)
    }

    fn create_texture_view(
        texture: &Rc<OpenGlTexture>,
        _descriptor: &ResolvedTextureView<'_>,
    ) -> BackendResult<OpenGlTextureView, Self> {
        Ok(OpenGlTextureView::Texture(Rc::clone(texture)))
    }

    fn create_sampler(
        device: &OpenGlDevice,
        descriptor: &SamplerDescriptor<'_>,
    ) -> BackendResult<OpenGlSampler, Self> {
        OpenGlSampler::new(&device.0, descriptor)
    }

    fn create_shader_module(
        device: &OpenGlDevice,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> BackendResult<OpenGlShader, Self> {
        OpenGlShader::new(&device.0, descriptor)
    }

    fn create_render_pipeline(
        device: &OpenGlDevice,
        descriptor: &RenderPipelineDescriptor<'_, Self>,
        _layout: &BindingLayout,
        vertex_buffers: &[VertexBufferLayout],
    ) -> BackendResult<OpenGlPipeline, Self> {
        OpenGlPipeline::new(&device.0, descriptor, vertex_buffers)
    }

    fn create_compute_pipeline(
        _device: &OpenGlDevice,
        _descriptor: &ComputePipelineDescriptor<'_, Self>,
        _layout: &BindingLayout,
    ) -> BackendResult<(), Self> {
        unsupported("compute pipelines")
    }

    fn create_timestamp_query_pool(
        _device: &OpenGlDevice,
        _descriptor: &TimestampQueryPoolDescriptor<'_>,
    ) -> BackendResult<(), Self> {
        unsupported("timestamp queries")
    }

    fn wrap_external_texture(
        _device: &OpenGlDevice,
        _descriptor: &ExternalTextureDescriptor<'_>,
    ) -> BackendResult<Rc<OpenGlTexture>, Self> {
        unsupported("external textures")
    }

    fn wrap_external_render_target(
        device: &OpenGlDevice,
        descriptor: &ExternalRenderTargetDescriptor<'_>,
    ) -> BackendResult<OpenGlTextureView, Self> {
        let (framebuffer, owned) = match descriptor.handle {
            ExternalRenderTarget::OpenGl { framebuffer } => (
                std::num::NonZeroU32::new(framebuffer).map(glow::NativeFramebuffer),
                None,
            ),

            ExternalRenderTarget::OpenGlTexture { texture } => {
                let owned = Rc::new(OpenGlFramebuffer::new(&device.0, texture)?);

                (Some(owned.raw), Some(owned))
            }

            ExternalRenderTarget::Vulkan { .. } => return Err(OpenGlError::ForeignHandle),
        };

        Ok(OpenGlTextureView::Framebuffer {
            framebuffer,
            owned,
            width: descriptor.width,
            height: descriptor.height,
            srgb: descriptor.format.is_srgb(),
        })
    }

    fn write_buffer(
        _device: &OpenGlDevice,
        buffer: &OpenGlBuffer,
        offset: u64,
        data: &[u8],
    ) -> BackendResult<(), Self> {
        buffer.write(offset, data);
        Ok(())
    }

    fn write_texture(
        _device: &OpenGlDevice,
        destination: &ImageCopyTexture<'_, Self>,
        data: &[u8],
        layout: &TextureDataLayout,
        size: Extent3d,
    ) -> BackendResult<(), Self> {
        let data = &data[layout.offset as usize..];

        destination.texture.raw().write(
            [destination.origin.x, destination.origin.y],
            data,
            layout.bytes_per_row,
            size,
        );

        Ok(())
    }

    fn map_buffer(
        _buffer: &OpenGlBuffer,
        _offset: u64,
        _size: u64,
        _mode: MapMode,
    ) -> BackendResult<NonNull<u8>, Self> {
        unsupported("buffer mapping")
    }

    fn unmap_buffer(_buffer: &OpenGlBuffer) {}

    fn try_read_timestamps(
        _pool: &(),
        _first_query: u32,
        _ticks: &mut [u64],
    ) -> BackendResult<Option<TimestampPeriod>, Self> {
        unsupported("timestamp queries")
    }

    fn create_command_encoder(device: &OpenGlDevice) -> BackendResult<OpenGlEncoder, Self> {
        Ok(OpenGlEncoder::new(Rc::clone(&device.0)))
    }

    fn submit(_device: &OpenGlDevice, _encoder: OpenGlEncoder) -> BackendResult<(), Self> {
        Ok(())
    }

    fn discard_encoder(_device: &OpenGlDevice, _encoder: OpenGlEncoder) {}

    fn copy_buffer_to_buffer(
        _encoder: &mut OpenGlEncoder,
        _src: &OpenGlBuffer,
        _src_offset: u64,
        _dst: &OpenGlBuffer,
        _dst_offset: u64,
        _size: u64,
    ) -> BackendResult<(), Self> {
        unsupported("buffer copies")
    }

    fn copy_buffer_to_texture(
        _encoder: &mut OpenGlEncoder,
        _src: &ImageCopyBuffer<'_, Self>,
        _dst: &ImageCopyTexture<'_, Self>,
        _size: Extent3d,
    ) -> BackendResult<(), Self> {
        unsupported("buffer to texture copies")
    }

    fn copy_texture_to_texture(
        _encoder: &mut OpenGlEncoder,
        _src: &ImageCopyTexture<'_, Self>,
        _dst: &ImageCopyTexture<'_, Self>,
        _size: Extent3d,
    ) -> BackendResult<(), Self> {
        unsupported("texture copies")
    }

    fn copy_render_target_to_texture(
        encoder: &mut OpenGlEncoder,
        src: &OpenGlTextureView,
        dst: &Rc<OpenGlTexture>,
    ) -> BackendResult<(), Self> {
        let (src_fb, [src_w, src_h], _) = match src {
            OpenGlTextureView::Texture(texture) => texture.render_target()?,
            OpenGlTextureView::Framebuffer {
                framebuffer,
                width,
                height,
                srgb,
                ..
            } => (*framebuffer, [*width, *height], *srgb),
        };
        let (dst_fb, [dst_w, dst_h], _) = dst.render_target()?;

        encoder.blit(src_fb, [src_w, src_h], dst_fb, [dst_w, dst_h]);
        Ok(())
    }

    fn transition_texture(
        _encoder: &mut OpenGlEncoder,
        _texture: &Rc<OpenGlTexture>,
        _layout: ExternalLayout,
    ) -> BackendResult<(), Self> {
        Ok(())
    }

    fn reset_timestamps(_encoder: &mut OpenGlEncoder, _pool: &()) -> BackendResult<(), Self> {
        unsupported("timestamp queries")
    }

    fn write_timestamp(
        _encoder: &mut OpenGlEncoder,
        _pool: &(),
        _index: u32,
    ) -> BackendResult<(), Self> {
        unsupported("timestamp queries")
    }

    fn resolve_timestamps(_encoder: &mut OpenGlEncoder, _pool: &()) -> BackendResult<(), Self> {
        unsupported("timestamp queries")
    }

    fn bind_resource(
        encoder: &mut OpenGlEncoder,
        binding: &PipelineBinding,
        resource: BindingResource<'_, Self>,
    ) -> BackendResult<(), Self> {
        match resource {
            BindingResource::Buffer {
                buffer,
                offset,
                size,
            } => encoder.bind_uniform(binding.binding, buffer.raw, offset, size),

            BindingResource::TextureView(OpenGlTextureView::Texture(texture)) => {
                encoder.bind_texture(binding.binding, texture.raw)
            }

            BindingResource::TextureView(OpenGlTextureView::Framebuffer { .. }) => {
                unsupported("sampling a framebuffer")
            }

            BindingResource::Sampler(sampler) => encoder.bind_sampler(binding.binding, sampler.raw),
        }
    }

    fn set_push_constants(
        encoder: &mut OpenGlEncoder,
        _stages: ShaderStage,
        offset: u32,
        data: &[u8],
    ) -> BackendResult<(), Self> {
        encoder.set_push_constants(offset, data)
    }

    fn debug_marker(_encoder: &mut OpenGlEncoder, _marker: DebugMarker<'_>) {}

    fn begin_render_pass(
        encoder: &mut OpenGlEncoder,
        descriptor: &RenderPassDescriptor<'_, Self>,
    ) -> BackendResult<OpenGlRenderPass, Self> {
        let ([color], None) = (descriptor.color_attachments, &descriptor.depth_attachment) else {
            return unsupported("anything but one color attachment without depth");
        };
        let (framebuffer, extent, srgb) = match color.view.raw() {
            &OpenGlTextureView::Framebuffer {
                framebuffer,
                width,
                height,
                srgb,
                ..
            } => (framebuffer, [width, height], srgb),
            OpenGlTextureView::Texture(texture) => texture.render_target()?,
        };

        Ok(encoder.begin_render_pass(framebuffer, extent, srgb, color.load, color.clear_color))
    }

    fn end_render_pass(_encoder: &mut OpenGlEncoder, pass: OpenGlRenderPass) {
        drop(pass);
    }

    fn set_render_pipeline(
        encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        pipeline: &OpenGlPipeline,
    ) -> BackendResult<(), Self> {
        encoder.set_pipeline(pipeline);
        Ok(())
    }

    fn set_vertex_buffer(
        encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        slot: u32,
        buffer: &OpenGlBuffer,
        offset: u64,
    ) -> BackendResult<(), Self> {
        encoder.set_vertex_buffer(slot, buffer.raw, offset);
        Ok(())
    }

    fn set_index_buffer(
        encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        buffer: &OpenGlBuffer,
        format: IndexFormat,
        offset: u64,
    ) -> BackendResult<(), Self> {
        encoder.set_index_buffer(buffer.raw, format, offset);
        Ok(())
    }

    fn set_viewport(
        _encoder: &mut OpenGlEncoder,
        pass: &mut OpenGlRenderPass,
        viewport: &Viewport,
    ) -> BackendResult<(), Self> {
        pass.set_viewport(viewport);
        Ok(())
    }

    fn set_scissor(
        _encoder: &mut OpenGlEncoder,
        pass: &mut OpenGlRenderPass,
        scissor: &ScissorRect,
    ) -> BackendResult<(), Self> {
        pass.set_scissor(scissor);
        Ok(())
    }

    fn draw(
        encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        vertices: Range<u32>,
        instances: Range<u32>,
    ) -> BackendResult<(), Self> {
        encoder.draw(vertices, instances)
    }

    fn draw_indexed(
        encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> BackendResult<(), Self> {
        encoder.draw_indexed(indices, base_vertex, instances)
    }

    fn draw_indirect(
        _encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        _buffer: &OpenGlBuffer,
        _offset: u64,
        _draw_count: u32,
        _stride: u32,
    ) -> BackendResult<(), Self> {
        unsupported("indirect draws")
    }

    fn draw_indexed_indirect(
        _encoder: &mut OpenGlEncoder,
        _pass: &mut OpenGlRenderPass,
        _buffer: &OpenGlBuffer,
        _offset: u64,
        _draw_count: u32,
        _stride: u32,
    ) -> BackendResult<(), Self> {
        unsupported("indirect draws")
    }

    fn begin_compute_pass(
        _encoder: &mut OpenGlEncoder,
        _descriptor: &ComputePassDescriptor<'_, Self>,
    ) -> BackendResult<(), Self> {
        unsupported("compute passes")
    }

    fn end_compute_pass(_encoder: &mut OpenGlEncoder, _pass: ()) {}

    fn set_compute_pipeline(
        _encoder: &mut OpenGlEncoder,
        _pass: &mut (),
        _pipeline: &(),
    ) -> BackendResult<(), Self> {
        unsupported("compute passes")
    }

    fn dispatch(
        _encoder: &mut OpenGlEncoder,
        _pass: &mut (),
        _workgroups: [u32; 3],
    ) -> BackendResult<(), Self> {
        unsupported("compute passes")
    }

    fn dispatch_indirect(
        _encoder: &mut OpenGlEncoder,
        _pass: &mut (),
        _buffer: &OpenGlBuffer,
        _offset: u64,
    ) -> BackendResult<(), Self> {
        unsupported("compute passes")
    }

    fn memory_barrier(_encoder: &mut OpenGlEncoder, _pass: &mut ()) -> BackendResult<(), Self> {
        unsupported("compute passes")
    }
}

fn unsupported<T>(operation: &'static str) -> Result<T, OpenGlError> {
    Err(OpenGlError::Unsupported { operation })
}
