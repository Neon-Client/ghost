mod astatine;
mod gl;
mod vulkan;

use std::cell::Cell;

pub(super) use gl::{create_device as create_opengl_device, release_libraries};
use jni::{Env, objects::JString};
use neon_jvm::{GameClasses, Member, Outcome, Value};
use neon_sdk::{GameMethod, backend};

use crate::render::{self, RenderError, gpu::Surface};

neon_tls::local! {
    static HAND_STARTED: Cell<bool> = const { Cell::new(false) };
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Renderer {
    OpenGl,
    Polydium,
    Astatine,
}

pub(super) fn create_vulkan_device(env: &mut Env) -> Result<neon_render::Device, RenderError> {
    match renderer(env)? {
        Renderer::Astatine => astatine::create_device(env),
        Renderer::OpenGl | Renderer::Polydium => vulkan::create_device(env),
    }
}

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    let drawn_before_present = renderer(env)? == Renderer::Astatine;

    if drawn_before_present {
        astatine::install(env)?;
    }

    neon_sdk::hook(env, GameMethod::Frame, move |env, invocation| {
        let skip = if drawn_before_present {
            !render::is_active()
        } else {
            render::draw_overlay(env, screen).is_break()
        };

        if skip {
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
    match renderer(env)? {
        Renderer::OpenGl => Ok(()),
        Renderer::Polydium => vulkan::wait_idle(env),
        Renderer::Astatine => astatine::wait_idle(env),
    }
}

fn screen(env: &mut Env) -> Result<Surface, RenderError> {
    match renderer(env)? {
        Renderer::OpenGl => gl::screen(env),
        Renderer::Polydium => vulkan::screen(env),
        Renderer::Astatine => astatine::screen(env),
    }
}

fn bound_framebuffer(env: &mut Env) -> Result<Surface, RenderError> {
    match renderer(env)? {
        Renderer::OpenGl => gl::bound_framebuffer(env),
        Renderer::Polydium => vulkan::bound_framebuffer(env),
        Renderer::Astatine => astatine::screen(env),
    }
}

fn mask_surface(env: &mut Env) -> Result<Option<Surface>, RenderError> {
    match renderer(env)? {
        Renderer::OpenGl => gl::mask_surface(env),
        Renderer::Polydium => vulkan::mask_surface(env),
        Renderer::Astatine => astatine::mask_surface(env),
    }
}

fn renderer(env: &mut Env) -> Result<Renderer, RenderError> {
    let classes = classes()?;

    Ok(if neon_sdk_legacy::uses_astatine(env, &classes)? {
        Renderer::Astatine
    } else if neon_sdk_legacy::uses_vulkan(env, &classes)? {
        Renderer::Polydium
    } else {
        Renderer::OpenGl
    })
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
