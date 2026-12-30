use std::{cell::OnceCell, num::NonZeroU32, rc::Rc};

use glow::HasContext;
use neon_render::{
    BufferDescriptor,
    pipeline::{
        BlendState, ColorWrites, CullMode, FrontFace, RenderPipelineDescriptor, VertexBufferLayout,
    },
    sampler::SamplerDescriptor,
    shader::{ShaderModuleDescriptor, ShaderStage},
    texture::{Extent3d, TextureDescriptor, TextureDimension},
};

use crate::{
    OpenGlBackend,
    context::{Context, TEXTURE_UNITS, UNIFORM_SLOTS},
    convert::{self, PixelFormat},
    error::OpenGlError,
    state::Preserved,
};

pub struct OpenGlBuffer {
    pub(crate) context: Rc<Context>,
    pub(crate) raw: glow::Buffer,
}

pub struct OpenGlTexture {
    pub(crate) context: Rc<Context>,
    pub(crate) raw: glow::Texture,
    pub(crate) format: PixelFormat,
    size: [u32; 2],
    srgb: bool,
    framebuffer: OnceCell<OpenGlFramebuffer>,
}

#[derive(Clone)]
pub enum OpenGlTextureView {
    Texture(Rc<OpenGlTexture>),
    Framebuffer {
        framebuffer: Option<glow::Framebuffer>,
        owned: Option<Rc<OpenGlFramebuffer>>,
        width: u32,
        height: u32,
        srgb: bool,
    },
}

pub struct OpenGlFramebuffer {
    context: Rc<Context>,
    pub(crate) raw: glow::Framebuffer,
}

pub struct OpenGlSampler {
    pub(crate) context: Rc<Context>,
    pub(crate) raw: glow::Sampler,
}

pub struct OpenGlShader {
    pub(crate) context: Rc<Context>,
    pub(crate) raw: glow::Shader,
}

#[derive(Clone, Copy)]
pub(crate) struct TexturePair {
    pub texture: u32,
    pub sampler: u32,
}

pub(crate) struct Program {
    pub context: Rc<Context>,
    pub raw: glow::Program,
    pub vertex_buffers: Vec<VertexBufferLayout>,
    pub textures: Vec<TexturePair>,
    pub topology: u32,
    pub cull_mode: CullMode,
    pub front_face: FrontFace,
    pub blend: BlendState,
    pub writes: ColorWrites,
}

#[derive(Clone)]
pub struct OpenGlPipeline(pub(crate) Rc<Program>);

impl OpenGlBuffer {
    pub(crate) fn new(
        context: &Rc<Context>,
        descriptor: &BufferDescriptor<'_>,
    ) -> Result<Self, OpenGlError> {
        let gl = &context.gl;

        let raw = unsafe { gl.create_buffer() }.map_err(|message| OpenGlError::Create {
            object: "buffer",
            message,
        })?;

        with_copy_write_buffer(gl, raw, || unsafe {
            gl.buffer_data_size(
                glow::COPY_WRITE_BUFFER,
                descriptor.size as i32,
                glow::DYNAMIC_DRAW,
            );
        });

        Ok(Self {
            context: Rc::clone(context),
            raw,
        })
    }

    pub(crate) fn write(&self, offset: u64, data: &[u8]) {
        let gl = &self.context.gl;

        with_copy_write_buffer(gl, self.raw, || unsafe {
            gl.buffer_sub_data_u8_slice(glow::COPY_WRITE_BUFFER, offset as i32, data);
        });
    }
}

impl Drop for OpenGlBuffer {
    fn drop(&mut self) {
        unsafe { self.context.gl.delete_buffer(self.raw) }
    }
}

