use std::sync::atomic::{AtomicBool, Ordering};

use jni::Env;

use crate::{SdkError, backend};

static IGNORE_HORIZONTAL_VELOCITY: AtomicBool = AtomicBool::new(false);

pub fn set_ignore_horizontal_velocity(ignore: bool) {
    IGNORE_HORIZONTAL_VELOCITY.store(ignore, Ordering::SeqCst);
}

pub fn has_ignore_horizontal_velocity() -> bool {
    IGNORE_HORIZONTAL_VELOCITY.load(Ordering::Acquire)
}

pub fn take_ignore_horizontal_velocity() -> bool {
    IGNORE_HORIZONTAL_VELOCITY.swap(false, Ordering::SeqCst)
}

pub fn install_velocity_hook(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_velocity_hook(env)
}
