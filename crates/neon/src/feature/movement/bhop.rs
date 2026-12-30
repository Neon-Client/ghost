use jni::Env;
use neon_sdk::{Minecraft, SdkError};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Number, format_number},
    game::rotation,
    settings,
};

pub struct BhopFeature {
    speed: Number,
}

impl BhopFeature {
    pub fn new() -> Self {
        Self {
            speed: Number::new("speed", "Speed", 0.1..=2.0, 0.4),
        }
    }
}

impl Feature for BhopFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "bhop",
            name: "Bhop",
            category: Category::Movement,
            description: "Basic bhop speed",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(format_number(self.speed.get(), false))
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.speed]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let Some(player) = Minecraft::get(env)?.player(env)? else {
            return Ok(());
        };

        let Some(movement) = player.movement(env)? else {
            return Ok(());
        };

        if movement.forward == 0.0 && movement.strafe == 0.0 {
            return Ok(());
        }

        let yaw = rotation::current().map_or(movement.yaw, |silent| silent.yaw);
        let vertical = if movement.on_ground {
            f64::from(movement.jump_power)
        } else {
            movement.velocity.y
        };

        player.set_velocity(
            env,
            movement
                .direction(yaw)
                .scale(self.speed.get())
                .with_y(vertical),
        )
    }
}
