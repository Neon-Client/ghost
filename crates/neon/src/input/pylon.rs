use std::sync::OnceLock;

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{Member, Outcome, call_method, field_bool};
use neon_sdk::{Minecraft, hook_member};

use crate::{
    input::{
        InputError,
        legacy::{classes, poll},
    },
    menu,
};

const DISPLAY: &str = "pl.tomgirl.pylon.window.DisplaySdl";

pub fn install(env: &mut Env) -> Result<(), InputError> {
    if !is_active(env)? {
        return Ok(());
    }

    hook_member(
        env,
        &Member::new("org.lwjgl.opengl.Display", "processMessages", "()V"),
        |env, invocation| {
            if !menu::is_open() {
                return Ok(Outcome::Proceed);
            }

            invocation.call_original(env)?;
            poll(env)?;

            Ok(Outcome::Cancel)
        },
    )?;

    Ok(())
}

pub fn keep_text_input(env: &mut Env) -> Result<(), InputError> {
    if !is_active(env)? {
        return Ok(());
    }

    env.with_local_frame(4, |env| {
        let display = display(env)?;

        if !field_bool(
            env,
            &display,
            &Member::new(DISPLAY, "textInputRequested", "Z"),
        )? {
            set_text_input(env, &display, true)?;
        }

        Ok(())
    })
}

pub fn restore_text_input(env: &mut Env) -> Result<(), InputError> {
    if !is_active(env)? {
        return Ok(());
    }

    let has_screen = Minecraft::get(env)?.has_screen(env)?;

    env.with_local_frame(4, |env| {
        let display = display(env)?;

        set_text_input(env, &display, has_screen)
    })
}

fn is_active(env: &mut Env) -> Result<bool, InputError> {
    static ACTIVE: OnceLock<bool> = OnceLock::new();

    if let Some(&active) = ACTIVE.get() {
        return Ok(active);
    }

    let active = classes()?.exists(env, DISPLAY)?;

    Ok(*ACTIVE.get_or_init(|| active))
}

fn display<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, InputError> {
    Ok(classes()?.call_static_object(
        env,
        &Member::new(
            DISPLAY,
            "instance",
            "()Lpl/tomgirl/pylon/window/DisplaySdl;",
        ),
        &[],
    )?)
}

fn set_text_input(env: &mut Env, display: &JObject, active: bool) -> Result<(), InputError> {
    call_method(
        env,
        display,
        &Member::new(DISPLAY, "setTextInputActive", "(Z)V"),
        &[JValue::Bool(active)],
    )?;

    Ok(())
}
