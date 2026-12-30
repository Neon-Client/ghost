use jni::Env;
use neon_sdk::{Minecraft, SdkError};

use crate::feature::{Category, Feature, Metadata};

pub struct NoHitDelayFeature;

impl NoHitDelayFeature {
    pub const fn new() -> Self {
        Self
    }
}

impl Feature for NoHitDelayFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "no_hit_delay",
            name: "No Hit Delay",
            category: Category::Combat,
            description: "Removes the attack cooldown after clicking at nothing",
        }
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        Minecraft::get(env)?.reset_attack_delay(env)
    }
}
