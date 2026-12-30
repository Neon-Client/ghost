use jni::{Env, objects::JObject};
use neon_jvm::{Member, Outcome, call_method, field_bool, field_object};
use neon_sdk::{GameMethod, GameVersion, backend, hook};

use crate::render::{
    self, RenderError,
    gpu::Surface,
    platform::modern::{classes, device_backend, mappings, opengl, vulkan},
};

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    if backend()?.info().version == GameVersion::V26_2 {
        return install_26_2(env);
    }

    hook(env, GameMethod::BeforeHand, |env, invocation| {
        if let Some(renderer) = invocation.receiver() {
            env.with_local_frame(16, |env| draw(env, renderer))?;
        }

        invocation.call_original(env)?;

        if let Some(renderer) = invocation.receiver() {
            env.with_local_frame(16, |env| draw_hud(env, renderer))?;
        }

        Ok(Outcome::Cancel)
    })?;

    Ok(())
}

fn install_26_2(env: &mut Env) -> Result<(), RenderError> {
    hook(env, GameMethod::BeforeHand, |env, invocation| {
        if let Some(renderer) = invocation.receiver() {
            env.with_local_frame(16, |env| draw(env, renderer))?;
        }

        Ok(Outcome::Proceed)
    })?;

    hook(env, GameMethod::AfterHand, |env, invocation| {
        invocation.call_original(env)?;

        if let Some(renderer) = invocation.receiver() {
            env.with_local_frame(16, |env| draw_hud(env, renderer))?;
        }

        Ok(Outcome::Cancel)
    })?;

    Ok(())
}

fn draw_hud(env: &mut Env, renderer: &JObject) -> Result<(), RenderError> {
    render::draw_hud(env, |env| {
        let color = main_color_view(env, renderer)?;

        wrap_color_view(env, &color)
    });

    Ok(())
}

fn draw(env: &mut Env, renderer: &JObject) -> Result<(), RenderError> {
    if !crate::feature::any_enabled() {
        return Ok(());
    }

    let color = main_color_view(env, renderer)?;

    render::draw_world(env, |env| wrap_color_view(env, &color), outline_surface);

    Ok(())
}

fn main_color_view<'local>(
    env: &mut Env<'local>,
    renderer: &JObject,
) -> Result<JObject<'local>, RenderError> {
    let target = call_method(
        env,
        renderer,
        &Member::new(
            "net.minecraft.client.renderer.GameRenderer",
            "mainRenderTarget",
            "()Lcom/mojang/blaze3d/pipeline/RenderTarget;",
        ),
        &[],
    )?
    .l()?;

    color_view(env, &target)
}

fn wrap_color_view(env: &mut Env, color: &JObject) -> Result<Surface, RenderError> {
    if classes()?.is_instance(env, color, mappings()?.gl_view_texture.class)? {
        return opengl::texture(env, color);
    }

    let encoder = command_encoder(env)?;
    vulkan::surface(env, &encoder, color)
}

fn outline_surface(env: &mut Env) -> Result<Option<Surface>, RenderError> {
    env.with_local_frame(8, |env| {
        let minecraft = classes()?.call_static_object(
            env,
            &Member::new(
                "net.minecraft.client.Minecraft",
                "getInstance",
                "()Lnet/minecraft/client/Minecraft;",
            ),
            &[],
        )?;

        if minecraft.is_null() {
            return Ok(None);
        }

        let level_renderer = field_object(
            env,
            &minecraft,
            &Member::new(
                "net.minecraft.client.Minecraft",
                "levelRenderer",
                "Lnet/minecraft/client/renderer/LevelRenderer;",
            ),
        )?;

        if level_renderer.is_null() {
            return Ok(None);
        }

        if !renders_outline(env, &level_renderer)? {
            return Ok(None);
        }

        let outline_target = field_object(
            env,
            &level_renderer,
            &Member::new(
                "net.minecraft.client.renderer.LevelRenderer",
                "entityOutlineTarget",
                "Lcom/mojang/blaze3d/pipeline/RenderTarget;",
            ),
        )?;

        if outline_target.is_null() {
            return Ok(None);
        }

        let color = color_view(env, &outline_target)?;

        if color.is_null() {
            return Ok(None);
        }

        Ok(Some(wrap_color_view(env, &color)?))
    })
}

fn renders_outline(env: &mut Env, level_renderer: &JObject) -> Result<bool, RenderError> {
    if backend()?.info().version != GameVersion::V26_2 {
        return Ok(field_bool(
            env,
            level_renderer,
            &Member::new(
                "net.minecraft.client.renderer.LevelRenderer",
                "currentFrameRendersEntityOutline",
                "Z",
            ),
        )?);
    }

    let state = field_object(
        env,
        level_renderer,
        &Member::new(
            "net.minecraft.client.renderer.LevelRenderer",
            "levelRenderState",
            "Lnet/minecraft/client/renderer/state/level/LevelRenderState;",
        ),
    )?;

    Ok(field_bool(
        env,
        &state,
        &Member::new(
            "net.minecraft.client.renderer.state.level.LevelRenderState",
            "shouldShowEntityOutlines",
            "Z",
        ),
    )?)
}

fn color_view<'local>(
    env: &mut Env<'local>,
    target: &JObject,
) -> Result<JObject<'local>, RenderError> {
    Ok(call_method(env, target, &mappings()?.color_texture_view, &[])?.l()?)
}

fn command_encoder<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, RenderError> {
    if backend()?.info().version == GameVersion::V26_2 {
        let device = device_backend(env)?;

        return Ok(call_method(
            env,
            &device,
            &Member::new(
                "com.mojang.blaze3d.systems.GpuDeviceBackend",
                "createCommandEncoder",
                "()Lcom/mojang/blaze3d/systems/CommandEncoderBackend;",
            ),
            &[],
        )?
        .l()?);
    }

    let device = classes()?.call_static_object(env, &mappings()?.get_device, &[])?;
    let frontend = field_object(
        env,
        &device,
        &Member::new(
            "com.mojang.renderpearl.frontend.FrontendGpuDevice",
            "encoder",
            "Lcom/mojang/renderpearl/api/commands/CommandEncoder;",
        ),
    )?;

    Ok(call_method(
        env,
        &frontend,
        &Member::new(
            "com.mojang.renderpearl.frontend.FrontendCommandEncoder",
            "backend",
            "()Lcom/mojang/renderpearl/backend/api/CommandEncoderBackend;",
        ),
        &[],
    )?
    .l()?)
}
