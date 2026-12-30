use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;

use crate::Rotation;

static HAS_SILENT: AtomicBool = AtomicBool::new(false);
static SILENT: Mutex<Option<SilentRotation>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SilentRotation {
    pub current: Rotation,
    pub previous: Rotation,
    pub raytrace: bool,
    pub correct_movement: bool,
}

pub fn set_silent_rotation(rotation: Option<SilentRotation>) {
    *SILENT.lock() = rotation;
    HAS_SILENT.store(rotation.is_some(), Ordering::Release);
}

pub fn has_silent_rotation() -> bool {
    HAS_SILENT.load(Ordering::Relaxed)
}

pub fn silent_rotation() -> Option<SilentRotation> {
    if !HAS_SILENT.load(Ordering::Relaxed) {
        return None;
    }

    *SILENT.lock()
}

pub fn correct_movement_keys(
    forward: f32,
    strafe: f32,
    camera_yaw: f32,
    silent_yaw: f32,
) -> (i8, i8) {
    const SECTOR_THRESHOLD: f32 = 0.382_683_43;

    let length = forward.hypot(strafe);

    if length <= 1e-6 {
        return (0, 0);
    }

    let unit_forward = forward / length;
    let unit_strafe = strafe / length;

    let (sin, cos) = (camera_yaw - silent_yaw).to_radians().sin_cos();

    let rot_strafe = unit_strafe * cos - unit_forward * sin;
    let rot_forward = unit_strafe * sin + unit_forward * cos;

    let quantize = |value: f32| -> i8 {
        if value >= SECTOR_THRESHOLD {
            1
        } else if value <= -SECTOR_THRESHOLD {
            -1
        } else {
            0
        }
    };

    (quantize(rot_forward), quantize(rot_strafe))
}

pub fn correct_movement_input(
    forward: f32,
    strafe: f32,
    camera_yaw: f32,
    silent_yaw: f32,
) -> (f32, f32) {
    if forward == 0.0 && strafe == 0.0 {
        return (0.0, 0.0);
    }

    let scale = forward.abs().max(strafe.abs());
    let (fixed_forward, fixed_strafe) =
        correct_movement_keys(forward, strafe, camera_yaw, silent_yaw);

    (
        f32::from(fixed_forward) * scale,
        f32::from(fixed_strafe) * scale,
    )
}
