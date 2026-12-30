use std::{num::NonZeroU32, rc::Rc};

use glow::HasContext;

use crate::context::{Context, TEXTURE_UNITS, UNIFORM_SLOTS};

const CAPABILITIES: [u32; 5] = [
    glow::CULL_FACE,
    glow::DEPTH_TEST,
    glow::SCISSOR_TEST,
    glow::STENCIL_TEST,
    glow::COLOR_LOGIC_OP,
];
const ALPHA_TEST: u32 = 0x0BC0;

const UNPACK: [u32; 4] = [
    glow::UNPACK_ALIGNMENT,
    glow::UNPACK_ROW_LENGTH,
    glow::UNPACK_SKIP_ROWS,
    glow::UNPACK_SKIP_PIXELS,
];

struct UniformSlot {
    buffer: Option<glow::Buffer>,
    offset: i32,
    size: i32,
}

pub(crate) struct Preserved {
    context: Rc<Context>,
    program: Option<glow::Program>,
    vertex_array: Option<glow::VertexArray>,
    array_buffer: Option<glow::Buffer>,
    copy_write_buffer: Option<glow::Buffer>,
    unpack_buffer: Option<glow::Buffer>,
    uniform_buffer: Option<glow::Buffer>,
    uniform_slots: [UniformSlot; UNIFORM_SLOTS as usize],
    active_texture: u32,
    textures: [(Option<glow::Texture>, Option<glow::Sampler>); TEXTURE_UNITS as usize],
    draw_framebuffer: Option<glow::Framebuffer>,
    read_framebuffer: Option<glow::Framebuffer>,
    capabilities: [bool; CAPABILITIES.len()],
    blend: bool,
    alpha_test: bool,
    framebuffer_srgb: bool,
    blend_functions: [i32; 4],
    blend_equations: [i32; 2],
    color_mask: [bool; 4],
    polygon_mode: i32,
    front_face: i32,
    cull_face: i32,
    viewport: [i32; 4],
    scissor: [i32; 4],
    clear_color: [f32; 4],
    unpack: [i32; UNPACK.len()],
}

impl Preserved {
    pub fn capture(context: &Rc<Context>) -> Self {
        let gl = &context.gl;

        unsafe {
            let integer = |parameter| gl.get_parameter_i32(parameter);
            let name = |parameter| NonZeroU32::new(integer(parameter) as u32);

            let active_texture = integer(glow::ACTIVE_TEXTURE) as u32;
            let textures = std::array::from_fn(|unit| {
                gl.active_texture(glow::TEXTURE0 + unit as u32);

                (
                    name(glow::TEXTURE_BINDING_2D).map(glow::NativeTexture),
                    name(glow::SAMPLER_BINDING).map(glow::NativeSampler),
                )
            });

            let uniform_slots = std::array::from_fn(|index| {
                let indexed = |parameter| gl.get_parameter_indexed_i32(parameter, index as u32);

                UniformSlot {
                    buffer: NonZeroU32::new(indexed(glow::UNIFORM_BUFFER_BINDING) as u32)
                        .map(glow::NativeBuffer),
                    offset: indexed(glow::UNIFORM_BUFFER_START),
                    size: indexed(glow::UNIFORM_BUFFER_SIZE),
                }
            });

            let mut polygon_mode = [0; 2];

            gl.get_parameter_i32_slice(glow::POLYGON_MODE, &mut polygon_mode);

            let mut viewport = [0; 4];

            gl.get_parameter_i32_slice(glow::VIEWPORT, &mut viewport);

            let mut scissor = [0; 4];

            gl.get_parameter_i32_slice(glow::SCISSOR_BOX, &mut scissor);

            let mut clear_color = [0.0; 4];

            gl.get_parameter_f32_slice(glow::COLOR_CLEAR_VALUE, &mut clear_color);

            Self {
                context: Rc::clone(context),
                program: name(glow::CURRENT_PROGRAM).map(glow::NativeProgram),
                vertex_array: name(glow::VERTEX_ARRAY_BINDING).map(glow::NativeVertexArray),
                array_buffer: name(glow::ARRAY_BUFFER_BINDING).map(glow::NativeBuffer),
                copy_write_buffer: name(glow::COPY_WRITE_BUFFER_BINDING).map(glow::NativeBuffer),
                unpack_buffer: name(glow::PIXEL_UNPACK_BUFFER_BINDING).map(glow::NativeBuffer),
                uniform_buffer: name(glow::UNIFORM_BUFFER_BINDING).map(glow::NativeBuffer),
                uniform_slots,
                active_texture,
                textures,
                draw_framebuffer: name(glow::DRAW_FRAMEBUFFER_BINDING).map(glow::NativeFramebuffer),
                read_framebuffer: name(glow::READ_FRAMEBUFFER_BINDING).map(glow::NativeFramebuffer),
                capabilities: CAPABILITIES.map(|capability| gl.is_enabled(capability)),
                blend: is_blend_enabled(context),
                alpha_test: context.compatibility && gl.is_enabled(ALPHA_TEST),
                framebuffer_srgb: gl.is_enabled(glow::FRAMEBUFFER_SRGB),
                blend_functions: [
                    glow::BLEND_SRC_RGB,
                    glow::BLEND_DST_RGB,
                    glow::BLEND_SRC_ALPHA,
                    glow::BLEND_DST_ALPHA,
                ]
                .map(integer),
                blend_equations: [glow::BLEND_EQUATION_RGB, glow::BLEND_EQUATION_ALPHA]
                    .map(integer),
                color_mask: gl.get_parameter_bool_array(glow::COLOR_WRITEMASK),
                polygon_mode: polygon_mode[0],
                front_face: integer(glow::FRONT_FACE),
                cull_face: integer(glow::CULL_FACE_MODE),
                viewport,
                scissor,
                clear_color,
                unpack: UNPACK.map(integer),
            }
        }
    }

