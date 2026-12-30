use std::sync::atomic::{AtomicBool, Ordering};

use jni::Env;
use parking_lot::Mutex;

use crate::{Rotation, SdkError, backend};

static HIDE_HURT_EFFECT: AtomicBool = AtomicBool::new(false);
static DISABLE_CLIPPING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CameraOverride {
    pub hide_hurt_effect: bool,
    pub disable_clipping: bool,
}

pub fn set_camera_override(camera: CameraOverride) {
    HIDE_HURT_EFFECT.store(camera.hide_hurt_effect, Ordering::Release);
    DISABLE_CLIPPING.store(camera.disable_clipping, Ordering::Release);
}

pub fn hides_hurt_effect() -> bool {
    HIDE_HURT_EFFECT.load(Ordering::Relaxed)
}

pub fn disables_camera_clipping() -> bool {
    DISABLE_CLIPPING.load(Ordering::Relaxed)
}

pub fn install_camera_hooks(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_camera_hooks(env)
}

static FREECAM: AtomicBool = AtomicBool::new(false);
static FREECAM_ROTATION: Mutex<Rotation> = Mutex::new(Rotation {
    yaw: 0.0,
    pitch: 0.0,
});
static FREECAM_INPUT: Mutex<FreecamInput> = Mutex::new(FreecamInput {
    forward: 0.0,
    strafe: 0.0,
    up: false,
    down: false,
});

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FreecamInput {
    pub forward: f32,
    pub strafe: f32,
    pub up: bool,
    pub down: bool,
}

pub fn set_freecam_active(active: bool) {
    FREECAM.store(active, Ordering::Release);

    if !active {
        *FREECAM_INPUT.lock() = FreecamInput::default();
    }
}

pub fn freecam_active() -> bool {
    FREECAM.load(Ordering::Relaxed)
}

pub fn freecam_rotation() -> Rotation {
    *FREECAM_ROTATION.lock()
}

pub fn set_freecam_rotation(rotation: Rotation) {
    *FREECAM_ROTATION.lock() = rotation;
}

pub fn freecam_turn(delta_yaw: f32, delta_pitch: f32) {
    let mut rotation = FREECAM_ROTATION.lock();

    rotation.yaw += delta_yaw * 0.15;
    rotation.pitch = (rotation.pitch + delta_pitch * 0.15).clamp(-90.0, 90.0);
}

pub fn freecam_input() -> FreecamInput {
    *FREECAM_INPUT.lock()
}

pub fn set_freecam_input(input: FreecamInput) {
    *FREECAM_INPUT.lock() = input;
}

pub fn install_freecam_hooks(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_freecam_hooks(env)
}
