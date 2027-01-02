use std::ffi::{CStr, c_void};

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{Outcome, call_method, get_running_vm};
use neon_render::{
    Device, DeviceDescriptor, Orientation,
    external::{ExternalContext, ExternalLayout, ExternalRenderTarget, GlLoader, OpenGlContext},
};
use neon_render_opengl::OpenGlBackend;
use neon_sdk::hook_member;

use crate::render::{
    self, RenderError,
    gpu::Surface,
    platform::modern::{classes, extent, mappings, view_extent},
};

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    hook_member(env, &mappings()?.gl_present, |env, invocation| {
        if let Some(surface) = invocation.receiver() {
            let _ = render::draw_overlay(env, |env| screen(env, surface));
        }

        Ok(Outcome::Proceed)
    })?;

    Ok(())
}

fn screen(env: &mut Env, surface: &JObject) -> Result<Surface, RenderError> {
    Ok(Surface {
        format: crate::render::gpu::FORMAT,
        target: ExternalRenderTarget::OpenGl { framebuffer: 0 },
        extent: extent(env, surface)?,
        layout: ExternalLayout::General,
        orientation: Orientation::Upright,
    })
}

pub(super) fn texture(env: &mut Env, view: &JObject) -> Result<Surface, RenderError> {
    env.with_local_frame(4, |env| {
        let mappings = mappings()?;
        let extent = view_extent(env, view)?;
        let texture = call_method(env, view, &mappings.gl_view_texture, &[])?.l()?;

        let id = call_method(env, &texture, &mappings.gl_texture_id, &[])?.i()?;

        Ok(Surface {
            format: crate::render::gpu::FORMAT,
            target: ExternalRenderTarget::OpenGlTexture {
                texture: id.max(0) as u32,
            },
            extent,
            layout: ExternalLayout::General,
            orientation: Orientation::Upright,
        })
    })
}

pub(in crate::render::platform) fn create_device() -> Result<Device, RenderError> {
    let loader: GlLoader = Box::new(|name| gl_proc_address(name).unwrap_or(std::ptr::null()));

    Ok(Device::new::<OpenGlBackend>(
        ExternalContext::OpenGl(OpenGlContext { loader }),
        &DeviceDescriptor::default(),
    )?)
}

fn gl_proc_address(name: &CStr) -> Result<*const c_void, RenderError> {
    get_running_vm()?.attach_current_thread_for_scope(|env| {
        env.with_local_frame(4, |env| {
            let name = env.new_string(name.to_string_lossy())?;
            let address = classes()?
                .call_static(env, &mappings()?.gl_proc_address, &[JValue::Object(&name)])?
                .j()?;

            Ok(address as usize as *const c_void)
        })
    })
}
