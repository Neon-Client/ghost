use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use jni::Env;
use neon_sdk::{Hand, ItemKind, ItemStack, LocalPlayer, Minecraft, MouseButton, SdkError};

use crate::{
    feature::{self, Category, Feature, Listed, Metadata, Number, NumberRange, Unit},
    menu, settings,
};

static BUSY: AtomicBool = AtomicBool::new(false);

pub fn is_busy() -> bool {
    BUSY.load(Ordering::Relaxed)
}

pub fn healing_amount(env: &mut Env, stack: &ItemStack) -> Result<Option<f32>, SdkError> {
    if stack.kind(env)? != ItemKind::SplashPotion {
        return Ok(None);
    }

    let heal = stack
        .potion_effects(env)?
        .into_iter()
        .filter(|effect| effect.id == "instant_health")
        .map(|effect| 4.0 * 2f32.powi(effect.amplifier.clamp(0, 4)))
        .fold(None, |best: Option<f32>, heal| {
            Some(best.map_or(heal, |best| best.max(heal)))
        });

    Ok(heal)
}

pub fn hotbar_pots(env: &mut Env, player: &LocalPlayer) -> Result<Vec<(i32, f32)>, SdkError> {
    let mut pots = Vec::new();

    for slot in 0..9 {
        let Some(stack) = player.hotbar_item(env, slot)? else {
            continue;
        };

        if let Some(heal) = healing_amount(env, &stack)? {
            pots.push((slot, heal));
        }
    }

    Ok(pots)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Start,
    Switch,
    Throw,
    SwitchBack,
    Done,
}

pub struct ThrowPotFeature {
    delay: NumberRange<f64>,
    switch_back_delay: NumberRange<f64>,
    efficiency: Number<f64>,
    max_pots: Number<i32>,
    stage: Stage,
    due: Option<Instant>,
    original_slot: Option<i32>,
    remaining: u8,
}

impl ThrowPotFeature {
    pub fn new() -> Self {
        Self {
            delay: NumberRange::new("delay", "Delay", 0.0..=500.0, [50.0, 100.0])
                .unit(Unit::Milliseconds)
                .description("Delay before switching to the pot and between each throw"),
            switch_back_delay: NumberRange::new(
                "switch_back_delay",
                "Switch back delay",
                0.0..=500.0,
                [60.0, 120.0],
            )
            .unit(Unit::Milliseconds),
            efficiency: Number::new("efficiency", "Efficiency", 50.0..=100.0, 100.0)
                .step(5.0)
                .unit(Unit::Percentage)
                .description(
                    "How much of a pot's healing must be missing to throw an extra one. At \
                     100%, each pot past the first needs its full heal missing (4 hearts for \
                     Healing II)",
                ),
            max_pots: Number::new("max_pots", "Max pots", 1..=4, 2)
                .description("Most pots thrown in one activation"),
            stage: Stage::Start,
            due: None,
            original_slot: None,
            remaining: 0,
        }
    }

    fn sample(range: &NumberRange<f64>) -> Duration {
        Duration::from_secs_f64(range.sample().max(0.0) / 1000.0)
    }

    fn set_stage(&mut self, stage: Stage, due: Option<Instant>) {
        self.stage = stage;
        self.due = due;
        BUSY.store(
            !matches!(stage, Stage::Start | Stage::Done),
            Ordering::Relaxed,
        );
    }

    fn reset(&mut self) {
        self.original_slot = None;
        self.remaining = 0;
        self.set_stage(Stage::Start, None);
    }

    fn finish(&mut self, env: &mut Env, player: Option<&LocalPlayer>) -> Result<(), SdkError> {
        if let (Some(player), Some(slot)) = (player, self.original_slot.take()) {
            player.select_slot(env, slot)?;
        }

        self.remaining = 0;
        self.set_stage(Stage::Done, None);
        feature::disable::<Self>();

        Ok(())
    }

    fn needed(&self, health: f32, max_health: f32, pots: &[(i32, f32)]) -> u8 {
        let Some(heal) = pots.iter().map(|(_, heal)| *heal).reduce(f32::max) else {
            return 0;
        };

        let missing = max_health - health;

        if missing <= 0.0 {
            return 0;
        }

        let per_pot = heal * (self.efficiency.get() as f32 / 100.0);
        let count = (missing / per_pot.max(0.5)).floor().max(1.0) as usize;
        let max = self.max_pots.get().max(1) as usize;

        count.min(max).min(pots.len()) as u8
    }
}

impl Feature for ThrowPotFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "throw_pot",
            name: "Throw Pot",
            category: Category::Player,
            description: "Throws the healing pots you need, switches back, then turns off",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.delay,
            self.switch_back_delay,
            self.efficiency,
            self.max_pots,
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.stage == Stage::Done {
            return Ok(());
        }

        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            return self.finish(env, None);
        };

        if menu::is_open() || minecraft.has_screen(env)? || !player.is_alive(env)? {
            return self.finish(env, Some(&player));
        }

        let now = Instant::now();

        if self.due.is_some_and(|due| now < due) {
            return Ok(());
        }

        let pots = hotbar_pots(env, &player)?;

        match self.stage {
            Stage::Start => {
                if player.is_using_item(env)?
                    && let Some(stack) = player.held_item(env, Hand::Main)?
                    && stack.kind(env)? != ItemKind::Sword
                {
                    return Ok(());
                }

                let health = player.health(env)?;
                let max_health = player.max_health(env)?;

                let count = self.needed(health, max_health, &pots);

                if count == 0 {
                    return self.finish(env, Some(&player));
                }

                self.remaining = count;
                self.original_slot = Some(player.selected_slot(env)?);
                self.set_stage(Stage::Switch, Some(now + Self::sample(&self.delay)));
            }

            Stage::Switch => {
                let Some(&(slot, _)) = pots.first() else {
                    self.set_stage(
                        Stage::SwitchBack,
                        Some(now + Self::sample(&self.switch_back_delay)),
                    );

                    return Ok(());
                };

                if player.selected_slot(env)? != slot {
                    player.select_slot(env, slot)?;
                }

                self.set_stage(Stage::Throw, Some(now + Self::sample(&self.delay)));
            }

            Stage::Throw => {
                let selected = player.selected_slot(env)?;

                if pots.iter().any(|&(slot, _)| slot == selected) {
                    minecraft.click(env, MouseButton::Right)?;
                    self.remaining = self.remaining.saturating_sub(1);
                }

                if self.remaining > 0 && pots.len() > 1 {
                    self.set_stage(Stage::Switch, Some(now + Self::sample(&self.delay)));
                } else {
                    self.set_stage(
                        Stage::SwitchBack,
                        Some(now + Self::sample(&self.switch_back_delay)),
                    );
                }
            }

            Stage::SwitchBack => return self.finish(env, Some(&player)),
            Stage::Done => {}
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if let Some(slot) = self.original_slot
            && let Some(player) = Minecraft::get(env)?.player(env)?
        {
            player.select_slot(env, slot)?;
        }

        self.reset();

        Ok(())
    }
}
