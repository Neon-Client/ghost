use std::{
    ffi::c_void,
    num::NonZeroU32,
    sync::{
        OnceLock,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

use glow::HasContext;
use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    DetourResult, GameClasses, Invocation, JvmError, Member, Outcome, Value, call_method,
};
use neon_sdk::{SdkError, entity_highlight, has_entity_highlights, mark_legacy_mask_texture};
use parking_lot::Mutex;

use crate::{argentum, astatine, badlion, labymod, mappings::Mappings, polydium};

const LEGACY_GET_ADDRESS: Member = Member::new(
    "org.lwjgl.opengl.GLContext",
    "getFunctionAddress",
    "(Ljava/lang/String;)J",
);

const MASK_VERTEX_SHADER: &str = r#"#version 120
varying vec2 v_uv;
void main() {
    v_uv = (gl_TextureMatrix[0] * gl_MultiTexCoord0).xy;
    gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex;
}
"#;

const MASK_FRAGMENT_SHADER: &str = r#"#version 120
uniform vec4 u_color;
uniform sampler2D u_texture;
uniform int u_textured;
varying vec2 v_uv;
void main() {
    if (u_textured != 0 && texture2D(u_texture, v_uv).a < 0.1) {
        discard;
    }
    gl_FragColor = u_color;
}
"#;

const FLATTEN_VERTEX_SHADER: &str = r#"#version 120
attribute vec2 a_position;
varying vec2 v_uv;
void main() {
    v_uv = a_position * 0.5 + 0.5;
    gl_Position = vec4(a_position, 0.0, 1.0);
}
"#;

const FLATTEN_FRAGMENT_SHADER: &str = r#"#version 120
uniform vec4 u_color;
uniform sampler2D u_coverage;
varying vec2 v_uv;
void main() {
    vec4 covered = texture2D(u_coverage, v_uv);
    if (covered.r + covered.g + covered.b + covered.a <= 0.0) {
        discard;
    }
    gl_FragColor = u_color;
}
"#;

struct RenderThreadOnly<T>(T);

unsafe impl<T> Send for RenderThreadOnly<T> {}

#[derive(Clone, Copy, PartialEq, Eq)]
enum StateRoute {
    Direct,
    LabyMod,
}

struct ColorTarget {
    fbo: glow::Framebuffer,
    texture: glow::Texture,
}

struct Flatten {
    coverage: ColorTarget,
    program: glow::Program,
    color_location: Option<glow::UniformLocation>,
    coverage_location: Option<glow::UniformLocation>,
    vertex_array: glow::VertexArray,
    vertices: glow::Buffer,
}

struct SavedState {
    fbo: Option<glow::Framebuffer>,
    program: Option<glow::Program>,
    depth: bool,
    blend: bool,
    cull: bool,
}

struct MaskTarget {
    gl: glow::Context,
    route: StateRoute,
    target: ColorTarget,
    flatten: Option<Flatten>,
    program: glow::Program,
    color_location: Option<glow::UniformLocation>,
    texture_location: Option<glow::UniformLocation>,
    textured_location: Option<glow::UniformLocation>,
    extent: [u32; 2],
    fixed_size: bool,
}

static INSTALLED: AtomicBool = AtomicBool::new(false);
static IN_MASK_PASS: AtomicBool = AtomicBool::new(false);
static CURRENT_HIGHLIGHT: AtomicU32 = AtomicU32::new(0);
static MASK: Mutex<Option<RenderThreadOnly<MaskTarget>>> = Mutex::new(None);
static GAME_CLEAR_COLOR: OnceLock<Option<&'static Member>> = OnceLock::new();

pub(crate) fn release_render_resources() {
    if let Some(RenderThreadOnly(mask)) = MASK.lock().take() {
        unsafe {
            mask.gl.delete_framebuffer(mask.target.fbo);

            if !mask.fixed_size {
                mask.gl.delete_texture(mask.target.texture);
            }

            mask.gl.delete_program(mask.program);

            if let Some(flatten) = mask.flatten {
                mask.gl.delete_framebuffer(flatten.coverage.fbo);
                mask.gl.delete_texture(flatten.coverage.texture);
                mask.gl.delete_program(flatten.program);
                mask.gl.delete_vertex_array(flatten.vertex_array);
                mask.gl.delete_buffer(flatten.vertices);
            }
        }
    }
}

pub(crate) fn install(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    argentum::render_highlighted_entities_immediately(env, classes, &mappings.get_entity_id)?;
    argentum::keep_highlighted_entities_visible(env, classes, &mappings.get_entity_id)?;
    labymod::keep_highlighted_entities_visible(env, classes, &mappings.get_entity_id)?;

    let _ = GAME_CLEAR_COLOR.set(mappings.gl_clear_color.as_ref());

    for target in mappings.mask_hooks {
        install_mask_hook(env, classes, target, &mappings.get_entity_id)?;
    }

    if let (Some(render_cloak), Some(do_render_living)) =
        (&mappings.render_cloak, &mappings.do_render_living)
    {
        install_entity_tracker(env, classes, do_render_living, &mappings.get_entity_id)?;
        install_cloak_hook(env, classes, render_cloak)?;
    }

    for glint in mappings.glint_hooks {
        let _ = neon_jvm::hook_guarded(
            env,
            classes,
            glint,
            || IN_MASK_PASS.load(Ordering::Relaxed),
            |_env, _invocation| {
                if IN_MASK_PASS.load(Ordering::SeqCst) {
                    Ok(Outcome::Cancel)
                } else {
                    Ok(Outcome::Proceed)
                }
            },
        );
    }

    for enchanted in [&mappings.item_has_effect, &mappings.item_is_enchanted] {
        let _ = neon_jvm::hook_guarded(
            env,
            classes,
            enchanted,
            || IN_MASK_PASS.load(Ordering::Relaxed),
            |_env, _invocation| {
                if IN_MASK_PASS.load(Ordering::SeqCst) {
                    Ok(Outcome::Return(Value::Boolean(false)))
                } else {
                    Ok(Outcome::Proceed)
                }
            },
        );
    }

    Ok(())
}

pub(crate) fn is_highlighted<'local>(
    env: &mut Env<'local>,
    invocation: &Invocation<'local>,
    get_entity_id: &Member,
) -> Result<bool, JvmError> {
    let Some(Value::Object(entity)) = invocation.arguments().first() else {
        return Ok(false);
    };

    if entity.is_null() {
        return Ok(false);
    }

    let id = call_method(env, entity, get_entity_id, &[])?.i()?;

    Ok(entity_highlight(id).is_some())
}

