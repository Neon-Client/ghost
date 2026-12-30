use jni::Env;
use neon_sdk::{Minecraft, SdkError};

use crate::feature::{Category, Feature, Metadata, combat::velocity};

pub struct SprintFeature;

impl Feature for SprintFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "sprint",
            name: "Sprint",
            category: Category::Movement,
            description: "Automatically holds sprint while moving",
        }
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            return Ok(());
        };

        if velocity::take_sprint_reset() {
            player.set_sprinting(env, false)?;
            return minecraft.set_sprint_key(env, false);
        }

        minecraft.set_sprint_key(env, true)
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        Minecraft::get(env)?.set_sprint_key(env, false)
    }
}
