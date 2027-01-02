use jni::{Env, JValue};
use neon_jvm::{GameClasses, JvmError, Member, Outcome, Value};
use neon_sdk::has_entity_highlights;

use crate::highlight::is_highlighted;

const TRACKER_CLASS: &str = "net.labymod.core.laby3d.opengl.GlStateTracker";

pub(crate) fn tracks_gl_state(env: &mut Env, classes: &GameClasses) -> bool {
    classes.exists(env, TRACKER_CLASS).unwrap_or(false)
}

pub(crate) fn keep_highlighted_entities_visible(
    env: &mut Env,
    classes: &GameClasses,
    get_entity_id: &'static Member,
) -> Result<(), JvmError> {
    const IS_VISIBLE: Member = Member::new(
        "net.labymod.addons.flux.core.world.FluxClientWorld",
        "isVisible",
        "(Lnet/labymod/addons/flux/core/world/CullingTargetAccessor;)Z",
    );

    if !classes.exists(env, IS_VISIBLE.class)? {
        return Ok(());
    }

    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &IS_VISIBLE,
        has_entity_highlights,
        move |env, invocation| {
            let Some(Value::Object(target)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            let is_entity =
                neon_sdk::backend()?
                    .classes()
                    .is_instance(env, target, get_entity_id.class)?;

            Ok(
                if is_entity && is_highlighted(env, invocation, get_entity_id)? {
                    Outcome::Return(Value::Boolean(true))
                } else {
                    Outcome::Proceed
                },
            )
        },
    );

    Ok(())
}

pub(crate) fn gen_framebuffer(env: &mut Env, classes: &GameClasses) -> Result<u32, JvmError> {
    let member = Member::new(TRACKER_CLASS, "glGenFramebuffers", "()I");

    Ok(classes.call_static(env, &member, &[])?.i()?.max(0) as u32)
}

pub(crate) fn gen_texture(env: &mut Env, classes: &GameClasses) -> Result<u32, JvmError> {
    let member = Member::new(TRACKER_CLASS, "glGenTextures", "()I");

    Ok(classes.call_static(env, &member, &[])?.i()?.max(0) as u32)
}

pub(crate) fn bind_framebuffer(
    env: &mut Env,
    classes: &GameClasses,
    target: u32,
    framebuffer: u32,
) -> Result<(), JvmError> {
    call(
        env,
        classes,
        "glBindFramebuffer",
        "(II)V",
        &[target, framebuffer],
    )
}

pub(crate) fn bind_texture(
    env: &mut Env,
    classes: &GameClasses,
    target: u32,
    texture: u32,
) -> Result<(), JvmError> {
    call(env, classes, "glBindTexture", "(II)V", &[target, texture])
}

pub(crate) fn bind_vertex_array(
    env: &mut Env,
    classes: &GameClasses,
    vertex_array: u32,
) -> Result<(), JvmError> {
    call(env, classes, "glBindVertexArray", "(I)V", &[vertex_array])
}

pub(crate) fn use_program(
    env: &mut Env,
    classes: &GameClasses,
    program: u32,
) -> Result<(), JvmError> {
    call(env, classes, "glUseProgram", "(I)V", &[program])
}

pub(crate) fn set_enabled(
    env: &mut Env,
    classes: &GameClasses,
    capability: u32,
    enabled: bool,
) -> Result<(), JvmError> {
    let name = if enabled { "glEnable" } else { "glDisable" };

    call(env, classes, name, "(I)V", &[capability])
}

pub(crate) fn attach_color_texture(
    env: &mut Env,
    classes: &GameClasses,
    target: u32,
    attachment: u32,
    texture_target: u32,
    texture: u32,
) -> Result<(), JvmError> {
    call(
        env,
        classes,
        "glFramebufferTexture2D",
        "(IIIII)V",
        &[target, attachment, texture_target, texture, 0],
    )
}

pub(crate) fn allocate_texture(
    env: &mut Env,
    classes: &GameClasses,
    target: u32,
    internal_format: u32,
    extent: [u32; 2],
    format: u32,
    data_type: u32,
) -> Result<(), JvmError> {
    let member = Member::new(TRACKER_CLASS, "nglTexImage2D", "(IIIIIIIIJ)V");

    classes.call_static(
        env,
        &member,
        &[
            JValue::Int(target as i32),
            JValue::Int(0),
            JValue::Int(internal_format as i32),
            JValue::Int(extent[0] as i32),
            JValue::Int(extent[1] as i32),
            JValue::Int(0),
            JValue::Int(format as i32),
            JValue::Int(data_type as i32),
            JValue::Long(0),
        ],
    )?;

    Ok(())
}

fn call(
    env: &mut Env,
    classes: &GameClasses,
    name: &'static str,
    descriptor: &'static str,
    arguments: &[u32],
) -> Result<(), JvmError> {
    let member = Member::new(TRACKER_CLASS, name, descriptor);
    let arguments: Vec<JValue> = arguments
        .iter()
        .map(|&argument| JValue::Int(argument as i32))
        .collect();

    classes.call_static(env, &member, &arguments)?;

    Ok(())
}