fn install_entity_tracker(
    env: &mut Env,
    classes: &GameClasses,
    do_render_entity: &Member,
    get_entity_id: &'static Member,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        do_render_entity,
        has_entity_highlights,
        move |env, invocation| {
            if !has_entity_highlights() {
                return Ok(Outcome::Proceed);
            }

            let Some(Value::Object(entity)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            if entity.is_null() {
                return Ok(Outcome::Proceed);
            }

            let id = call_method(env, entity, get_entity_id, &[])?.i()?;
            let encoded = entity_highlight(id).map_or(0, |color| color | 0xFF00_0000);
            let prev = CURRENT_HIGHLIGHT.swap(encoded, Ordering::SeqCst);
            let result = invocation.call_original(env);

            CURRENT_HIGHLIGHT.store(prev, Ordering::SeqCst);

            Ok(Outcome::Return(result?))
        },
    )?;

    Ok(())
}

fn install_cloak_hook(
    env: &mut Env,
    classes: &GameClasses,
    target: &Member,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        target,
        || {
            !IN_MASK_PASS.load(Ordering::Relaxed)
                && has_entity_highlights()
                && CURRENT_HIGHLIGHT.load(Ordering::Relaxed) != 0
        },
        move |env, invocation| {
            if IN_MASK_PASS.load(Ordering::SeqCst) || !has_entity_highlights() {
                return Ok(Outcome::Proceed);
            }

            let encoded = CURRENT_HIGHLIGHT.load(Ordering::SeqCst);

            if encoded == 0 {
                return Ok(Outcome::Proceed);
            }

            run_mask_pass(env, invocation, encoded & 0x00FF_FFFF)
        },
    )?;

    Ok(())
}

