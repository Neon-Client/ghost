use jni::Env;
use neon_sdk::{CameraOverride, SdkError, set_camera_override};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Toggle},
    settings,
};

pub struct CameraFeature {
    disable_hurt_effect: Toggle,
    disable_clipping: Toggle,
}

impl CameraFeature {
    pub fn new() -> Self {
        Self {
            disable_hurt_effect: Toggle::new("disable_hurt_effect", "Disable Hurt Effect", true),
            disable_clipping: Toggle::new("disable_clipping", "Disable Clipping", true),
        }
    }
}

impl Feature for CameraFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "camera",
            name: "Camera",
            category: Category::Visual,
            description: "Modifies how the player camera behaves",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.disable_hurt_effect, self.disable_clipping]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        set_camera_override(CameraOverride::default());

        Ok(())
    }

    fn on_frame(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        set_camera_override(CameraOverride {
            hide_hurt_effect: self.disable_hurt_effect.get(),
            disable_clipping: self.disable_clipping.get(),
        });

        Ok(())
    }
}
