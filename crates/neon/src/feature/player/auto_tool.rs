use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{BlockPos, Enchantment, Level, LocalPlayer, Minecraft, MouseButton, SdkError};

use crate::{
    feature::{Category, Feature, Listed, Metadata, NumberRange, Unit},
    menu, settings,
};

pub struct AutoToolFeature {
    switch_delay: NumberRange<f64>,
    switch_back_delay: NumberRange<f64>,
    original_slot: Option<i32>,
    switch_at: Option<Instant>,
    switch_back_at: Option<Instant>,
}

impl AutoToolFeature {
    pub fn new() -> Self {
        Self {
            switch_delay: NumberRange::new(
                "switch_delay",
                "Switch delay",
                0.0..=500.0,
                [50.0, 100.0],
            )
            .unit(Unit::Milliseconds),
            switch_back_delay: NumberRange::new(
                "switch_back_delay",
                "Switch back delay",
                0.0..=1000.0,
                [100.0, 200.0],
            )
            .unit(Unit::Milliseconds),
            original_slot: None,
            switch_at: None,
            switch_back_at: None,
        }
    }

    fn reset(&mut self) {
        self.original_slot = None;
        self.switch_at = None;
        self.switch_back_at = None;
    }
}

impl Feature for AutoToolFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "auto_tool",
            name: "Auto Tool",
            category: Category::Player,
            description: "Automatically switch to the best available tool",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.switch_delay, self.switch_back_delay]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some((level, player)) = minecraft.world(env)? else {
            self.reset();

            return Ok(());
        };

        if player.is_using_item(env)? {
            self.switch_at = None;
            self.switch_back_at = None;

            return Ok(());
        }

        let now = Instant::now();
        let target = if menu::is_open()
            || minecraft.has_screen(env)?
            || !minecraft.is_button_held(env, MouseButton::Left)?
        {
            None
        } else {
            minecraft.crosshair_block(env)?
        };

        let Some(position) = target else {
            self.switch_at = None;

            let Some(slot) = self.original_slot else {
                return Ok(());
            };

            let due = *self
                .switch_back_at
                .get_or_insert_with(|| now + delay(&self.switch_back_delay));

            if now >= due {
                player.select_slot(env, slot)?;

                self.original_slot = None;
                self.switch_back_at = None;
            }

            return Ok(());
        };

        self.switch_back_at = None;

        let Some(slot) = best_tool_slot(env, &level, &player, position)? else {
            self.switch_at = None;

            return Ok(());
        };

        let due = *self
            .switch_at
            .get_or_insert_with(|| now + delay(&self.switch_delay));

        if now >= due {
            if self.original_slot.is_none() {
                self.original_slot = Some(player.selected_slot(env)?);
            }

            player.select_slot(env, slot)?;

            self.switch_at = None;
        }

        Ok(())
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.reset();

        Ok(())
    }
}

fn delay(range: &NumberRange<f64>) -> Duration {
    Duration::from_secs_f64(range.sample() / 1000.0)
}

fn best_tool_slot(
    env: &mut Env,
    level: &Level,
    player: &LocalPlayer,
    position: BlockPos,
) -> Result<Option<i32>, SdkError> {
    if player.is_creative(env)? || level.block_hardness(env, position)? <= 0.0 {
        return Ok(None);
    }

    let selected = player.selected_slot(env)?;

    let mut best = None;
    let mut best_score = tool_score(env, level, player, selected, position)?.unwrap_or(1.0);

    for slot in 0..9 {
        let Some(score) = tool_score(env, level, player, slot, position)? else {
            continue;
        };

        if score > best_score {
            best = Some(slot);
            best_score = score;
        }
    }

    Ok(best)
}

fn tool_score(
    env: &mut Env,
    level: &Level,
    player: &LocalPlayer,
    slot: i32,
    position: BlockPos,
) -> Result<Option<f32>, SdkError> {
    let Some(stack) = player.hotbar_item(env, slot)? else {
        return Ok(None);
    };

    let speed = stack.mining_speed(env, level, position)?;
    let efficiency = stack.enchantment_level(env, level, Enchantment::Efficiency)?;

    Ok(Some(speed + efficiency as f32 * 0.1))
}
