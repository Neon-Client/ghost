use jni::Env;
use neon_sdk::{ItemUseMovement, SdkError};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Number, format_number},
    settings,
};

pub struct NoSlowFeature {
    multiplier: Number<f32>,
}

impl NoSlowFeature {
    pub fn new() -> Self {
        Self {
            multiplier: Number::new("multiplier", "Multiplier", 0.0..=1.0, 1.0),
        }
    }
}

impl Feature for NoSlowFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "no_slow",
            name: "No Slow",
            category: Category::Movement,
            description: "Reduces movement slowdown while using items",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(format_number(f64::from(self.multiplier.get()), false))
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.multiplier]
    }

    fn on_tick(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        let multiplier = self.multiplier.get();
        let factor = 0.2 + 0.8 * multiplier;

        neon_sdk::set_item_use_movement((multiplier > 0.0).then_some(ItemUseMovement {
            input_scale: factor / 0.2,
            allow_sprint: factor >= 0.8,
        }));

        Ok(())
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        neon_sdk::set_item_use_movement(None);

        Ok(())
    }
}
