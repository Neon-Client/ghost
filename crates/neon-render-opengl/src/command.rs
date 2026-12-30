use std::{collections::BTreeMap, ops::Range, rc::Rc};

use glow::HasContext;
use neon_render::{
    IndexFormat,
    command::{LoadOp, ScissorRect, Viewport},
    pipeline::{ColorWrites, CullMode, FrontFace, VertexStepMode},
};

use crate::{
    context::{Context, PUSH_CONSTANT_BYTES, TEXTURE_UNITS, UNIFORM_SLOTS},
    convert,
    error::OpenGlError,
    resource::{OpenGlPipeline, Program},
    state::{Preserved, set_blend},
};

#[derive(Clone, Copy)]
struct IndexBuffer {
    format: IndexFormat,
    offset: u64,
}

pub struct OpenGlEncoder {
    context: Rc<Context>,
    program: Option<Rc<Program>>,
    textures: [Option<glow::Texture>; TEXTURE_UNITS as usize],
    samplers: [Option<glow::Sampler>; TEXTURE_UNITS as usize],
    uniforms: BTreeMap<u32, (glow::Buffer, u64, u64)>,
    vertex_buffers: BTreeMap<u32, (glow::Buffer, u64)>,
    index_buffer: Option<IndexBuffer>,
    push_constants: [u8; PUSH_CONSTANT_BYTES],
}

pub struct OpenGlRenderPass {
    context: Rc<Context>,
    height: u32,
    _preserved: Preserved,
}

impl OpenGlEncoder {
    pub(crate) fn new(context: Rc<Context>) -> Self {
        Self {
            context,
            program: None,
            textures: [None; TEXTURE_UNITS as usize],
            samplers: [None; TEXTURE_UNITS as usize],
            uniforms: BTreeMap::new(),
            vertex_buffers: BTreeMap::new(),
            index_buffer: None,
            push_constants: [0; PUSH_CONSTANT_BYTES],
        }
    }

    pub(crate) fn begin_render_pass(
        &mut self,
        framebuffer: Option<glow::Framebuffer>,
        extent: [u32; 2],
        srgb: bool,
        load: LoadOp,
        clear_color: [f32; 4],
    ) -> OpenGlRenderPass {
        OpenGlRenderPass::begin(
            Rc::clone(&self.context),
            framebuffer,
            extent,
            srgb,
            load,
            clear_color,
        )
    }