impl OpenGlTexture {
    pub(crate) fn new(
        context: &Rc<Context>,
        descriptor: &TextureDescriptor<'_>,
    ) -> Result<Self, OpenGlError> {
        if descriptor.dimension != TextureDimension::D2 || descriptor.mip_levels != 1 {
            return Err(OpenGlError::Unsupported {
                operation: "anything but a single level 2D texture",
            });
        }

        let format = convert::pixel_format(descriptor.format)?;

        let _preserved = Preserved::capture(context);
        let gl = &context.gl;

        let raw = unsafe { gl.create_texture() }.map_err(|message| OpenGlError::Create {
            object: "texture",
            message,
        })?;

        unsafe {
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(raw));
            gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MAX_LEVEL, 0);
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MIN_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_parameter_i32(
                glow::TEXTURE_2D,
                glow::TEXTURE_MAG_FILTER,
                glow::NEAREST as i32,
            );
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                format.internal as i32,
                descriptor.size.width as i32,
                descriptor.size.height as i32,
                0,
                format.external,
                format.kind,
                glow::PixelUnpackData::Slice(None),
            );
        }

        Ok(Self {
            context: Rc::clone(context),
            raw,
            format,
            size: [descriptor.size.width, descriptor.size.height],
            srgb: descriptor.format.is_srgb(),
            framebuffer: OnceCell::new(),
        })
    }

    pub(crate) fn render_target(
        &self,
    ) -> Result<(Option<glow::Framebuffer>, [u32; 2], bool), OpenGlError> {
        if let Some(framebuffer) = self.framebuffer.get() {
            return Ok((Some(framebuffer.raw), self.size, self.srgb));
        }

        let framebuffer = OpenGlFramebuffer::new(&self.context, self.raw.0.get())?;
        let raw = framebuffer.raw;

        let _ = self.framebuffer.set(framebuffer);

        Ok((Some(raw), self.size, self.srgb))
    }

    pub(crate) fn write(&self, [x, y]: [u32; 2], data: &[u8], bytes_per_row: u32, size: Extent3d) {
        let _preserved = Preserved::capture(&self.context);
        let gl = &self.context.gl;

        unsafe {
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, None);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.raw));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.pixel_store_i32(
                glow::UNPACK_ROW_LENGTH,
                (bytes_per_row / self.format.bytes) as i32,
            );
            gl.pixel_store_i32(glow::UNPACK_SKIP_ROWS, 0);
            gl.pixel_store_i32(glow::UNPACK_SKIP_PIXELS, 0);
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                x as i32,
                y as i32,
                size.width as i32,
                size.height as i32,
                self.format.external,
                self.format.kind,
                glow::PixelUnpackData::Slice(Some(data)),
            );
        }
    }
}

impl Drop for OpenGlTexture {
    fn drop(&mut self) {
        unsafe { self.context.gl.delete_texture(self.raw) }
    }
}

impl OpenGlFramebuffer {
    pub(crate) fn new(context: &Rc<Context>, texture: u32) -> Result<Self, OpenGlError> {
        let gl = &context.gl;
        let previous =
            NonZeroU32::new(unsafe { gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) } as u32)
                .map(glow::NativeFramebuffer);

        let raw = unsafe { gl.create_framebuffer() }.map_err(|message| OpenGlError::Create {
            object: "framebuffer",
            message,
        })?;

        unsafe {
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, Some(raw));
            gl.framebuffer_texture_2d(
                glow::DRAW_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                NonZeroU32::new(texture).map(glow::NativeTexture),
                0,
            );
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, previous);
        }

        Ok(Self {
            context: Rc::clone(context),
            raw,
        })
    }
}

impl Drop for OpenGlFramebuffer {
    fn drop(&mut self) {
        unsafe { self.context.gl.delete_framebuffer(self.raw) }
    }
}

impl OpenGlSampler {
    pub(crate) fn new(
        context: &Rc<Context>,
        descriptor: &SamplerDescriptor<'_>,
    ) -> Result<Self, OpenGlError> {
        let gl = &context.gl;

        let raw = unsafe { gl.create_sampler() }.map_err(|message| OpenGlError::Create {
            object: "sampler",
            message,
        })?;

        for (parameter, value) in [
            (
                glow::TEXTURE_WRAP_S,
                convert::address_mode(descriptor.address_mode_u),
            ),
            (
                glow::TEXTURE_WRAP_T,
                convert::address_mode(descriptor.address_mode_v),
            ),
            (
                glow::TEXTURE_MAG_FILTER,
                convert::filter(descriptor.mag_filter),
            ),
            (
                glow::TEXTURE_MIN_FILTER,
                convert::filter(descriptor.min_filter),
            ),
        ] {
            unsafe { gl.sampler_parameter_i32(raw, parameter, value) }
        }

        Ok(Self {
            context: Rc::clone(context),
            raw,
        })
    }
}

impl Drop for OpenGlSampler {
    fn drop(&mut self) {
        unsafe { self.context.gl.delete_sampler(self.raw) }
    }
}

impl OpenGlShader {
    pub(crate) fn new(
        context: &Rc<Context>,
        descriptor: &ShaderModuleDescriptor<'_>,
    ) -> Result<Self, OpenGlError> {
        let kind = if descriptor.stage == ShaderStage::VERTEX {
            glow::VERTEX_SHADER
        } else if descriptor.stage == ShaderStage::FRAGMENT {
            glow::FRAGMENT_SHADER
        } else {
            return Err(OpenGlError::Unsupported {
                operation: "compute shaders",
            });
        };
        let gl = &context.gl;

        let raw = unsafe { gl.create_shader(kind) }.map_err(|message| OpenGlError::Create {
            object: "shader",
            message,
        })?;
        let shader = Self {
            context: Rc::clone(context),
            raw,
        };

        unsafe {
            gl.shader_source(raw, descriptor.glsl);
            gl.compile_shader(raw);

            if !gl.get_shader_compile_status(raw) {
                return Err(OpenGlError::Compile {
                    log: gl.get_shader_info_log(raw),
                });
            }
        }

        Ok(shader)
    }
}

