mod mappings;
mod opengl;
mod vulkan;
mod world;

use jni::{Env, JValue, objects::JObject};
use mappings::mappings;
use neon_jvm::{GameClasses, Member, call_method, field_int, field_object};
use neon_sdk::backend;
pub(super) use opengl::create_device as create_opengl_device;
pub(super) use vulkan::create_device as create_vulkan_device;

use crate::render::RenderError;

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    opengl::install(env)?;
    vulkan::install(env)?;
    world::install(env)
}

fn extent(env: &mut Env, surface: &JObject) -> Result<[u32; 2], RenderError> {
    let mappings = mappings()?;
    let width = field_int(env, surface, &mappings.gl_surface_width)?;
    let height = field_int(env, surface, &mappings.gl_surface_height)?;

    Ok([width.max(0) as u32, height.max(0) as u32])
}

fn view_extent(env: &mut Env, view: &JObject) -> Result<[u32; 2], RenderError> {
    let mappings = mappings()?;
    let mut extent = [0; 2];

    for (side, member) in extent
        .iter_mut()
        .zip([&mappings.view_width, &mappings.view_height])
    {
        *side = call_method(env, view, member, &[JValue::Int(0)])?
            .i()?
            .max(0) as u32;
    }

    Ok(extent)
}

fn device_backend<'local>(env: &mut Env<'local>) -> Result<JObject<'local>, RenderError> {
    let mappings = mappings()?;
    let device = classes()?.call_static_object(env, &mappings.get_device, &[])?;

    Ok(field_object(env, &device, &mappings.device_backend)?)
}

fn long(env: &mut Env, receiver: &JObject, member: &Member) -> Result<i64, RenderError> {
    Ok(call_method(env, receiver, member, &[])?.j()?)
}

fn classes() -> Result<parking_lot::MappedRwLockReadGuard<'static, GameClasses>, RenderError> {
    Ok(parking_lot::MappedRwLockReadGuard::map(
        backend()?,
        |backend| backend.classes(),
    ))
}