    pub(crate) fn blit(
        &mut self,
        src: Option<glow::Framebuffer>,
        src_size: [u32; 2],
        dst: Option<glow::Framebuffer>,
        dst_size: [u32; 2],
    ) {
        let _preserved = Preserved::capture(&self.context);
        let gl = &self.context.gl;

        unsafe {
            gl.disable(glow::SCISSOR_TEST);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, src);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, dst);
            gl.blit_framebuffer(
                0,
                0,
                src_size[0] as i32,
                src_size[1] as i32,
                0,
                0,
                dst_size[0] as i32,
                dst_size[1] as i32,
                glow::COLOR_BUFFER_BIT,
                glow::LINEAR,
            );
        }
    }

    pub(crate) fn bind_texture(
        &mut self,
        binding: u32,
        texture: glow::Texture,
    ) -> Result<(), OpenGlError> {
        *unit(&mut self.textures, binding)? = Some(texture);
        Ok(())
    }

    pub(crate) fn bind_sampler(
        &mut self,
        binding: u32,
        sampler: glow::Sampler,
    ) -> Result<(), OpenGlError> {
        *unit(&mut self.samplers, binding)? = Some(sampler);
        Ok(())
    }

    pub(crate) fn bind_uniform(
        &mut self,
        binding: u32,
        buffer: glow::Buffer,
        offset: u64,
        size: u64,
    ) -> Result<(), OpenGlError> {
        let limit = UNIFORM_SLOTS - 1;

        if binding >= limit {
            return Err(OpenGlError::BindingOutOfRange { binding, limit });
        }

        self.uniforms.insert(binding, (buffer, offset, size));
        Ok(())
    }

    pub(crate) fn set_push_constants(
        &mut self,
        offset: u32,
        data: &[u8],
    ) -> Result<(), OpenGlError> {
        let start = offset as usize;

        self.push_constants
            .get_mut(start..start + data.len())
            .ok_or(OpenGlError::Unsupported {
                operation: "push constants beyond 256 bytes",
            })?
            .copy_from_slice(data);

        Ok(())
    }

    pub(crate) fn set_pipeline(&mut self, pipeline: &OpenGlPipeline) {
        self.program = Some(Rc::clone(&pipeline.0));
    }

    pub(crate) fn set_vertex_buffer(&mut self, slot: u32, buffer: glow::Buffer, offset: u64) {
        self.vertex_buffers.insert(slot, (buffer, offset));
    }

    pub(crate) fn set_index_buffer(
        &mut self,
        buffer: glow::Buffer,
        format: IndexFormat,
        offset: u64,
    ) {
        let gl = &self.context.gl;

        unsafe {
            gl.bind_vertex_array(Some(self.context.vertex_array));
            gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(buffer));
        }

        self.index_buffer = Some(IndexBuffer { format, offset });
    }

    pub(crate) fn draw(
        &self,
        vertices: Range<u32>,
        instances: Range<u32>,
    ) -> Result<(), OpenGlError> {
        let topology = self.prepare_draw()?;

        unsafe {
            self.context.gl.draw_arrays_instanced(
                topology,
                vertices.start as i32,
                vertices.len() as i32,
                instances.len() as i32,
            );
        }

        Ok(())
    }

    pub(crate) fn draw_indexed(
        &self,
        indices: Range<u32>,
        base_vertex: i32,
        instances: Range<u32>,
    ) -> Result<(), OpenGlError> {
        let topology = self.prepare_draw()?;
        let Some(IndexBuffer { format, offset }) = self.index_buffer else {
            return Err(OpenGlError::Unsupported {
                operation: "an indexed draw without an index buffer",
            });
        };
        let kind = match format {
            IndexFormat::Uint16 => glow::UNSIGNED_SHORT,
            IndexFormat::Uint32 => glow::UNSIGNED_INT,
        };

        unsafe {
            self.context.gl.draw_elements_instanced_base_vertex(
                topology,
                indices.len() as i32,
                kind,
                (offset + u64::from(indices.start) * format.byte_size()) as i32,
                instances.len() as i32,
                base_vertex,
            );
        }

        Ok(())
    }

    fn prepare_draw(&self) -> Result<u32, OpenGlError> {
        let program = self.program.as_ref().ok_or(OpenGlError::NoPipeline)?;
        let gl = &self.context.gl;

        unsafe {
            gl.use_program(Some(program.raw));
            gl.bind_vertex_array(Some(self.context.vertex_array));

            for (slot, layout) in program.vertex_buffers.iter().enumerate() {
                let Some(&(buffer, offset)) = self.vertex_buffers.get(&(slot as u32)) else {
                    continue;
                };

                gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));

                for attribute in &layout.attributes {
                    let location = attribute.shader_location;
                    let format = convert::attribute(attribute.format);
                    let stride = layout.array_stride as i32;
                    let start = (offset + attribute.offset) as i32;

                    gl.enable_vertex_attrib_array(location);
                    gl.vertex_attrib_divisor(
                        location,
                        u32::from(layout.step_mode == VertexStepMode::Instance),
                    );

                    if format.integer {
                        gl.vertex_attrib_pointer_i32(
                            location,
                            format.components,
                            format.kind,
                            stride,
                            start,
                        );
                    } else {
                        gl.vertex_attrib_pointer_f32(
                            location,
                            format.components,
                            format.kind,
                            format.normalized,
                            stride,
                            start,
                        );
                    }
                }
            }

            for pair in &program.textures {
                gl.active_texture(glow::TEXTURE0 + pair.texture);
                gl.bind_texture(glow::TEXTURE_2D, self.textures[pair.texture as usize]);
                gl.bind_sampler(pair.texture, self.samplers[pair.sampler as usize]);
            }

            gl.bind_buffer(glow::UNIFORM_BUFFER, Some(self.context.push_constants));
            gl.buffer_data_u8_slice(
                glow::UNIFORM_BUFFER,
                &self.push_constants,
                glow::STREAM_DRAW,
            );
            gl.bind_buffer_base(glow::UNIFORM_BUFFER, 0, Some(self.context.push_constants));

            for (&binding, &(buffer, offset, size)) in &self.uniforms {
                gl.bind_buffer_range(
                    glow::UNIFORM_BUFFER,
                    binding + 1,
                    Some(buffer),
                    offset as i32,
                    size as i32,
                );
            }

            apply_fixed_state(gl, program);
        }

        Ok(program.topology)
    }
}

