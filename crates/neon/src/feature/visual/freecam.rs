use jni::Env;
use neon_sdk::{
    Entity, Minecraft, Perspective, Rotation, SdkError, Vec3, freecam_input, freecam_rotation,
    set_freecam_active, set_freecam_rotation,
};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Number},
    settings,
};

struct Camera {
    entity: Entity,
    previous: Vec3,
    position: Vec3,
    perspective: Perspective,
}

pub struct FreecamFeature {
    speed: Number<f64>,
    camera: Option<Camera>,
}

impl Camera {
    fn apply(&self, env: &mut Env) -> Result<(), SdkError> {
        let rotation: Rotation = freecam_rotation();

        self.entity
            .set_view_state(env, self.previous, self.position, rotation, rotation)
    }
}

impl FreecamFeature {
    pub fn new() -> Self {
        Self {
            speed: Number::new("speed", "Speed", 0.1..=5.0, 1.0)
                .step(0.1)
                .description("Blocks per tick"),
            camera: None,
        }
    }

    fn start(&mut self, env: &mut Env, minecraft: &Minecraft) -> Result<(), SdkError> {
        let Some(player) = minecraft.player(env)? else {
            return Ok(());
        };

        let position = player.position(env)?;
        let rotation = player.rotation(env)?;
        let entity = minecraft.create_camera_entity(env, &player)?;
        let perspective = minecraft.perspective(env)?;

        entity.set_view_state(env, position, position, rotation, rotation)?;
        set_freecam_rotation(rotation);
        set_freecam_active(true);
        minecraft.set_view_entity(env, &entity)?;

        if perspective != Perspective::FirstPerson {
            minecraft.set_perspective(env, Perspective::FirstPerson)?;
        }

        self.camera = Some(Camera {
            entity,
            previous: position,
            position,
            perspective,
        });

        Ok(())
    }

    fn stop(&mut self, env: &mut Env) -> Result<(), SdkError> {
        set_freecam_active(false);

        let Some(camera) = self.camera.take() else {
            return Ok(());
        };

        let minecraft = Minecraft::get(env)?;

        if let Some(player) = minecraft.player(env)? {
            minecraft.set_view_entity(env, &player)?;
        }

        if camera.perspective != Perspective::FirstPerson {
            minecraft.set_perspective(env, camera.perspective)?;
        }

        Ok(())
    }
}

impl Feature for FreecamFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "freecam",
            name: "Freecam",
            category: Category::Visual,
            description: "Fly the camera around while your player stays exactly where it is",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.speed]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        if minecraft.player(env)?.is_none() {
            set_freecam_active(false);
            self.camera = None;

            return Ok(());
        }

        let Some(camera) = self.camera.as_mut() else {
            return self.start(env, &minecraft);
        };

        let input = freecam_input();
        let yaw = freecam_rotation().yaw.to_radians();
        let speed = self.speed.get();

        let (mut forward, mut strafe) = (f64::from(input.forward), f64::from(input.strafe));

        let length = forward.hypot(strafe);

        if length > 1.0 {
            forward /= length;
            strafe /= length;
        }

        let (sin, cos) = (f64::from(yaw.sin()), f64::from(yaw.cos()));
        let vertical = match (input.up, input.down) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => 0.0,
        };

        camera.previous = camera.position;
        camera.position = Vec3 {
            x: camera.position.x + (strafe * cos - forward * sin) * speed,
            y: camera.position.y + vertical * speed,
            z: camera.position.z + (forward * cos + strafe * sin) * speed,
        };

        camera.apply(env)
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        match &self.camera {
            Some(camera) => camera.apply(env),
            None => Ok(()),
        }
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.stop(env)
    }
}