fn install_mask_hook(
    env: &mut Env,
    classes: &GameClasses,
    target: &Member,
    get_entity_id: &'static Member,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        target,
        || !IN_MASK_PASS.load(Ordering::Relaxed) && has_entity_highlights(),
        move |env, invocation| {
            if IN_MASK_PASS.load(Ordering::SeqCst) || !has_entity_highlights() {
                return Ok(Outcome::Proceed);
            }

            let Some(Value::Object(entity)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            if entity.is_null() {
                return Ok(Outcome::Proceed);
            }

            let id = call_method(env, entity, get_entity_id, &[])?.i()?;
            let Some(color) = entity_highlight(id) else {
                return Ok(Outcome::Proceed);
            };

            run_mask_pass(env, invocation, color)
        },
    )?;

    Ok(())
}

fn run_mask_pass<'local>(
    env: &mut Env<'local>,
    invocation: &mut Invocation<'local>,
    color: u32,
) -> DetourResult<'local> {
    let base_result = invocation.call_original(env)?;

    let backend = neon_sdk::backend()?;
    let classes = backend.classes();
    let mut guard = MASK.lock();

    if guard.is_none() {
        if astatine::lacks_gl(env, classes)? {
            return Ok(Outcome::Return(base_result));
        }

        let Some(created) = create_mask_target(env, classes) else {
            return Ok(Outcome::Return(base_result));
        };

        *guard = Some(RenderThreadOnly(created));
    }

    let Some(RenderThreadOnly(mask)) = guard.as_mut() else {
        return Ok(Outcome::Return(base_result));
    };

    let textured = unsafe { mask.gl.is_enabled(glow::TEXTURE_2D) };

    if !textured {
        return Ok(Outcome::Return(base_result));
    }

    let mut viewport = [0i32; 4];

    unsafe {
        mask.gl
            .get_parameter_i32_slice(glow::VIEWPORT, &mut viewport)
    };

    mask.ensure_size(
        env,
        classes,
        [viewport[2].max(1) as u32, viewport[3].max(1) as u32],
    )?;

    let saved = mask.save_state();
    let color = [
        ((color >> 16) & 0xFF) as f32 / 255.0,
        ((color >> 8) & 0xFF) as f32 / 255.0,
        (color & 0xFF) as f32 / 255.0,
    ];
    let first_this_frame = mark_legacy_mask_texture(mask.target.texture.0.get(), mask.extent);

    if first_this_frame {
        badlion::keep_entity_boost_disabled(env, classes);
        mask.bind_framebuffer(env, classes, Some(mask.target.fbo))?;
        mask.clear(env, classes);
    }

    match &mask.flatten {
        Some(flatten) => {
            mask.bind_framebuffer(env, classes, Some(flatten.coverage.fbo))?;
            mask.clear(env, classes);
        }

        None => mask.bind_framebuffer(env, classes, Some(mask.target.fbo))?,
    }

    for capability in [glow::DEPTH_TEST, glow::BLEND, glow::CULL_FACE] {
        mask.set_enabled(env, classes, capability, false)?;
    }

    mask.use_program(env, classes, Some(mask.program))?;

    unsafe {
        mask.gl.uniform_4_f32(
            mask.color_location.as_ref(),
            color[0],
            color[1],
            color[2],
            1.0,
        );
        mask.gl.uniform_1_i32(mask.texture_location.as_ref(), 0);
        mask.gl
            .uniform_1_i32(mask.textured_location.as_ref(), i32::from(textured));
    }

    IN_MASK_PASS.store(true, Ordering::SeqCst);

    let mask_result = invocation.call_original(env);

    IN_MASK_PASS.store(false, Ordering::SeqCst);

    if let Some(flatten) = &mask.flatten {
        mask.flatten_coverage(env, classes, flatten, color)?;
    }

    mask.restore_state(env, classes, &saved)?;

    let _ = mask_result;

    Ok(Outcome::Return(base_result))
}

impl MaskTarget {
    fn ensure_size(
        &mut self,
        env: &mut Env,
        classes: &GameClasses,
        extent: [u32; 2],
    ) -> Result<(), JvmError> {
        if self.extent == extent {
            return Ok(());
        }

        if self.fixed_size {
            return self.rebuild(env, classes, extent);
        }

        let previous = unsafe { self.gl.get_parameter_i32(glow::TEXTURE_BINDING_2D) };

        for texture in [
            Some(self.target.texture),
            self.flatten
                .as_ref()
                .map(|flatten| flatten.coverage.texture),
        ]
        .into_iter()
        .flatten()
        {
            bind_texture(env, classes, &self.gl, self.route, Some(texture))?;
            allocate_texture(env, classes, &self.gl, self.route, extent)?;
        }

        bind_texture(
            env,
            classes,
            &self.gl,
            self.route,
            NonZeroU32::new(previous.max(0) as u32).map(glow::NativeTexture),
        )?;

        self.extent = extent;

        Ok(())
    }

