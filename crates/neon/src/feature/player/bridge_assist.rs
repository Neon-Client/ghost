use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{
    Aabb, Hand, ItemKind, Level, LocalPlayer, Minecraft, Movement, SdkError, Size, Vec3, backend,
};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Number, NumberRange, Toggle, Unit},
    game::simulation::PlayerSimulation,
    settings,
};

const SNEAK_INPUT_SCALE: f32 = 0.3;

pub struct BridgeAssistFeature {
    pitch_check: Toggle,
    pitch: Number<f32>,
    timing: Number,
    randomize_timing: Toggle,
    timing_range: NumberRange,
    sneak_time: NumberRange<i32>,
    blocks_only: Toggle,
    sneaking: bool,
    release_at: Option<Instant>,
    sampled_timing: Option<f64>,
}

impl BridgeAssistFeature {
    pub fn new() -> Self {
        Self {
            pitch_check: Toggle::new("pitch_check", "Pitch check", true),
            pitch: Number::new("pitch", "Pitch", 0.0..=90.0, 70.0)
                .step(0.5)
                .unit(Unit::Degrees)
                .description("Only sneaks while looking at or below this pitch"),
            timing: Number::new("timing", "Timing", 0.0..=0.5, 0.0)
                .step(0.01)
                .description(
                    "How far before the edge to sneak, in blocks. 0 sneaks as late as possible",
                ),
            randomize_timing: Toggle::new("randomize_timing", "Randomize timing", false),
            timing_range: NumberRange::new("timing_range", "Timing range", 0.0..=0.5, [0.0, 0.15])
                .step(0.01)
                .description(
                    "How far before the edge to sneak, in blocks, picked between min and max each time",
                ),
            sneak_time: NumberRange::new("sneak_time", "Sneak time", 0..=1000, [100, 200])
                .step(10)
                .unit(Unit::Milliseconds)
                .description("Minimum time to stay sneaking, picked between min and max each time"),
            blocks_only: Toggle::new("blocks_only", "Only while holding blocks", false),
            sneaking: false,
            release_at: None,
            sampled_timing: None,
        }
    }

    fn timing(&mut self) -> f64 {
        if !self.randomize_timing.get() {
            return self.timing.get();
        }

        *self
            .sampled_timing
            .get_or_insert_with(|| self.timing_range.sample())
    }

    fn sneak_duration(&self) -> Duration {
        Duration::from_millis(self.sneak_time.sample().max(0) as u64)
    }

    fn press(&mut self, env: &mut Env, minecraft: &Minecraft, down: bool) -> Result<(), SdkError> {
        self.sneaking = down;

        if down {
            self.release_at = Some(Instant::now() + self.sneak_duration());
        } else {
            self.release_at = None;
            self.sampled_timing = None;
        }

        minecraft.set_sneak_key(env, down)
    }

    fn forget(&mut self) {
        self.sneaking = false;
        self.release_at = None;
        self.sampled_timing = None;
    }

    fn conditions_met(&self, env: &mut Env, player: &LocalPlayer) -> Result<bool, SdkError> {
        if self.pitch_check.get() && player.rotation(env)?.pitch < self.pitch.get() {
            return Ok(false);
        }

        if self.blocks_only.get() {
            let Some(stack) = player.held_item(env, Hand::Main)? else {
                return Ok(false);
            };

            if stack.kind(env)? != ItemKind::Block {
                return Ok(false);
            }
        }

        Ok(true)
    }

    fn near_edge(
        &mut self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
    ) -> Result<bool, SdkError> {
        let Some(level) = minecraft.level(env)? else {
            return Ok(false);
        };

        let Some(movement) = player.movement(env)? else {
            return Ok(false);
        };

        if !movement.on_ground || movement.jumping {
            return Ok(false);
        }

        let legacy = backend()?.info().version.is_legacy();
        let drop = if legacy {
            1.0
        } else {
            f64::from(movement.step_height)
        };

        let start = movement.position;
        let mut walking = PlayerSimulation::new(unsneaked(movement), legacy);

        walking.step(env, &level, player)?;

        let end = walking.movement().position;
        let stride = Vec3 {
            y: 0.0,
            ..end - start
        };
        let length = stride.horizontal_length();

        if length < 1.0E-4 {
            return Ok(false);
        }

        let probe = start + stride.scale(1.0 + self.timing() / length);

        Ok(!is_supported(
            env,
            &level,
            player,
            probe,
            movement.size,
            drop,
        )?)
    }
}

impl Feature for BridgeAssistFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "bridge_assist",
            name: "Bridge Assist",
            category: Category::Player,
            description: "Sneaks at the edge of blocks to stop you from falling off",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let randomize = self.randomize_timing.get();

        settings![
            self.pitch_check,
            self.pitch => self.pitch_check.get(),
            self.randomize_timing,
            self.timing => !randomize,
            self.timing_range => randomize,
            self.sneak_time,
            self.blocks_only,
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.forget();
            return Ok(());
        };

        if minecraft.is_sneak_key_held(env)? {
            self.forget();
            return Ok(());
        }

        if minecraft.has_screen(env)? || !minecraft.is_in_game(env)? {
            if self.sneaking {
                self.press(env, &minecraft, false)?;
            }

            return Ok(());
        }

        let wanted =
            self.conditions_met(env, &player)? && self.near_edge(env, &minecraft, &player)?;

        if self.sneaking {
            let held_long_enough = self
                .release_at
                .is_none_or(|release_at| Instant::now() >= release_at);

            if !wanted && held_long_enough {
                self.press(env, &minecraft, false)?;
            }
        } else if wanted {
            self.press(env, &minecraft, true)?;
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        if self.sneaking && !minecraft.is_sneak_key_held(env)? {
            minecraft.set_sneak_key(env, false)?;
        }

        self.forget();

        Ok(())
    }
}

fn unsneaked(movement: Movement) -> Movement {
    if !movement.sneaking {
        return movement;
    }

    let restore = |input: f32| (input / SNEAK_INPUT_SCALE).clamp(-1.0, 1.0);

    Movement {
        forward: restore(movement.forward),
        strafe: restore(movement.strafe),
        sneaking: false,
        ..movement
    }
}

fn is_supported(
    env: &mut Env,
    level: &Level,
    player: &LocalPlayer,
    feet: Vec3,
    size: Size,
    drop: f64,
) -> Result<bool, SdkError> {
    let below = Aabb::around(feet, size).offset(Vec3 {
        y: -drop,
        ..Vec3::ZERO
    });

    Ok(level
        .collisions(env, player, below)?
        .into_iter()
        .any(|obstacle| obstacle.intersects(below)))
}
