use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use jni::Env;
use neon_sdk::{
    AttackEntity, ItemKind, LocalPlayer, Minecraft, MouseButton, OutboundPacketKind, SdkError,
    SendPacket, backend, set_block_animation,
};

use crate::{
    feature::{Category, Choice, Feature, Listed, Metadata, NumberRange, Options, Toggle},
    game::{
        held_item,
        lag::{self, Delayer, Direction},
    },
    options, settings,
};

const JITTER: f64 = 0.15;

static ACTIVE: AtomicBool = AtomicBool::new(false);
static PENDING_BLOCK: AtomicBool = AtomicBool::new(false);

pub fn is_active() -> bool {
    ACTIVE.load(Ordering::Relaxed)
}

pub fn notify_left_click() {
    PENDING_BLOCK.store(true, Ordering::Release);
}

options! {
    pub enum AutoBlockMode {
        Legit = "Legit",
    }
}

pub struct AutoBlockFeature {
    mode: Choice<AutoBlockMode>,
    rcps: NumberRange,
    require_right_click: Toggle,
    blink: Toggle,
    always_show_block_animation: Toggle,
    state: State,
}

struct State {
    cycle: Option<Cycle>,
    last_left_click: Option<Instant>,
    was_left_held: bool,
    pending_block: bool,
    blinking: bool,
    blink_ticks: u32,
}

struct Cycle {
    down: bool,
    next_edge: Instant,
    next_click: Instant,
    last_release: Instant,
    rate: f64,
}

impl AutoBlockFeature {
    pub fn new() -> Self {
        Self {
            mode: Choice::new("mode", "Mode", AutoBlockMode::Legit),
            rcps: NumberRange::new("rcps", "RCPS", 1.0..=10.0, [7.0, 10.0]),
            require_right_click: Toggle::new("require_right_click", "Require right click", true),
            blink: Toggle::new("blink", "Blink", false),
            always_show_block_animation: Toggle::new(
                "always_show_block_animation",
                "Show block animation",
                false,
            ),
            state: State {
                cycle: None,
                last_left_click: None,
                was_left_held: false,
                pending_block: false,
                blinking: false,
                blink_ticks: 0,
            },
        }
    }

    fn period(rate: f64) -> Duration {
        let jitter = 1.0 + (fastrand::f64() * 2.0 - 1.0) * JITTER;

        Duration::from_secs_f64((jitter / rate.max(0.1)).max(0.02))
    }

    fn tap_hold(period: Duration) -> Duration {
        let hold = Duration::from_secs_f64(0.012 + fastrand::f64() * 0.006);

        hold.min(period.mul_f64(0.35))
    }

    fn max_blink_ticks(&self, rate: Option<f64>) -> u32 {
        let rcps = rate.unwrap_or(*self.rcps.get().start()).max(0.5);
        let period_ticks = (20.0 * (1.0 + JITTER) / rcps).ceil() as u32;

        8 + period_ticks
    }

    fn drifted(&self, rate: f64) -> f64 {
        let rcps = self.rcps.get();
        let step = (fastrand::f64() - 0.5) * (rcps.end() - rcps.start()) * 0.3;

        (rate + step).clamp(*rcps.start(), *rcps.end())
    }

    fn check_active(
        &mut self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        now: Instant,
    ) -> Result<bool, SdkError> {
        let right_ok =
            !self.require_right_click.get() || minecraft.is_button_held(env, MouseButton::Right)?;

        let can_use = minecraft.is_in_game(env)?
            && right_ok
            && !minecraft.is_crosshair_on_block(env)?
            && held_item::is_holding(env, player, ItemKind::Sword)?;

        if !can_use {
            return Ok(false);
        }

        let left_held = minecraft.is_button_held(env, MouseButton::Left)?;
        let synthetic_left = PENDING_BLOCK.swap(false, Ordering::AcqRel);

        if synthetic_left || (left_held && !self.state.was_left_held) {
            self.state.pending_block = true;
            self.state.last_left_click = Some(now);
        }

        self.state.was_left_held = left_held;

        if left_held {
            self.state.last_left_click = Some(now);
            return Ok(true);
        }

        Ok(self
            .state
            .last_left_click
            .is_some_and(|last| now.saturating_duration_since(last) <= Duration::from_millis(50)))
    }
}

impl State {
    fn dispatch_packets(&mut self) {
        if self.blinking || lag::is_holding(Direction::Outbound, Delayer::AutoBlock) {
            lag::release(Direction::Outbound, Delayer::AutoBlock);
        }

        self.blinking = false;
        self.blink_ticks = 0;
    }
}

