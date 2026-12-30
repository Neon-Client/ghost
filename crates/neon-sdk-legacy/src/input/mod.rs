use jni::Env;
use neon_jvm::GameClasses;
use neon_sdk::{MouseButton, SdkError};

mod pylon;

#[cfg(target_os = "linux")]
mod queue;

#[cfg(target_os = "windows")]
mod win32;

#[cfg(target_os = "linux")]
mod x11;

pub(crate) fn release_libraries() {
    #[cfg(target_os = "linux")]
    x11::release();
    #[cfg(target_os = "windows")]
    win32::release();
}

#[cfg(target_os = "linux")]
use linux as platform;
pub(crate) use platform::is_key_held;
#[cfg(target_os = "windows")]
use win32 as platform;

pub(crate) fn install(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    pylon::install(env, classes)
}

pub(crate) fn is_held(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
) -> Result<bool, SdkError> {
    if pylon::is_active(env, classes)? {
        return pylon::is_held(env, classes, button);
    }

    platform::is_held(env, classes, button)
}

pub(crate) fn press(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
    down: bool,
) -> Result<(), SdkError> {
    if pylon::is_active(env, classes)? {
        return pylon::press(env, classes, button, down);
    }

    platform::press(env, classes, button, down)
}

pub(crate) fn press_key(
    env: &mut Env,
    classes: &GameClasses,
    key: i32,
    down: bool,
) -> Result<(), SdkError> {
    if pylon::is_active(env, classes)? {
        return pylon::press_key(env, classes, key, down);
    }

    platform::press_key(env, classes, key, down)
}

fn button_index(button: MouseButton) -> i32 {
    match button {
        MouseButton::Left => 0,
        MouseButton::Right => 1,
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use std::sync::atomic::{AtomicBool, Ordering};

    use jni::Env;
    use neon_jvm::GameClasses;
    use neon_sdk::{MouseButton, SdkError};

    use super::{queue, x11};

    static USE_QUEUE: AtomicBool = AtomicBool::new(false);

    pub(crate) fn is_held(
        env: &mut Env,
        classes: &GameClasses,
        button: MouseButton,
    ) -> Result<bool, SdkError> {
        if !USE_QUEUE.load(Ordering::Relaxed) {
            match x11::is_held(env, classes, button) {
                Ok(held) => return Ok(held),
                Err(_) => USE_QUEUE.store(true, Ordering::Relaxed),
            }
        }

        queue::is_held(env, classes, button)
    }

    pub(crate) fn press(
        env: &mut Env,
        classes: &GameClasses,
        button: MouseButton,
        down: bool,
    ) -> Result<(), SdkError> {
        if !USE_QUEUE.load(Ordering::Relaxed) {
            match x11::press(env, classes, button, down) {
                Ok(()) => return Ok(()),
                Err(_) => USE_QUEUE.store(true, Ordering::Relaxed),
            }
        }

        queue::press(env, classes, button, down)
    }

    pub(crate) fn is_key_held(
        env: &mut Env,
        classes: &GameClasses,
        key: i32,
    ) -> Result<bool, SdkError> {
        if !USE_QUEUE.load(Ordering::Relaxed) {
            match x11::is_key_held(env, classes, key) {
                Ok(held) => return Ok(held),
                Err(_) => USE_QUEUE.store(true, Ordering::Relaxed),
            }
        }

        queue::is_key_held(env, classes, key)
    }

    pub(crate) fn press_key(
        env: &mut Env,
        classes: &GameClasses,
        key: i32,
        down: bool,
    ) -> Result<(), SdkError> {
        if !USE_QUEUE.load(Ordering::Relaxed) {
            match x11::press_key(env, classes, key, down) {
                Ok(()) => return Ok(()),
                Err(_) => USE_QUEUE.store(true, Ordering::Relaxed),
            }
        }

        queue::press_key(env, classes, key, down)
    }
}
