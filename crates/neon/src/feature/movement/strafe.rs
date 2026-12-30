use jni::Env;
use neon_sdk::{Minecraft, Movement, Rotation, SdkError};

use crate::{
    feature::{
        Category, Feature, Listed, Metadata, Number, Toggle, Unit, combat::AimAssistFeature,
        with_enabled,
    },
    game::rotation,
    settings,
};

pub struct StrafeFeature {
    ground_speed: Number<i32>,
    air_speed: Number<i32>,
    only_when_hurt: Toggle,
    hurt_time: Number<i32>,
    follow_aim_assist: Toggle,
}

impl StrafeFeature {
    pub fn new() -> Self {
        Self {
            ground_speed: Number::new("ground_speed", "Ground speed", 0..=100, 100)
                .unit(Unit::Percentage),
            air_speed: Number::new("air_speed", "Air speed", 0..=100, 100).unit(Unit::Percentage),
            only_when_hurt: Toggle::new("only_when_hurt", "Only when hurt", false),
            hurt_time: Number::new("hurt_time", "Hurt time", 0..=10, 0).unit(Unit::Ticks),
            follow_aim_assist: Toggle::new("follow_aim_assist", "Follow aim assist", false),
        }
    }

    fn movement_yaw(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        movement: &Movement,
    ) -> Result<f32, SdkError> {
        let fallback = rotation::current().map_or(movement.yaw, |silent| silent.yaw);

        if !self.follow_aim_assist.get() {
            return Ok(fallback);
        }

        let Some(target_id) =
            with_enabled::<AimAssistFeature, _>(AimAssistFeature::target_id).flatten()
        else {
            return Ok(fallback);
        };

        let Some(level) = minecraft.level(env)? else {
            return Ok(fallback);
        };

        let Some(target) = level.entity(env, target_id)? else {
            return Ok(fallback);
        };

        Ok(Rotation::to(movement.position, target.position(env)?).yaw)
    }
}

impl Feature for StrafeFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "strafe",
            name: "Strafe",
            category: Category::Movement,
            description: "Allows you to strafe",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.ground_speed,
            self.air_speed,
            self.only_when_hurt,
            self.hurt_time => self.only_when_hurt.get(),
            self.follow_aim_assist,
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            return Ok(());
        };

        let Some(movement) = player.movement(env)? else {
            return Ok(());
        };

        if movement.forward == 0.0 && movement.strafe == 0.0 {
            return Ok(());
        }

        if self.only_when_hurt.get() {
            let remaining = player.hurt_time(env)?.remaining;

            if remaining == 0 || remaining < self.hurt_time.get() {
                return Ok(());
            }
        }

        let strength = if movement.on_ground {
            self.ground_speed.get()
        } else {
            self.air_speed.get()
        };
        let velocity = movement.velocity;
        let speed = velocity.horizontal_length();

        if strength == 0 || speed < 1e-4 {
            return Ok(());
        }

        let yaw = self.movement_yaw(env, &minecraft, &movement)?;
        let direction = movement.direction(yaw);

        let horizontal = velocity.with_y(0.0);
        let blended = horizontal.lerp(direction.scale(speed), f64::from(strength) / 100.0);
        let blended_speed = blended.horizontal_length();

        if blended_speed < 1e-4 {
            return Ok(());
        }

        player.set_velocity(env, blended.scale(speed / blended_speed).with_y(velocity.y))
    }
}