impl Feature for AutoBlockFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "auto_block",
            name: "Auto Block",
            category: Category::Combat,
            description: "Automatically blocks with a sword in fights",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().label().to_owned())
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let legit = self.mode.get() == AutoBlockMode::Legit;
        let legacy = backend().is_ok_and(|backend| backend.info().version.is_legacy());

        settings![
            self.mode,
            self.rcps => legit,
            self.require_right_click => legit,
            self.blink => legit,
            self.always_show_block_animation => legit,
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if !self.blink.get() {
            self.state.dispatch_packets();
            return Ok(());
        }

        let minecraft = Minecraft::get(env)?;
        let Some(player) = minecraft.player(env)? else {
            ACTIVE.store(false, Ordering::Relaxed);
            self.state.dispatch_packets();
            return Ok(());
        };

        let active = self.check_active(env, &minecraft, &player, Instant::now())?;
        let using_item = player.is_using_item(env)?;

        if !active {
            ACTIVE.store(false, Ordering::Relaxed);
            self.state.dispatch_packets();
            return Ok(());
        }

        if self.state.blinking && !using_item {
            self.state.blink_ticks += 1;

            let max_ticks = self.max_blink_ticks(self.state.cycle.as_ref().map(|cycle| cycle.rate));

            if self.state.blink_ticks >= max_ticks {
                self.state.dispatch_packets();
            }
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        ACTIVE.store(false, Ordering::Relaxed);
        PENDING_BLOCK.store(false, Ordering::Relaxed);
        set_block_animation(false);

        self.state.dispatch_packets();
        self.state.last_left_click = None;
        self.state.was_left_held = false;
        self.state.pending_block = false;

        let previous = self.state.cycle.take();

        if let Some(cycle) = previous {
            let minecraft = Minecraft::get(env)?;

            if minecraft.is_in_game(env)? {
                let held = minecraft.is_button_held(env, MouseButton::Right)?;
                if !cycle.down && held {
                    minecraft.press(env, MouseButton::Right, true)?;
                } else if cycle.down && !held {
                    minecraft.press(env, MouseButton::Right, false)?;
                }
            }
        }

        Ok(())
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            ACTIVE.store(false, Ordering::Relaxed);
            set_block_animation(false);
            self.state.cycle = None;
            self.state.last_left_click = None;
            self.state.dispatch_packets();
            return Ok(());
        };

        let now = Instant::now();
        let active = self.check_active(env, &minecraft, &player, now)?;

        set_block_animation(active && self.always_show_block_animation.get());

        if !active {
            ACTIVE.store(false, Ordering::Relaxed);
            PENDING_BLOCK.store(false, Ordering::Relaxed);

            self.state.dispatch_packets();
            self.state.pending_block = false;

            let previous = self.state.cycle.take();

            if let Some(cycle) = previous
                && minecraft.is_in_game(env)?
            {
                let held = minecraft.is_button_held(env, MouseButton::Right)?;
                if !cycle.down && held {
                    minecraft.press(env, MouseButton::Right, true)?;
                } else if cycle.down && !held {
                    minecraft.press(env, MouseButton::Right, false)?;
                }
            }

            return Ok(());
        }

        ACTIVE.store(true, Ordering::Relaxed);

        let using_item = player.is_using_item(env)?;

        if using_item {
            self.state.pending_block = false;
        }

        let drifted_rate = self
            .state
            .cycle
            .as_ref()
            .map(|cycle| self.drifted(cycle.rate));
        let sampled_rate = self.rcps.sample();
        let pending_block = self.state.pending_block;

        let action = if let Some(cycle) = self.state.cycle.as_mut() {
            if cycle.down {
                if now < cycle.next_edge {
                    None
                } else {
                    cycle.down = false;
                    cycle.last_release = now;
                    Some(false)
                }
            } else if using_item {
                if now.saturating_duration_since(cycle.last_release) >= Duration::from_millis(25) {
                    cycle.last_release = now;
                    Some(false)
                } else {
                    None
                }
            } else if pending_block && now >= cycle.next_click {
                self.state.pending_block = false;
                cycle.rate = drifted_rate.unwrap_or(cycle.rate);

                let period = Self::period(cycle.rate);
                let hold = Self::tap_hold(period);

                cycle.down = true;
                cycle.next_edge = now + hold;
                cycle.next_click = if now.saturating_duration_since(cycle.next_click) > period {
                    now + period
                } else {
                    (cycle.next_click + period).max(now + hold)
                };
                Some(true)
            } else {
                None
            }
        } else {
            let rate = sampled_rate;
            let period = Self::period(rate);

            if using_item {
                self.state.cycle = Some(Cycle {
                    down: false,
                    next_edge: now,
                    next_click: now,
                    last_release: now,
                    rate,
                });

                Some(false)
            } else if pending_block {
                self.state.pending_block = false;

                let hold = Self::tap_hold(period);

                self.state.cycle = Some(Cycle {
                    down: true,
                    next_edge: now + hold,
                    next_click: now + period,
                    last_release: now,
                    rate,
                });

                Some(true)
            } else {
                self.state.cycle = Some(Cycle {
                    down: false,
                    next_edge: now,
                    next_click: now,
                    last_release: now,
                    rate,
                });

                None
            }
        };

        if let Some(down) = action {
            minecraft.press(env, MouseButton::Right, down)?;
        }

        Ok(())
    }

    fn on_send_packet(&mut self, env: &mut Env, event: &mut SendPacket) -> Result<(), SdkError> {
        if !self.blink.get() {
            self.state.dispatch_packets();
            return Ok(());
        }

        let minecraft = Minecraft::get(env)?;
        let Some(player) = minecraft.player(env)? else {
            self.state.dispatch_packets();
            return Ok(());
        };

        if !self.check_active(env, &minecraft, &player, Instant::now())? {
            self.state.dispatch_packets();
            return Ok(());
        }

        if event.kind == OutboundPacketKind::Digging {
            self.state.blinking = true;
        }

        if event.kind == OutboundPacketKind::UseItem {
            self.state.dispatch_packets();
            return Ok(());
        }

        if self.state.blinking {
            lag::hold_outbound(Delayer::AutoBlock, event);
        }

        Ok(())
    }

    fn on_attack(&mut self, _env: &mut Env, _event: &mut AttackEntity) -> Result<(), SdkError> {
        self.state.last_left_click = Some(Instant::now());
        self.state.pending_block = true;

        Ok(())
    }
}