    fn rebuild(
        &mut self,
        env: &mut Env,
        classes: &GameClasses,
        extent: [u32; 2],
    ) -> Result<(), JvmError> {
        let gl = &self.gl;
        let previous_fbo = unsafe { gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) };
        let previous_texture = unsafe { gl.get_parameter_i32(glow::TEXTURE_BINDING_2D) };

        unsafe { gl.delete_framebuffer(self.target.fbo) };

        if let Some(target) = create_color_target(env, classes, gl, self.route, extent) {
            self.target = target;
            self.extent = extent;
        }

        bind_framebuffer(
            env,
            classes,
            gl,
            self.route,
            NonZeroU32::new(previous_fbo.max(0) as u32).map(glow::NativeFramebuffer),
        )?;
        bind_texture(
            env,
            classes,
            gl,
            self.route,
            NonZeroU32::new(previous_texture.max(0) as u32).map(glow::NativeTexture),
        )
    }

    fn save_state(&self) -> SavedState {
        let gl = &self.gl;

        unsafe {
            SavedState {
                fbo: NonZeroU32::new(
                    gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING).max(0) as u32
                )
                .map(glow::NativeFramebuffer),
                program: NonZeroU32::new(gl.get_parameter_i32(glow::CURRENT_PROGRAM).max(0) as u32)
                    .map(glow::NativeProgram),
                depth: gl.is_enabled(glow::DEPTH_TEST),
                blend: gl.is_enabled(glow::BLEND),
                cull: gl.is_enabled(glow::CULL_FACE),
            }
        }
    }

    fn restore_state(
        &self,
        env: &mut Env,
        classes: &GameClasses,
        saved: &SavedState,
    ) -> Result<(), JvmError> {
        self.use_program(env, classes, saved.program)?;

        for (capability, enabled) in [
            (glow::DEPTH_TEST, saved.depth),
            (glow::BLEND, saved.blend),
            (glow::CULL_FACE, saved.cull),
        ] {
            self.set_enabled(env, classes, capability, enabled)?;
        }

        self.bind_framebuffer(env, classes, saved.fbo)
    }

    fn clear(&self, env: &mut Env, classes: &GameClasses) {
        if self.fixed_size
            && let Some(clear_color) = GAME_CLEAR_COLOR.get().copied().flatten()
        {
            let transparent = [JValue::Float(0.0); 4];

            if classes.call_static(env, clear_color, &transparent).is_ok() {
                unsafe { self.gl.clear(glow::COLOR_BUFFER_BIT) };
            }

            return;
        }

        let mut previous = [0.0f32; 4];

        unsafe {
            self.gl
                .get_parameter_f32_slice(glow::COLOR_CLEAR_VALUE, &mut previous);
            self.gl.clear_color(0.0, 0.0, 0.0, 0.0);
            self.gl.clear(glow::COLOR_BUFFER_BIT);
            self.gl
                .clear_color(previous[0], previous[1], previous[2], previous[3]);
        }
    }

    fn flatten_coverage(
        &self,
        env: &mut Env,
        classes: &GameClasses,
        flatten: &Flatten,
        color: [f32; 3],
    ) -> Result<(), JvmError> {
        let gl = &self.gl;
        let unit = unsafe { gl.get_parameter_i32(glow::ACTIVE_TEXTURE) } - glow::TEXTURE0 as i32;
        let previous_texture = unsafe { gl.get_parameter_i32(glow::TEXTURE_BINDING_2D) };
        let previous_vertex_array = unsafe { gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING) };

        self.bind_framebuffer(env, classes, Some(self.target.fbo))?;
        self.use_program(env, classes, Some(flatten.program))?;

        for capability in [glow::DEPTH_TEST, glow::BLEND, glow::CULL_FACE] {
            self.set_enabled(env, classes, capability, false)?;
        }

        bind_texture(env, classes, gl, self.route, Some(flatten.coverage.texture))?;
        bind_vertex_array(env, classes, gl, self.route, Some(flatten.vertex_array))?;

        unsafe {
            gl.uniform_4_f32(
                flatten.color_location.as_ref(),
                color[0],
                color[1],
                color[2],
                1.0,
            );
            gl.uniform_1_i32(flatten.coverage_location.as_ref(), unit.max(0));
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }

        bind_vertex_array(
            env,
            classes,
            gl,
            self.route,
            NonZeroU32::new(previous_vertex_array.max(0) as u32).map(glow::NativeVertexArray),
        )?;
        bind_texture(
            env,
            classes,
            gl,
            self.route,
            NonZeroU32::new(previous_texture.max(0) as u32).map(glow::NativeTexture),
        )
    }

    fn bind_framebuffer(
        &self,
        env: &mut Env,
        classes: &GameClasses,
        fbo: Option<glow::Framebuffer>,
    ) -> Result<(), JvmError> {
        bind_framebuffer(env, classes, &self.gl, self.route, fbo)
    }

    fn use_program(
        &self,
        env: &mut Env,
        classes: &GameClasses,
        program: Option<glow::Program>,
    ) -> Result<(), JvmError> {
        match self.route {
            StateRoute::Direct => unsafe { self.gl.use_program(program) },

            StateRoute::LabyMod => {
                labymod::use_program(env, classes, program.map_or(0, |program| program.0.get()))?;
            }
        }

        Ok(())
    }

    fn set_enabled(
        &self,
        env: &mut Env,
        classes: &GameClasses,
        capability: u32,
        enabled: bool,
    ) -> Result<(), JvmError> {
        match self.route {
            StateRoute::Direct if enabled => unsafe { self.gl.enable(capability) },
            StateRoute::Direct => unsafe { self.gl.disable(capability) },
            StateRoute::LabyMod => labymod::set_enabled(env, classes, capability, enabled)?,
        }

        Ok(())
    }
}

