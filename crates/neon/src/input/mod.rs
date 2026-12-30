mod drop;
mod error;
mod glfw;
mod key;
mod legacy;
mod modern;
mod pylon;
mod text_input;

pub use error::InputError;
use jni::Env;
pub use key::Key;
pub use legacy::poll;
use neon_sdk::{GameVersion, Minecraft, backend};

use crate::{feature, menu};

pub fn install(env: &mut Env) -> Result<(), InputError> {
    match backend()?.info().version {
        GameVersion::V1_7_10 | GameVersion::V1_8_9 => legacy::install(env),
        GameVersion::V26_2 | GameVersion::V26_3 | GameVersion::V26_4 => modern::install(env),
    }
}

pub fn uninstall() {
    drop::uninstall();
}

pub fn press_bound(env: &mut Env, key: Key) -> Result<(), InputError> {
    if menu::is_open() || menu::is_capturing() || key == menu::key() {
        return Ok(());
    }

    let minecraft = Minecraft::get(env)?;

    if minecraft.player(env)?.is_none() || minecraft.has_screen(env)? {
        return Ok(());
    }

    feature::press(key);

    Ok(())
}

pub fn release_bound(key: Key) {
    feature::release_key(key);
}

pub fn start_text_input(env: &mut Env) -> Result<(), InputError> {
    match backend()?.info().version {
        GameVersion::V1_7_10 | GameVersion::V1_8_9 | GameVersion::V26_2 => Ok(()),
        GameVersion::V26_3 | GameVersion::V26_4 => text_input::start(env),
    }
}

pub fn stop_text_input(env: &mut Env) -> Result<(), InputError> {
    match backend()?.info().version {
        GameVersion::V1_7_10 | GameVersion::V1_8_9 => pylon::restore_text_input(env),
        GameVersion::V26_2 => Ok(()),
        GameVersion::V26_3 | GameVersion::V26_4 => text_input::stop(env),
    }
}