impl OpenGlRenderPass {
    pub(crate) fn begin(
        context: Rc<Context>,
        framebuffer: Option<glow::Framebuffer>,
        [width, height]: [u32; 2],
        srgb: bool,
        load: LoadOp,
        [red, green, blue, alpha]: [f32; 4],
    ) -> Self {
        let preserved = Preserved::capture(&context);
        let gl = &context.gl;

        preserved.neutralize();

        unsafe {
            gl.bind_framebuffer(glow::FRAMEBUFFER, framebuffer);
            gl.viewport(0, 0, width as i32, height as i32);

            if srgb {
                gl.enable(glow::FRAMEBUFFER_SRGB);
            } else {
                gl.disable(glow::FRAMEBUFFER_SRGB);
            }

            if load == LoadOp::Clear {
                gl.clear_color(red, green, blue, alpha);
                gl.clear(glow::COLOR_BUFFER_BIT);
            }

            gl.enable(glow::SCISSOR_TEST);
            gl.scissor(0, 0, width as i32, height as i32);
        }

        Self {
            context,
            height,
            _preserved: preserved,
        }
    }

    pub(crate) fn set_viewport(&self, viewport: &Viewport) {
        let bottom = self.height as f32 - viewport.y - viewport.height;

        unsafe {
            self.context.gl.viewport(
                viewport.x as i32,
                bottom as i32,
                viewport.width as i32,
                viewport.height as i32,
            );
        }
    }

    pub(crate) fn set_scissor(&self, scissor: &ScissorRect) {
        let bottom = self.height.saturating_sub(scissor.y + scissor.height);

        unsafe {
            self.context.gl.scissor(
                scissor.x as i32,
                bottom as i32,
                scissor.width as i32,
                scissor.height as i32,
            );
        }
    }
}

fn unit<T>(units: &mut [T], binding: u32) -> Result<&mut T, OpenGlError> {
    units
        .get_mut(binding as usize)
        .ok_or(OpenGlError::BindingOutOfRange {
            binding,
            limit: TEXTURE_UNITS,
        })
}

unsafe fn apply_fixed_state(gl: &glow::Context, program: &Program) {
    unsafe {
        set_blend(gl, true);
        gl.blend_func_separate(
            convert::blend_factor(program.blend.color.src_factor),
            convert::blend_factor(program.blend.color.dst_factor),
            convert::blend_factor(program.blend.alpha.src_factor),
            convert::blend_factor(program.blend.alpha.dst_factor),
        );
        gl.blend_equation_separate(
            convert::blend_operation(program.blend.color.operation),
            convert::blend_operation(program.blend.alpha.operation),
        );
        gl.color_mask_draw_buffer(
            0,
            program.writes.contains(ColorWrites::RED),
            program.writes.contains(ColorWrites::GREEN),
            program.writes.contains(ColorWrites::BLUE),
            program.writes.contains(ColorWrites::ALPHA),
        );
        gl.front_face(match program.front_face {
            FrontFace::Ccw => glow::CCW,
            FrontFace::Cw => glow::CW,
        });

        match program.cull_mode {
            CullMode::None => gl.disable(glow::CULL_FACE),

            CullMode::Front => {
                gl.enable(glow::CULL_FACE);
                gl.cull_face(glow::FRONT);
            }

            CullMode::Back => {
                gl.enable(glow::CULL_FACE);
                gl.cull_face(glow::BACK);
            }
        }
    }
}