fn bind_framebuffer(
    env: &mut Env,
    classes: &GameClasses,
    gl: &glow::Context,
    route: StateRoute,
    fbo: Option<glow::Framebuffer>,
) -> Result<(), JvmError> {
    match route {
        StateRoute::Direct => unsafe { gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, fbo) },
        StateRoute::LabyMod => labymod::bind_framebuffer(
            env,
            classes,
            glow::DRAW_FRAMEBUFFER,
            fbo.map_or(0, |fbo| fbo.0.get()),
        )?,
    }

    Ok(())
}

fn bind_texture(
    env: &mut Env,
    classes: &GameClasses,
    gl: &glow::Context,
    route: StateRoute,
    texture: Option<glow::Texture>,
) -> Result<(), JvmError> {
    match route {
        StateRoute::Direct => unsafe { gl.bind_texture(glow::TEXTURE_2D, texture) },
        StateRoute::LabyMod => labymod::bind_texture(
            env,
            classes,
            glow::TEXTURE_2D,
            texture.map_or(0, |texture| texture.0.get()),
        )?,
    }

    Ok(())
}

fn bind_vertex_array(
    env: &mut Env,
    classes: &GameClasses,
    gl: &glow::Context,
    route: StateRoute,
    vertex_array: Option<glow::VertexArray>,
) -> Result<(), JvmError> {
    match route {
        StateRoute::Direct => unsafe { gl.bind_vertex_array(vertex_array) },
        StateRoute::LabyMod => labymod::bind_vertex_array(
            env,
            classes,
            vertex_array.map_or(0, |vertex_array| vertex_array.0.get()),
        )?,
    }

    Ok(())
}

fn allocate_texture(
    env: &mut Env,
    classes: &GameClasses,
    gl: &glow::Context,
    route: StateRoute,
    extent: [u32; 2],
) -> Result<(), JvmError> {
    match route {
        StateRoute::Direct => unsafe {
            gl.tex_image_2d(
                glow::TEXTURE_2D,
                0,
                glow::RGBA8 as i32,
                extent[0] as i32,
                extent[1] as i32,
                0,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(None),
            );
        },

        StateRoute::LabyMod => labymod::allocate_texture(
            env,
            classes,
            glow::TEXTURE_2D,
            glow::RGBA8,
            extent,
            glow::RGBA,
            glow::UNSIGNED_BYTE,
        )?,
    }

    Ok(())
}

