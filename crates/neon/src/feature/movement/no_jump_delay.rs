use jni::Env;
use neon_sdk::{Aabb, Minecraft, SdkError, Vec3};

use crate::feature::{Category, Feature, Metadata};

pub struct NoJumpDelayFeature {
    down: bool,
}

impl NoJumpDelayFeature {
    pub const fn new() -> Self {
        Self { down: true }
    }
}

impl Feature for NoJumpDelayFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "no_jump_delay",
            name: "No Jump Delay",
            category: Category::Movement,
            description: "Removes the jump delay",
        }
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.down = true;
            return Ok(());
        };

        player.set_jump_delay(env, 0)?;

        if minecraft.has_screen(env)? || !minecraft.is_jump_key_held(env)? {
            self.down = true;
            return Ok(());
        }

        let Some(level) = minecraft.level(env)? else {
            return Ok(());
        };

        let bounds = player.bounding_box(env)?;
        let above = Aabb {
            min: Vec3 {
                y: bounds.max.y,
                ..bounds.min
            },
            max: Vec3 {
                y: bounds.max.y + 1.0,
                ..bounds.max
            },
        };
        let below = Aabb {
            min: Vec3 {
                y: bounds.min.y - 1.0,
                ..bounds.min
            },
            max: Vec3 {
                y: bounds.min.y,
                ..bounds.max
            },
        };

        let sandwiched = !level.collisions(env, &player, above)?.is_empty()
            && !level.collisions(env, &player, below)?.is_empty();
        let down = !sandwiched || !self.down;

        if down == self.down {
            return Ok(());
        }

        self.down = down;

        minecraft.press_jump_key(env, down)
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        if !self.down && minecraft.is_jump_key_held(env)? {
            minecraft.press_jump_key(env, true)?;
        }

        self.down = true;

        Ok(())
    }
}
