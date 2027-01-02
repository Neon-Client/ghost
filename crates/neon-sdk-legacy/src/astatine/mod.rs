use std::{ffi::c_void, sync::OnceLock};

use jni::Env;
use neon_jvm::{GameClasses, JvmError, Member};
use neon_sdk::GameInfo;

use crate::mappings;

mod direct;
mod gl;

#[derive(Clone, Copy)]
pub struct AstatinePresentation {
    pub get_minecraft: Member,
    pub get_framebuffer: Member,
    pub framebuffer_object: Member,
    pub framebuffer_render: Member,
}

pub fn uses_astatine(env: &mut Env, classes: &GameClasses) -> Result<bool, JvmError> {
    static USES_ASTATINE: OnceLock<bool> = OnceLock::new();

    if let Some(&active) = USES_ASTATINE.get() {
        return Ok(active);
    }

    let active = classes.exists(env, "yt.ren.astatine.Native")?;

    Ok(*USES_ASTATINE.get_or_init(|| active))
}

pub(crate) fn lacks_gl(env: &mut Env, classes: &GameClasses) -> Result<bool, JvmError> {
    static LACKS_GL: OnceLock<bool> = OnceLock::new();

    if let Some(&missing) = LACKS_GL.get() {
        return Ok(missing);
    }

    let missing = uses_astatine(env, classes)?
        && !(classes.exists(env, "yt.ren.astatine.compat.GLCompat")?
            && classes.exists(env, "yt.ren.astatine.compat.TextureNames")?);

    Ok(*LACKS_GL.get_or_init(|| missing))
}

pub fn astatine_presentation(info: GameInfo) -> Option<AstatinePresentation> {
    let mappings = mappings::select(info.version, info.mappings)?;

    Some(AstatinePresentation {
        get_minecraft: mappings.get_minecraft,
        get_framebuffer: mappings.get_framebuffer,
        framebuffer_object: mappings.framebuffer_object,
        framebuffer_render: mappings.framebuffer_render,
    })
}

pub(crate) fn proc_address(name: &str) -> Option<*const c_void> {
    gl::proc_address(name).or_else(|| direct::proc_address(name))
}