fn create_color_target(
    env: &mut Env,
    classes: &GameClasses,
    gl: &glow::Context,
    route: StateRoute,
    extent: [u32; 2],
) -> Option<ColorTarget> {
    let (texture, fbo) = match route {
        StateRoute::Direct => unsafe { (gl.create_texture().ok()?, gl.create_framebuffer().ok()?) },
        StateRoute::LabyMod => (
            glow::NativeTexture(NonZeroU32::new(labymod::gen_texture(env, classes).ok()?)?),
            glow::NativeFramebuffer(NonZeroU32::new(
                labymod::gen_framebuffer(env, classes).ok()?,
            )?),
        ),
    };

    bind_texture(env, classes, gl, route, Some(texture)).ok()?;

    unsafe {
        for (parameter, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
            (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, parameter, value as i32);
        }
    }

    allocate_texture(env, classes, gl, route, extent).ok()?;
    bind_framebuffer(env, classes, gl, route, Some(fbo)).ok()?;

    match route {
        StateRoute::Direct => unsafe {
            gl.framebuffer_texture_2d(
                glow::DRAW_FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );
        },

        StateRoute::LabyMod => labymod::attach_color_texture(
            env,
            classes,
            glow::DRAW_FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            texture.0.get(),
        )
        .ok()?,
    }

    Some(ColorTarget { fbo, texture })
}

fn create_flatten(
    env: &mut Env,
    classes: &GameClasses,
    gl: &glow::Context,
    route: StateRoute,
) -> Option<Flatten> {
    const FULLSCREEN_TRIANGLE: [f32; 6] = [-1.0, -1.0, 3.0, -1.0, -1.0, 3.0];

    let coverage = create_color_target(env, classes, gl, route, [1, 1])?;
    let program = compile_program(
        gl,
        FLATTEN_VERTEX_SHADER,
        FLATTEN_FRAGMENT_SHADER,
        Some("a_position"),
    )?;
    let color_location = unsafe { gl.get_uniform_location(program, "u_color") };
    let coverage_location = unsafe { gl.get_uniform_location(program, "u_coverage") };

    let previous_vertex_array = unsafe { gl.get_parameter_i32(glow::VERTEX_ARRAY_BINDING) };
    let previous_buffer = unsafe { gl.get_parameter_i32(glow::ARRAY_BUFFER_BINDING) };

    let vertex_array = unsafe { gl.create_vertex_array() }.ok()?;
    let vertices = unsafe { gl.create_buffer() }.ok()?;

    bind_vertex_array(env, classes, gl, route, Some(vertex_array)).ok()?;

    unsafe {
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(vertices));
        gl.buffer_data_u8_slice(
            glow::ARRAY_BUFFER,
            std::slice::from_raw_parts(
                FULLSCREEN_TRIANGLE.as_ptr().cast(),
                size_of_val(&FULLSCREEN_TRIANGLE),
            ),
            glow::STATIC_DRAW,
        );
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, 0, 0);
        gl.bind_buffer(
            glow::ARRAY_BUFFER,
            NonZeroU32::new(previous_buffer.max(0) as u32).map(glow::NativeBuffer),
        );
    }

    bind_vertex_array(
        env,
        classes,
        gl,
        route,
        NonZeroU32::new(previous_vertex_array.max(0) as u32).map(glow::NativeVertexArray),
    )
    .ok()?;

    Some(Flatten {
        coverage,
        program,
        color_location,
        coverage_location,
        vertex_array,
        vertices,
    })
}

