use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{LocalPlayer, Minecraft, SdkError};

use crate::{
    feature::{
        self, Category, Feature, Listed, Metadata, NumberRange, Unit,
        player::throw_pot::{self, healing_amount},
    },
    menu, settings,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    Opening,
    Refilling,
    Closing,
    Done,
}

pub struct RefillFeature {
    delay: NumberRange<f64>,
    start_delay: NumberRange<f64>,
    close_delay: NumberRange<f64>,
    stage: Stage,
    due: Option<Instant>,
    opened_by_us: bool,
}

impl RefillFeature {
    pub fn new() -> Self {
        Self {
            delay: NumberRange::new("delay", "Delay", 0.0..=500.0, [80.0, 150.0])
                .unit(Unit::Milliseconds)
                .description("Delay between each potion moved into the hotbar"),
            start_delay: NumberRange::new(
                "start_delay",
                "Start delay",
                0.0..=1000.0,
                [100.0, 200.0],
            )
            .unit(Unit::Milliseconds)
            .description("Delay before opening the inventory and before the first click"),
            close_delay: NumberRange::new(
                "close_delay",
                "Close delay",
                0.0..=1000.0,
                [100.0, 200.0],
            )
            .unit(Unit::Milliseconds),
            stage: Stage::Start,
            due: None,
            opened_by_us: false,
        }
    }

    fn sample(range: &NumberRange<f64>) -> Duration {
        Duration::from_secs_f64(range.sample().max(0.0) / 1000.0)
    }

    fn set_stage(&mut self, stage: Stage, due: Option<Instant>) {
        self.stage = stage;
        self.due = due;
    }

    fn finish(&mut self) {
        self.opened_by_us = false;
        self.set_stage(Stage::Done, None);
        feature::disable::<Self>();
    }

    fn next_pot(env: &mut Env, player: &LocalPlayer) -> Result<Option<i32>, SdkError> {
        if !Self::has_free_hotbar_slot(env, player)? {
            return Ok(None);
        }

        for slot in 9..36 {
            let Some(stack) = player.inventory_item(env, slot)? else {
                continue;
            };

            if healing_amount(env, &stack)?.is_some() {
                return Ok(Some(slot));
            }
        }

        Ok(None)
    }

    fn has_free_hotbar_slot(env: &mut Env, player: &LocalPlayer) -> Result<bool, SdkError> {
        for slot in 0..9 {
            if player.hotbar_item(env, slot)?.is_none() {
                return Ok(true);
            }
        }

        Ok(false)
    }
}

impl Feature for RefillFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "refill",
            name: "Refill",
            category: Category::Player,
            description: "Fills your hotbar with splash healing potions, then turns off",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.delay, self.start_delay, self.close_delay]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.stage == Stage::Done {
            return Ok(());
        }

        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.finish();

            return Ok(());
        };

        let now = Instant::now();
        let inventory_open = minecraft.is_inventory_open(env)?;

        match self.stage {
            Stage::Start => {
                if Self::next_pot(env, &player)?.is_none() {
                    self.finish();

                    return Ok(());
                }

                if inventory_open {
                    self.set_stage(
                        Stage::Refilling,
                        Some(now + Self::sample(&self.start_delay)),
                    );
                } else {
                    self.set_stage(Stage::Opening, Some(now + Self::sample(&self.start_delay)));
                }
            }

            Stage::Opening => {
                if self.due.is_some_and(|due| now < due) {
                    return Ok(());
                }

                if inventory_open {
                    self.set_stage(Stage::Refilling, Some(now + Self::sample(&self.delay)));

                    return Ok(());
                }

                if menu::is_open() || throw_pot::is_busy() || minecraft.has_screen(env)? {
                    return Ok(());
                }

                minecraft.open_inventory(env, &player)?;
                self.opened_by_us = true;
                self.set_stage(
                    Stage::Refilling,
                    Some(now + Self::sample(&self.start_delay)),
                );
            }

            Stage::Refilling => {
                if !inventory_open {
                    self.finish();

                    return Ok(());
                }

                if self.due.is_some_and(|due| now < due) {
                    return Ok(());
                }

                if let Some(slot) = Self::next_pot(env, &player)? {
                    minecraft.click_slot(env, &player, slot, 0, true)?;
                    self.set_stage(Stage::Refilling, Some(now + Self::sample(&self.delay)));
                } else if self.opened_by_us {
                    self.set_stage(Stage::Closing, Some(now + Self::sample(&self.close_delay)));
                } else {
                    self.finish();
                }
            }

            Stage::Closing => {
                if self.due.is_some_and(|due| now < due) {
                    return Ok(());
                }

                if inventory_open {
                    minecraft.close_container(env, &player)?;
                }

                self.finish();
            }

            Stage::Done => {}
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.opened_by_us
            && let minecraft = Minecraft::get(env)?
            && minecraft.is_inventory_open(env)?
            && let Some(player) = minecraft.player(env)?
        {
            minecraft.close_container(env, &player)?;
        }

        self.opened_by_us = false;
        self.set_stage(Stage::Start, None);

        Ok(())
    }
}
