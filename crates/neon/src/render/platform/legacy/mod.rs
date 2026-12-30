mod gl;
mod vulkan;

use std::cell::Cell;

pub(super) use gl::{create_device as create_opengl_device, release_libraries};
use jni::{Env, objects::JString};
use neon_jvm::{GameClasses, Member, Outcome, Value};
use neon_sdk::{GameMethod, backend};
pub(super) use vulkan::create_device as create_vulkan_device;

use crate::render::{self, RenderError, gpu::Surface};

neon_tls::local! {
    static HAND_STARTED: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    neon_sdk::hook(env, GameMethod::Frame, |env, invocation| {
        if render::draw_overlay(env, screen).is_break() {
            return Ok(Outcome::Proceed);
        }

        invocation.call_original(env)?;
        crate::input::poll(env)?;

        Ok(Outcome::Cancel)
    })?;

    neon_sdk::hook(env, GameMethod::BeforeHand, |env, invocation| {
        if crate::feature::any_enabled()
            && let [Value::Object(section)] = invocation.arguments()
            && env.as_cast::<JString>(section)?.try_to_string(env)? == "hand"
        {
            render::draw_world(env, bound_framebuffer, mask_surface);
            invocation.call_original(env)?;
            HAND_STARTED.set(true);

            return Ok(Outcome::Cancel);
        }

        Ok(Outcome::Proceed)
    })?;

    neon_sdk::hook_guarded(
        env,
        GameMethod::AfterHand,
        || HAND_STARTED.get(),
        |env, _| {
            if HAND_STARTED.replace(false) {
                render::draw_hud(env, bound_framebuffer);
            }

            Ok(Outcome::Proceed)
        },
    )?;

    Ok(())
}

pub(super) fn wait_idle(env: &mut Env) -> Result<(), RenderError> {
    if uses_vulkan(env)? {
        vulkan::wait_idle(env)?;
    }

    Ok(())
}

fn screen(env: &mut Env) -> Result<Surface, RenderError> {
    if uses_vulkan(env)? {
        vulkan::screen(env)
    } else {
        gl::screen(env)
    }
}

fn bound_framebuffer(env: &mut Env) -> Result<Surface, RenderError> {
    if uses_vulkan(env)? {
        vulkan::bound_framebuffer(env)
    } else {
        gl::bound_framebuffer(env)
    }
}

fn mask_surface(env: &mut Env) -> Result<Option<Surface>, RenderError> {
    if uses_vulkan(env)? {
        vulkan::mask_surface(env)
    } else {
        gl::mask_surface(env)
    }
}

fn uses_vulkan(env: &mut Env) -> Result<bool, RenderError> {
    let classes = classes()?;

    Ok(neon_sdk_legacy::uses_vulkan(env, &classes)?)
}

fn display(env: &mut Env, name: &'static str) -> Result<u32, RenderError> {
    let member = Member::new("org.lwjgl.opengl.Display", name, "()I");

    Ok(classes()?.call_static(env, &member, &[])?.i()?.max(0) as u32)
}

fn classes() -> Result<parking_lot::MappedRwLockReadGuard<'static, GameClasses>, RenderError> {
    Ok(parking_lot::MappedRwLockReadGuard::map(
        backend()?,
        |backend| backend.classes(),
    ))
}
