use jni::Env;
use neon_sdk::{Minecraft, SdkError};

use crate::{
    feature::{Category, Feature, Listed, Metadata, NumberRange, Unit},
    settings,
};

pub struct FastBreakFeature {
    delay: NumberRange<i32>,
    remaining: i32,
}

impl FastBreakFeature {
    pub fn new() -> Self {
        Self {
            delay: NumberRange::new("delay", "Delay", 0..=5, [1, 3]).unit(Unit::Ticks),
            remaining: 0,
        }
    }
}

impl Feature for FastBreakFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "fast_break",
            name: "Fast Break",
            category: Category::Player,
            description: "Allows you to break block faster",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.delay]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let remaining = minecraft.break_delay(env)?;

        if remaining <= self.remaining {
            self.remaining = remaining;

            return Ok(());
        }

        self.remaining = remaining.min(self.delay.sample());

        minecraft.set_break_delay(env, self.remaining)
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.remaining = 0;

        Ok(())
    }
}