fn create_mask_target(env: &mut Env, classes: &GameClasses) -> Option<MaskTarget> {
    let provider = modern_function_provider(env, classes);
    let uses_astatine = astatine::uses_astatine(env, classes).ok()?;
    let uses_vulkan = !uses_astatine && polydium::uses_vulkan(env, classes).ok()?;

    let gl = unsafe {
        glow::Context::from_loader_function(|name| {
            if uses_astatine {
                astatine::proc_address(name)
            } else if uses_vulkan {
                polydium::proc_address(name)
            } else {
                resolve_proc(env, classes, provider.as_ref(), name)
            }
            .unwrap_or(std::ptr::null())
        })
    };
    let route = if labymod::tracks_gl_state(env, classes) {
        StateRoute::LabyMod
    } else {
        StateRoute::Direct
    };

    let previous_fbo = unsafe { gl.get_parameter_i32(glow::DRAW_FRAMEBUFFER_BINDING) };
    let previous_texture = unsafe { gl.get_parameter_i32(glow::TEXTURE_BINDING_2D) };

    let target = create_color_target(env, classes, &gl, route, [1, 1])?;
    let flatten = match route {
        StateRoute::Direct => None,
        StateRoute::LabyMod => Some(create_flatten(env, classes, &gl, route)?),
    };

    bind_framebuffer(
        env,
        classes,
        &gl,
        route,
        NonZeroU32::new(previous_fbo.max(0) as u32).map(glow::NativeFramebuffer),
    )
    .ok()?;
    bind_texture(
        env,
        classes,
        &gl,
        route,
        NonZeroU32::new(previous_texture.max(0) as u32).map(glow::NativeTexture),
    )
    .ok()?;

    let program = compile_program(&gl, MASK_VERTEX_SHADER, MASK_FRAGMENT_SHADER, None)?;
    let color_location = unsafe { gl.get_uniform_location(program, "u_color") };
    let texture_location = unsafe { gl.get_uniform_location(program, "u_texture") };
    let textured_location = unsafe { gl.get_uniform_location(program, "u_textured") };

    Some(MaskTarget {
        gl,
        route,
        target,
        flatten,
        program,
        color_location,
        texture_location,
        textured_location,
        extent: [1, 1],
        fixed_size: uses_astatine,
    })
}

fn compile_program(
    gl: &glow::Context,
    vertex_source: &str,
    fragment_source: &str,
    position_attribute: Option<&str>,
) -> Option<glow::Program> {
    unsafe {
        let vs = gl.create_shader(glow::VERTEX_SHADER).ok()?;

        gl.shader_source(vs, vertex_source);
        gl.compile_shader(vs);

        if !gl.get_shader_compile_status(vs) {
            gl.delete_shader(vs);
            return None;
        }

        let fs = gl.create_shader(glow::FRAGMENT_SHADER).ok()?;

        gl.shader_source(fs, fragment_source);
        gl.compile_shader(fs);

        if !gl.get_shader_compile_status(fs) {
            gl.delete_shader(vs);
            gl.delete_shader(fs);
            return None;
        }

        let program = gl.create_program().ok()?;

        gl.attach_shader(program, vs);
        gl.attach_shader(program, fs);

        if let Some(attribute) = position_attribute {
            gl.bind_attrib_location(program, 0, attribute);
        }

        gl.link_program(program);
        gl.detach_shader(program, vs);
        gl.detach_shader(program, fs);
        gl.delete_shader(vs);
        gl.delete_shader(fs);

        if !gl.get_program_link_status(program) {
            gl.delete_program(program);
            return None;
        }

        Some(program)
    }
}

fn modern_function_provider<'local>(
    env: &mut Env<'local>,
    classes: &GameClasses,
) -> Option<JObject<'local>> {
    const GET_PROVIDER: Member = Member::new(
        "org.lwjgl.opengl.GL",
        "getFunctionProvider",
        "()Lorg/lwjgl/system/FunctionProvider;",
    );

    if classes.has_static_method(env, &LEGACY_GET_ADDRESS).ok()? {
        return None;
    }

    let provider = classes.call_static_object(env, &GET_PROVIDER, &[]).ok()?;

    (!provider.is_null()).then_some(provider)
}

fn resolve_proc(
    env: &mut Env,
    classes: &GameClasses,
    provider: Option<&JObject>,
    proc_name: &str,
) -> Option<*const c_void> {
    const MODERN_GET_ADDRESS: Member = Member::new(
        "org.lwjgl.system.FunctionProvider",
        "getFunctionAddress",
        "(Ljava/lang/CharSequence;)J",
    );

    env.with_local_frame(4, |env| -> Result<_, neon_jvm::JvmError> {
        let name = env.new_string(proc_name)?;
        let address = match provider {
            Some(provider) => {
                call_method(env, provider, &MODERN_GET_ADDRESS, &[JValue::Object(&name)])?.j()?
            }

            None => classes
                .call_static(env, &LEGACY_GET_ADDRESS, &[JValue::Object(&name)])?
                .j()?,
        };

        Ok((address != 0).then_some(address as usize as *const c_void))
    })
    .ok()
    .flatten()
}
