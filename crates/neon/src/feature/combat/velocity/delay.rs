use std::{
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

use jni::Env;
use neon_sdk::{
    Entity, InboundPacketKind, Level, LocalPlayer, Minecraft, MovementInputOverride, ReceivePacket,
    SdkError, set_movement_input_override,
};

use crate::{
    feature::{self, Listed, MultiChoice, Number, Unit, movement::SprintFeature},
    game::lag::{self, Delayer, Direction},
    options, settings,
};

static AWAITING_SPRINT_RESET: AtomicBool = AtomicBool::new(false);

pub fn take_sprint_reset() -> bool {
    AWAITING_SPRINT_RESET.swap(false, Ordering::SeqCst)
}

options! {
    pub enum DispatchScenario {
        Ground = "Ground",
        AttackStart = "Attack Start",
        AttackEnd = "Attack End",
        LagBack = "Lag Back",
    }
}

options! {
    pub enum DelayCondition {
        Air = "Air",
        Sprinting = "Sprinting",
    }
}

options! {
    pub enum DelayAction {
        JumpReset = "Jump Reset",
        SprintReset = "Sprint Reset",
        AttackReduce = "Attack Reduce",
    }
}

pub(super) struct DelayMode {
    scenarios: MultiChoice<DispatchScenario>,
    conditions: MultiChoice<DelayCondition>,
    actions: MultiChoice<DelayAction>,
    air_delay: Number<i32>,
    ground_delay: Number<i32>,
    jump_hurt_time: Number<i32>,
    sprint_hurt_time: Number<i32>,
    state: State,
}

struct State {
    blinking: bool,
    flushing: bool,
    started: Option<Instant>,
    ground_tick_check: i32,
    last_lag_back: i32,
    pending_attack_reduce: bool,
}

impl DelayMode {
    pub(super) fn new() -> Self {
        Self {
            scenarios: MultiChoice::new("scenarios", "Dispatch scenarios", &[]),
            conditions: MultiChoice::new("conditions", "Required conditions", &[]),
            actions: MultiChoice::new("actions", "Actions", &[]),
            air_delay: Number::new("air_delay", "Air delay", 50..=2000, 200)
                .step(10)
                .unit(Unit::Milliseconds),
            ground_delay: Number::new("ground_delay", "Ground delay", 50..=2000, 200)
                .step(10)
                .unit(Unit::Milliseconds),
            jump_hurt_time: Number::new("jump_hurt_time", "Jump hurt time", 1..=9, 9)
                .unit(Unit::Ticks),
            sprint_hurt_time: Number::new("sprint_hurt_time", "Sprint hurt time", 1..=9, 9)
                .unit(Unit::Ticks),
            state: State {
                blinking: false,
                flushing: false,
                started: None,
                ground_tick_check: 0,
                last_lag_back: 0,
                pending_attack_reduce: false,
            },
        }
    }

    pub(super) fn settings(&self, active: bool) -> Vec<Listed<'_>> {
        settings![
            self.scenarios => active,
            self.conditions => active,
            self.actions => active,
            self.air_delay => active,
            self.ground_delay => active,
            self.jump_hurt_time => active && self.actions.contains(DelayAction::JumpReset),
            self.sprint_hurt_time => active && self.actions.contains(DelayAction::SprintReset),
        ]
    }

    pub(super) fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let Some(player) = minecraft.player(env)? else {
            set_movement_input_override(MovementInputOverride::default());
            self.dispatch_packets(Some(env))?;
            return Ok(());
        };

        if !player.is_alive(env)? {
            set_movement_input_override(MovementInputOverride::default());
            self.dispatch_packets(Some(env))?;
            return Ok(());
        }

        let level = minecraft.level(env)?;

        self.update_movement_actions(env, &minecraft, &player, level.is_some())?;

        let do_attack_reduce = self.state.pending_attack_reduce;

        self.state.pending_attack_reduce = false;

        if do_attack_reduce
            && let Some(level) = level.as_ref()
            && let Some(target) = find_furthest_player(env, &player, level)?
        {
            minecraft.attack_entity(env, &player, &target)?;
            player.send_swing(env)?;
        }

        let on_ground = player.on_ground(env)?;
        let is_sprinting = player.is_sprinting(env)?;

        if !self.state.blinking {
            self.state.flushing = false;
        }

        if self.state.last_lag_back > 0 {
            self.state.last_lag_back -= 1;
        }

        if !on_ground {
            self.state.ground_tick_check += 1;
        }

        let should_dispatch = if self.state.blinking {
            let delay_ms = if on_ground {
                self.ground_delay.get()
            } else {
                self.air_delay.get()
            } as u64;

            let reached_delay = self
                .state
                .started
                .is_some_and(|started| started.elapsed() >= Duration::from_millis(delay_ms));
            let ground_dispatch = self.scenarios.contains(DispatchScenario::Ground)
                && on_ground
                && self.state.ground_tick_check > 2;
            let failed_condition = (self.conditions.contains(DelayCondition::Sprinting)
                && !is_sprinting)
                || (self.conditions.contains(DelayCondition::Air) && on_ground);

            if ground_dispatch {
                self.state.ground_tick_check = 0;
            }

            reached_delay || ground_dispatch || failed_condition
        } else {
            false
        };

        if should_dispatch {
            self.dispatch_packets(Some(env))?;
        }

        Ok(())
    }

    fn update_movement_actions(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        has_level: bool,
    ) -> Result<(), SdkError> {
        if !has_level || player.ticks_existed(env)? <= 80 || player.is_on_fire(env)? {
            set_movement_input_override(MovementInputOverride::default());
            return Ok(());
        }

        let hurt_time = player.hurt_time(env)?.remaining;

        if hurt_time == 0 {
            set_movement_input_override(MovementInputOverride::default());
            return Ok(());
        }

        let force_jump =
            self.actions.contains(DelayAction::JumpReset) && hurt_time == self.jump_hurt_time.get();

        if self.actions.contains(DelayAction::SprintReset)
            && hurt_time == self.sprint_hurt_time.get()
        {
            if feature::is_enabled::<SprintFeature>() {
                AWAITING_SPRINT_RESET.store(true, Ordering::SeqCst);
            } else {
                player.set_sprinting(env, false)?;
                minecraft.set_sprint_key(env, false)?;
            }
        }

        set_movement_input_override(MovementInputOverride {
            force_forward: false,
            force_jump,
        });

        Ok(())
    }

    pub(super) fn on_attack(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.scenarios.contains(DispatchScenario::AttackStart) {
            self.dispatch_packets(Some(env))?;
        }

        Ok(())
    }

    pub(super) fn on_post_attack(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.scenarios.contains(DispatchScenario::AttackEnd) {
            self.dispatch_packets(Some(env))?;
        }

        Ok(())
    }

    pub(super) fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        if self.state.flushing {
            return Ok(());
        }

        let Some(player) = Minecraft::get(env)?.player(env)? else {
            self.dispatch_packets(None)?;
            return Ok(());
        };

        if player.ticks_existed(env)? < 50 || !player.is_alive(env)? {
            self.dispatch_packets(None)?;
            return Ok(());
        }

        if self.state.last_lag_back > 0 {
            self.dispatch_packets(None)?;
            return Ok(());
        }

        if self.scenarios.contains(DispatchScenario::LagBack)
            && event.kind == InboundPacketKind::Setback
            && self.state.blinking
        {
            self.state.last_lag_back = 20;
            self.dispatch_packets(None)?;
            return Ok(());
        }

        if !self.state.blinking
            && let InboundPacketKind::Velocity { entity } = event.kind
            && entity == player.id(env)?
        {
            let on_ground = player.on_ground(env)?;

            if on_ground && self.scenarios.contains(DispatchScenario::Ground) {
                self.state.ground_tick_check = 0;
            }

            self.state.started = Some(Instant::now());
            self.state.blinking = true;

            if self.actions.contains(DelayAction::AttackReduce) {
                self.state.pending_attack_reduce = true;
            }
        }

        if self.state.blinking {
            if matches!(
                event.kind,
                InboundPacketKind::Movement { .. } | InboundPacketKind::Removal { .. }
            ) {
                return Ok(());
            }

            lag::hold_inbound(Delayer::Velocity, event);
        }

        Ok(())
    }

    pub(super) fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        AWAITING_SPRINT_RESET.store(false, Ordering::SeqCst);
        set_movement_input_override(MovementInputOverride::default());

        self.state.ground_tick_check = 0;
        self.state.last_lag_back = 0;
        self.state.pending_attack_reduce = false;

        self.dispatch_packets(Some(env))
    }

    fn dispatch_packets(&mut self, env: Option<&mut Env>) -> Result<(), SdkError> {
        if self.state.flushing {
            return Ok(());
        }

        self.state.flushing = true;
        self.state.blinking = false;
        self.state.started = None;

        lag::release(Direction::Inbound, Delayer::Velocity);

        let result = if let Some(env) = env {
            lag::drain_now(env)
        } else {
            Ok(())
        };

        self.state.flushing = false;

        result
    }
}

fn find_furthest_player(
    env: &mut Env,
    player: &LocalPlayer,
    level: &Level,
) -> Result<Option<Entity>, SdkError> {
    let origin = player.position(env)?;
    let mut best: Option<(Entity, f64)> = None;

    for candidate in level.players(env)? {
        if candidate.is_same(env, player)? || !candidate.is_alive(env)? {
            continue;
        }

        let distance = origin.distance(candidate.position(env)?);

        if best
            .as_ref()
            .is_none_or(|(_, furthest)| distance > *furthest)
        {
            best = Some((candidate, distance));
        }
    }

    Ok(best.map(|(entity, _)| entity))
}
