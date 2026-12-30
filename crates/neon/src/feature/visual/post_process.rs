use neon_ui_render::BlurKind;

use crate::{
    feature::{Category, Choice, Feature, Listed, Metadata, Number, Toggle},
    options, settings,
};

options! {
    pub enum BlurMode {
        Kawase = "Kawase",
        Gaussian = "Gaussian",
    }
}

pub struct PostProcessFeature {
    pub blur_enabled: Toggle,
    pub blur_mode: Choice<BlurMode>,
    pub blur_radius: Number<f32>,
    pub shadow_enabled: Toggle,
    pub shadow_radius: Number<f32>,
    pub shadow_strength: Number<f32>,
}

impl BlurMode {
    pub fn kind(self) -> BlurKind {
        match self {
            Self::Kawase => BlurKind::Kawase,
            Self::Gaussian => BlurKind::Gaussian,
        }
    }
}

impl PostProcessFeature {
    pub fn new() -> Self {
        Self {
            blur_enabled: Toggle::new("blur_enabled", "Enabled", true),
            blur_mode: Choice::new("blur_mode", "Mode", BlurMode::Gaussian),
            blur_radius: Number::new("blur_radius", "Radius", 0.0..=24.0, 10.0).step(0.5),
            shadow_enabled: Toggle::new("shadow_enabled", "Enabled", true),
            shadow_radius: Number::new("shadow_radius", "Radius", 0.0..=30.0, 10.0).step(0.5),
            shadow_strength: Number::new("shadow_strength", "Strength", 1.0..=1.5, 1.0).step(0.05),
        }
    }
}

impl Feature for PostProcessFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "post_process",
            name: "Post Process",
            category: Category::Visual,
            description: "Shows cool post processing effects",
        }
    }

    fn enabled_by_default(&self) -> bool {
        true
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let blur = self.blur_enabled.get();
        let shadow = self.shadow_enabled.get();

        settings![
            self.blur_enabled; "Blur",
            self.blur_mode => blur; "Blur",
            self.blur_radius => blur; "Blur",
            self.shadow_enabled; "Shadow",
            self.shadow_radius => shadow; "Shadow",
            self.shadow_strength => shadow; "Shadow",
        ]
    }
}
