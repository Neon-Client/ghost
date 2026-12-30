use jni::Env;
use neon_sdk::{AdvanceTimer, SdkError, TimerStep};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Number, format_number},
    settings,
};

pub struct GameSpeedFeature {
    speed: Number,
    last_partial: Option<f64>,
}

impl GameSpeedFeature {
    pub fn new() -> Self {
        Self {
            speed: Number::new("speed", "Speed", 0.1..=10.0, 1.0).step(0.05),
            last_partial: None,
        }
    }

    fn scale(&mut self, step: TimerStep, speed: f64) -> TimerStep {
        let Some(previous) = self.last_partial else {
            self.last_partial = Some(f64::from(step.partial_tick));
            return step;
        };

        if (speed - 1.0).abs() < f64::EPSILON {
            self.last_partial = Some(f64::from(step.partial_tick));
            return step;
        }

        let raw_delta = (f64::from(step.ticks) + f64::from(step.partial_tick) - previous).max(0.0);
        let total = previous + raw_delta * speed;
        let ticks = (total.floor() as i32).clamp(0, 10);
        let partial_tick = (total - total.floor()).clamp(0.0, 1.0 - f64::from(f32::EPSILON)) as f32;

        self.last_partial = Some(f64::from(partial_tick));

        TimerStep {
            ticks,
            partial_tick,
        }
    }
}

impl Feature for GameSpeedFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "game_speed",
            name: "Game Speed",
            category: Category::Miscellaneous,
            description: "Modifies client game speed",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(format!("{}x", format_number(self.speed.get(), false)))
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.speed]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.last_partial = None;

        Ok(())
    }

    fn on_advance_timer(
        &mut self,
        _env: &mut Env,
        event: &mut AdvanceTimer,
    ) -> Result<(), SdkError> {
        event.step = self.scale(event.step, self.speed.get());

        Ok(())
    }
}