impl Drop for OpenGlShader {
    fn drop(&mut self) {
        unsafe { self.context.gl.delete_shader(self.raw) }
    }
}

impl OpenGlPipeline {
    pub(crate) fn new(
        context: &Rc<Context>,
        descriptor: &RenderPipelineDescriptor<'_, OpenGlBackend>,
        vertex_buffers: &[VertexBufferLayout],
    ) -> Result<Self, OpenGlError> {
        let ([target], None) = (descriptor.color_targets, &descriptor.depth) else {
            return Err(OpenGlError::Unsupported {
                operation: "anything but one color target without depth",
            });
        };

        let _preserved = Preserved::capture(context);
        let gl = &context.gl;

        let raw = unsafe { gl.create_program() }.map_err(|message| OpenGlError::Create {
            object: "program",
            message,
        })?;
        let mut program = Program {
            context: Rc::clone(context),
            raw,
            vertex_buffers: vertex_buffers.to_vec(),
            textures: Vec::new(),
            topology: convert::topology(descriptor.primitive.topology),
            cull_mode: descriptor.primitive.cull_mode,
            front_face: descriptor.primitive.front_face,
            blend: target.blend,
            writes: target.writes,
        };

        unsafe {
            for shader in std::iter::once(descriptor.vertex).chain(descriptor.fragment) {
                gl.attach_shader(raw, shader.raw().raw);
            }

            gl.link_program(raw);

            if !gl.get_program_link_status(raw) {
                return Err(OpenGlError::Link {
                    log: gl.get_program_info_log(raw),
                });
            }

            gl.use_program(Some(raw));
        }

        program.bind_uniforms()?;

        Ok(Self(Rc::new(program)))
    }
}

impl Program {
    fn bind_uniforms(&mut self) -> Result<(), OpenGlError> {
        let gl = &self.context.gl;
        let slot = |binding: u32, limit| {
            (binding < limit)
                .then_some(binding)
                .ok_or(OpenGlError::BindingOutOfRange { binding, limit })
        };

        for index in 0..unsafe { gl.get_active_uniforms(self.raw) } {
            let Some(uniform) = (unsafe { gl.get_active_uniform(self.raw, index) }) else {
                continue;
            };
            let Some((texture, sampler)) = uniform
                .name
                .strip_prefix("neon_texture_")
                .and_then(|bindings| bindings.split_once('_'))
                .and_then(|(texture, sampler)| {
                    Some((texture.parse().ok()?, sampler.parse().ok()?))
                })
            else {
                continue;
            };

            let pair = TexturePair {
                texture: slot(texture, TEXTURE_UNITS)?,
                sampler: slot(sampler, TEXTURE_UNITS)?,
            };

            unsafe {
                let location = gl.get_uniform_location(self.raw, &uniform.name);

                gl.uniform_1_i32(location.as_ref(), pair.texture as i32);
            }

            self.textures.push(pair);
        }

        unsafe {
            if let Some(block) = gl.get_uniform_block_index(self.raw, "neon_push_constants") {
                gl.uniform_block_binding(self.raw, block, 0);
            }

            for binding in 0..UNIFORM_SLOTS - 1 {
                let name = format!("neon_uniform_{binding}");

                if let Some(block) = gl.get_uniform_block_index(self.raw, &name) {
                    gl.uniform_block_binding(self.raw, block, binding + 1);
                }
            }
        }

        Ok(())
    }
}

impl Drop for Program {
    fn drop(&mut self) {
        unsafe { self.context.gl.delete_program(self.raw) }
    }
}

fn with_copy_write_buffer(gl: &glow::Context, buffer: glow::Buffer, write: impl FnOnce()) {
    let previous =
        NonZeroU32::new(unsafe { gl.get_parameter_i32(glow::COPY_WRITE_BUFFER_BINDING) } as u32)
            .map(glow::NativeBuffer);

    unsafe { gl.bind_buffer(glow::COPY_WRITE_BUFFER, Some(buffer)) }
    write();
    unsafe { gl.bind_buffer(glow::COPY_WRITE_BUFFER, previous) }
}