    pub fn neutralize(&self) {
        let gl = &self.context.gl;

        unsafe {
            for capability in CAPABILITIES {
                gl.disable(capability);
            }

            if self.context.compatibility {
                gl.disable(ALPHA_TEST);
            }

            set_blend(gl, false);
            gl.polygon_mode(glow::FRONT_AND_BACK, glow::FILL);
            gl.color_mask_draw_buffer(0, true, true, true, true);
        }
    }
}

impl Drop for Preserved {
    fn drop(&mut self) {
        let gl = &self.context.gl;
        let toggle = |capability, enabled| unsafe {
            if enabled {
                gl.enable(capability);
            } else {
                gl.disable(capability);
            }
        };

        for (capability, enabled) in CAPABILITIES.into_iter().zip(self.capabilities) {
            toggle(capability, enabled);
        }

        toggle(glow::FRAMEBUFFER_SRGB, self.framebuffer_srgb);
        unsafe { set_blend(gl, self.blend) }

        if self.context.compatibility {
            toggle(ALPHA_TEST, self.alpha_test);
        }

        unsafe {
            gl.use_program(self.program);
            gl.bind_vertex_array(self.vertex_array);
            gl.bind_buffer(glow::ARRAY_BUFFER, self.array_buffer);
            gl.bind_buffer(glow::COPY_WRITE_BUFFER, self.copy_write_buffer);
            gl.bind_buffer(glow::PIXEL_UNPACK_BUFFER, self.unpack_buffer);

            for (index, slot) in self.uniform_slots.iter().enumerate() {
                if slot.size > 0 {
                    gl.bind_buffer_range(
                        glow::UNIFORM_BUFFER,
                        index as u32,
                        slot.buffer,
                        slot.offset,
                        slot.size,
                    );
                } else {
                    gl.bind_buffer_base(glow::UNIFORM_BUFFER, index as u32, slot.buffer);
                }
            }

            gl.bind_buffer(glow::UNIFORM_BUFFER, self.uniform_buffer);

            for (unit, (texture, sampler)) in self.textures.iter().enumerate() {
                gl.active_texture(glow::TEXTURE0 + unit as u32);
                gl.bind_texture(glow::TEXTURE_2D, *texture);
                gl.bind_sampler(unit as u32, *sampler);
            }

            gl.active_texture(self.active_texture);
            gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, self.draw_framebuffer);
            gl.bind_framebuffer(glow::READ_FRAMEBUFFER, self.read_framebuffer);

            let [
                source_color,
                destination_color,
                source_alpha,
                destination_alpha,
            ] = self.blend_functions.map(|value| value as u32);

            gl.blend_func_separate(
                source_color,
                destination_color,
                source_alpha,
                destination_alpha,
            );

            let [color, alpha] = self.blend_equations.map(|value| value as u32);

            gl.blend_equation_separate(color, alpha);

            let [red, green, blue, opacity] = self.color_mask;

            gl.color_mask_draw_buffer(0, red, green, blue, opacity);

            gl.polygon_mode(glow::FRONT_AND_BACK, self.polygon_mode as u32);
            gl.front_face(self.front_face as u32);
            gl.cull_face(self.cull_face as u32);

            let [x, y, width, height] = self.viewport;

            gl.viewport(x, y, width, height);

            let [x, y, width, height] = self.scissor;

            gl.scissor(x, y, width, height);

            let [red, green, blue, opacity] = self.clear_color;

            gl.clear_color(red, green, blue, opacity);

            for (parameter, value) in UNPACK.into_iter().zip(self.unpack) {
                gl.pixel_store_i32(parameter, value);
            }
        }
    }
}

unsafe fn is_blend_enabled(context: &Context) -> bool {
    match context.is_enabled_i {
        Some(is_enabled_i) => unsafe { is_enabled_i(glow::BLEND, 0) != 0 },
        None => unsafe { context.gl.is_enabled(glow::BLEND) },
    }
}

pub(crate) unsafe fn set_blend(gl: &glow::Context, enabled: bool) {
    unsafe {
        if enabled {
            gl.enable_draw_buffer(glow::BLEND, 0);
        } else {
            gl.disable_draw_buffer(glow::BLEND, 0);
        }
    }
}
