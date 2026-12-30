use super::{Size, Vec3};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HurtTime {
    pub remaining: i32,
    pub duration: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Movement {
    pub position: Vec3,
    pub velocity: Vec3,
    pub size: Size,
    pub eye_height: f32,
    pub yaw: f32,
    pub forward: f32,
    pub strafe: f32,
    pub speed: f32,
    pub jump_power: f32,
    pub step_height: f32,
    pub jump_delay: i32,
    pub on_ground: bool,
    pub sprinting: bool,
    pub sneaking: bool,
    pub jumping: bool,
}

impl Movement {
    pub fn direction(&self, yaw: f32) -> Vec3 {
        let yaw = f64::from(yaw).to_radians();
        let forward = f64::from(self.forward);
        let strafe = f64::from(self.strafe);

        Vec3::new(
            strafe * yaw.cos() - forward * yaw.sin(),
            0.0,
            forward * yaw.cos() + strafe * yaw.sin(),
        )
        .normalized()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabEntry {
    pub name: String,
    pub textured: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Interpolation {
    Idle,
    Linear { target: Vec3, steps: i32 },
    Stepped { target: Vec3, positions: Vec<Vec3> },
    Unsupported,
}
