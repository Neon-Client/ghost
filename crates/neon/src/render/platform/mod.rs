mod legacy;
mod modern;
mod vulkan;

use jni::Env;
use neon_render::{Device, GraphicsApi};
use neon_sdk::{GameVersion, backend};

use crate::render::RenderError;

pub(crate) fn release_libraries() -> Result<(), RenderError> {
    legacy::release_libraries()
}

pub fn install(env: &mut Env) -> Result<(), RenderError> {
    match backend()?.info().version {
        GameVersion::V1_7_10 | GameVersion::V1_8_9 => legacy::install(env),
        GameVersion::V26_2 | GameVersion::V26_3 | GameVersion::V26_4 => modern::install(env),
    }
}

pub(super) fn create_device(env: &mut Env, api: GraphicsApi) -> Result<Device, RenderError> {
    match (backend()?.info().version, api) {
        (GameVersion::V1_7_10 | GameVersion::V1_8_9, GraphicsApi::OpenGl) => {
            legacy::create_opengl_device()
        }

        (GameVersion::V1_7_10 | GameVersion::V1_8_9, GraphicsApi::Vulkan) => {
            legacy::create_vulkan_device(env)
        }

        (GameVersion::V26_2 | GameVersion::V26_3 | GameVersion::V26_4, GraphicsApi::OpenGl) => {
            modern::create_opengl_device()
        }

        (GameVersion::V26_2 | GameVersion::V26_3 | GameVersion::V26_4, GraphicsApi::Vulkan) => {
            modern::create_vulkan_device(env)
        }
    }
}

pub(super) fn wait_idle(env: &mut Env) -> Result<(), RenderError> {
    match backend()?.info().version {
        GameVersion::V1_7_10 | GameVersion::V1_8_9 => legacy::wait_idle(env),
        GameVersion::V26_2 | GameVersion::V26_3 | GameVersion::V26_4 => Ok(()),
    }
}
