use jni::Env;
use neon_sdk::{Minecraft, Perspective, Rotation, SdkError};

use crate::{
    feature::{Category, Feature, Metadata},
    game::rotation::{self, Owner, Priority},
};

pub struct FreeLookFeature {
    frozen: Option<Rotation>,
    previous_perspective: Option<Perspective>,
}

impl FreeLookFeature {
    pub fn new() -> Self {
        Self {
            frozen: None,
            previous_perspective: None,
        }
    }

    pub fn frozen(&self) -> Option<Rotation> {
        self.frozen
    }
}

impl Feature for FreeLookFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "free_look",
            name: "Free Look",
            category: Category::Visual,
            description: "Look around freely while held without turning the player",
        }
    }

    fn hold_to_activate(&self) -> bool {
        true
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if let Some(perspective) = self.previous_perspective.take() {
            Minecraft::get(env)?.set_perspective(env, perspective)?;
        }

        if let Some(frozen) = self.frozen.take() {
            rotation::to(Owner::FreeLook, frozen).apply_now(env)?;
        }

        Ok(())
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.frozen = None;
            self.previous_perspective = None;

            return Ok(());
        };

        if self.previous_perspective.is_none() {
            self.previous_perspective = Some(minecraft.perspective(env)?);
            minecraft.set_perspective(env, Perspective::ThirdPersonBack)?;
        }

        let frozen = match self.frozen {
            Some(frozen) => frozen,
            None => *self.frozen.insert(player.rotation(env)?),
        };

        rotation::to(Owner::FreeLook, frozen)
            .silent(true)
            .priority(Priority::Low)
            .correct_movement(false)
            .apply();

        Ok(())
    }
}
