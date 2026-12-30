use std::sync::atomic::{AtomicBool, Ordering};

use jni::{Env, JValue};
use neon_jvm::Member;

use crate::input::{
    InputError,
    modern::{classes, window_handle},
};

static STARTED: AtomicBool = AtomicBool::new(false);

pub fn start(env: &mut Env) -> Result<(), InputError> {
    env.with_local_frame(4, |env| {
        let window = window_handle(env)?;

        if !call(env, "SDL_TextInputActive", window)? {
            STARTED.store(call(env, "SDL_StartTextInput", window)?, Ordering::SeqCst);
        }

        Ok(())
    })
}

pub fn stop(env: &mut Env) -> Result<(), InputError> {
    if !STARTED.swap(false, Ordering::SeqCst) {
        return Ok(());
    }

    env.with_local_frame(4, |env| {
        let window = window_handle(env)?;

        call(env, "SDL_StopTextInput", window)?;
        Ok(())
    })
}

fn call(env: &mut Env, name: &'static str, window: i64) -> Result<bool, InputError> {
    let member = Member::new("org.lwjgl.sdl.SDLKeyboard", name, "(J)Z");

    Ok(classes()?
        .call_static(env, &member, &[JValue::Long(window)])?
        .z()?)
}
