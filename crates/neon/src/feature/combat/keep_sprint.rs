use jni::Env;
use neon_sdk::{AttackSlowdown, SdkError};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Number, Toggle},
    settings,
};

pub struct KeepSprintFeature {
    multiplier: Number,
    modify_sprint: Toggle,
}

impl KeepSprintFeature {
    pub fn new() -> Self {
        Self {
            multiplier: Number::new("multiplier", "Multiplier", 0.6..=1.0, 1.0),
            modify_sprint: Toggle::new("modify_sprint", "Modify Sprint", true),
        }
    }
}

impl Feature for KeepSprintFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "keep_sprint",
            name: "Keep Sprint",
            category: Category::Combat,
            description: "Modifies hit slowdown",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.multiplier, self.modify_sprint]
    }

    fn on_attack_slowdown(
        &mut self,
        _env: &mut Env,
        event: &mut AttackSlowdown,
    ) -> Result<(), SdkError> {
        event.keep_sprint = self.modify_sprint.get();
        event.motion = self.multiplier.get();
        Ok(())
    }
}
