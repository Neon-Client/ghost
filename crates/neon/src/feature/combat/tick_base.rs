use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{
    Aabb, AdvanceTimer, AttackEntity, Chat, Entity, GameTick, InboundPacketKind, Interpolation,
    Level, LocalPlayer, Minecraft, MouseButton, ReceivePacket, SdkError, Vec3, backend,
};

use crate::{
    feature::{
        self, Category, Choice, Feature, Listed, Metadata, Number, Options, Toggle, Unit,
        combat::reach::entity_reach,
    },
    game::simulation::PlayerSimulation,
    options, settings,
};

const MAX_TARGET_STEP: f64 = 4.0;

options! {
    enum Mode {
        Future = "Future",
        Past = "Past",
    }
}

pub struct TickBaseFeature {
    mode: Choice<Mode>,
    max_ticks: Number<i32>,
    cooldown_ticks: Number<i32>,
    debug: Toggle,
    interrupted: bool,
    state: State,
}

struct State {
    context: Option<Context>,
    cycle: Option<Cycle>,
    timer: Timer,
    cooldown: u32,
}

enum Timer {
    Running,
    Frozen {
        until: Instant,
        partial_tick: Option<f32>,
        burst: u32,
    },
    Burst {
        pending: u32,
    },
}

struct Context {
    level: Level,
    player: LocalPlayer,
    player_id: i32,
}

struct Game {
    minecraft: Minecraft,
    level: Level,
    player: LocalPlayer,
}

struct Cycle {
    target: Entity,
    mode: Mode,
    limit: usize,
    executed: usize,
    granted: u32,
    cancelled: u32,
    frozen: u32,
    attacked: bool,
    finished: bool,
    attack_distance: f64,
    final_distance: f64,
    final_reach: f64,
    result: Option<&'static str>,
}

struct TargetMotion {
    boxes: Vec<Aabb>,
    destination: Aabb,
    remote: bool,
}

impl TickBaseFeature {
    pub fn new() -> Self {
        Self {
            mode: Choice::new("mode", "Mode", Mode::Future),
            max_ticks: Number::new("max_ticks", "Max ticks", 1..=20, 4).unit(Unit::Ticks),
            cooldown_ticks: Number::new("cooldown_ticks", "Tick cooldown", 0..=20, 10)
                .unit(Unit::Ticks),
            debug: Toggle::new("debug", "Debug", false),
            interrupted: false,
            state: State {
                context: None,
                cycle: None,
                timer: Timer::Running,
                cooldown: 0,
            },
        }
    }

    fn is_shifting(&self) -> bool {
        self.state.cycle.is_some() || !matches!(self.state.timer, Timer::Running)
    }

    fn max_ticks(&self) -> usize {
        self.max_ticks.get() as usize
    }

    fn game(&self, env: &mut Env) -> Result<Option<Game>, SdkError> {
        let (Some(game), Some(context)) = (Game::current(env)?, &self.state.context) else {
            return Ok(None);
        };

        let same = context.level.is_same(env, &game.level)?
            && context.player.is_same(env, &game.player)?
            && game.player.is_alive(env)?;

        Ok(same.then_some(game))
    }

    fn reset(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.state.cycle = None;
        self.state.timer = Timer::Running;
        self.state.cooldown = 0;
        self.interrupted = false;

        self.state.context = match Game::current(env)? {
            Some(game) => Some(Context {
                player_id: game.player.id(env)?,
                level: game.level,
                player: game.player,
            }),
            None => None,
        };

        Ok(())
    }

    fn is_interrupted(&self, env: &mut Env, game: &Game) -> Result<bool, SdkError> {
        Ok(self.interrupted || !game.minecraft.has_focus(env)?)
    }

    fn plan(&mut self, env: &mut Env, game: &Game) -> Result<(), SdkError> {
        if self.is_interrupted(env, game)? {
            self.interrupted = false;
            return Ok(());
        }

        if self.state.cooldown > 0 {
            self.state.cooldown -= 1;
            return Ok(());
        }

        if !game.minecraft.is_button_held(env, MouseButton::Left)? {
            return Ok(());
        }

        let reach = entity_reach();

        let Some(target) = self.find_target(env, game, reach)? else {
            return Ok(());
        };

        if self.in_attack_range(env, game, &target, reach)? {
            return Ok(());
        }

        let predicted =
            self.predict_shift_ticks(env, game, &target, reach, self.max_ticks(), false)?;

        if predicted <= 1 {
            return Ok(());
        }

        let mode = self.mode.get();
        let extra = predicted as u32 - 1;
        let mut cycle = Cycle::new(target, mode, predicted);

        cycle.final_reach = reach;
        self.state.timer = match mode {
            Mode::Future => Timer::Burst { pending: extra },

            Mode::Past => {
                cycle.frozen = extra;

                Timer::Frozen {
                    until: Instant::now() + Duration::from_millis(50) * extra,
                    partial_tick: None,
                    burst: extra,
                }
            }
        };
        self.state.cycle = Some(cycle);

        Ok(())
    }

    fn burst_tick(
        &mut self,
        env: &mut Env,
        game: &Game,
        event: &mut GameTick,
    ) -> Result<(), SdkError> {
        let Some(cycle) = &self.state.cycle else {
            return Ok(());
        };

        let stop = if cycle.finished {
            None
        } else if self.aborts(env, game)? {
            Some("Interrupted")
        } else {
            let reach = entity_reach();
            let remaining = self.predict_shift_ticks(
                env,
                game,
                &cycle.target,
                reach,
                cycle.limit - cycle.executed,
                true,
            )?;

            let Some(cycle) = &mut self.state.cycle else {
                return Ok(());
            };

            cycle.final_reach = reach;

            if remaining == 0 {
                Some("Plan changed")
            } else {
                cycle.executed += 1;
                cycle.finished = remaining == 1 || cycle.executed >= cycle.limit;

                if remaining != 1 && cycle.finished {
                    cycle.result = Some("Max ticks reached");
                }

                return Ok(());
            }
        };

        let Some(cycle) = &mut self.state.cycle else {
            return Ok(());
        };

        if let Some(result) = stop {
            cycle.result.get_or_insert(result);
        }

        cycle.finished = true;
        cycle.cancelled += 1;
        event.cancel();

        Ok(())
    }

    fn complete(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let Some(mut cycle) = self.state.cycle.take() else {
            return Ok(());
        };

        if let Some(game) = self.game(env)? {
            let reach = entity_reach();

            if cycle.result.is_none() {
                cycle.result = Some(if self.in_attack_range(env, &game, &cycle.target, reach)? {
                    "Range reached"
                } else {
                    "Target moved"
                });
            }

            if let Some(eye) = eye(env, &game.player)? {
                cycle.final_distance = cycle.target.bounding_box(env)?.distance_squared(eye).sqrt();
            }
        }

        let owed = cycle.granted.saturating_sub(cycle.cancelled + cycle.frozen);

        self.state.timer = if owed > 0 {
            Timer::Frozen {
                until: Instant::now() + Duration::from_millis(50) * owed,
                partial_tick: None,
                burst: 0,
            }
        } else {
            Timer::Running
        };
        self.state.cooldown = self.cooldown_ticks.get() as u32;

        if self.debug.get() {
            print_result(env, &cycle, owed)?;
        }

        Ok(())
    }

    fn aborts(&self, env: &mut Env, game: &Game) -> Result<bool, SdkError> {
        let Some(cycle) = &self.state.cycle else {
            return Ok(true);
        };

        if self.game(env)?.is_none()
            || self.is_interrupted(env, game)?
            || self.mode.get() != cycle.mode
            || !game.minecraft.is_button_held(env, MouseButton::Left)?
            || !is_valid_target(env, game, &cycle.target)?
            || cycle.attacked
        {
            return Ok(true);
        }

        let Some(selected) = game.minecraft.crosshair_entity(env)? else {
            return Ok(false);
        };

        Ok(is_valid_target(env, game, &selected)? && !selected.is_same(env, &cycle.target)?)
    }

    fn find_target(
        &self,
        env: &mut Env,
        game: &Game,
        reach: f64,
    ) -> Result<Option<Entity>, SdkError> {
        if let Some(selected) = game.minecraft.crosshair_entity(env)?
            && is_valid_target(env, game, &selected)?
        {
            return Ok(Some(selected));
        }

        let Some(movement) = game.player.movement(env)? else {
            return Ok(None);
        };

        let mut simulation = PlayerSimulation::new(movement, is_legacy()?);

        let eye = simulation.eye();
        let mut scan_range = reach + MAX_TARGET_STEP;

        for _ in 0..self.max_ticks() {
            simulation.step(env, &game.level, &game.player)?;
            scan_range = scan_range.max(reach + MAX_TARGET_STEP + eye.distance(simulation.eye()));
        }

        let look = game.player.rotation(env)?.look_vector();
        let mut best: Option<(Entity, f64)> = None;

        for candidate in game.level.players(env)? {
            if !is_valid_target(env, game, &candidate)? {
                continue;
            }

            let bounds = candidate.bounding_box(env)?;

            if bounds.distance_squared(eye) > scan_range * scan_range {
                continue;
            }

            let direction = bounds.center() - eye;
            let alignment = direction.dot(look) / direction.length_squared().sqrt();

            if best
                .as_ref()
                .is_none_or(|(_, best_alignment)| alignment > *best_alignment)
            {
                best = Some((candidate, alignment));
            }
        }

        Ok(best.map(|(target, _)| target))
    }

    fn target_motion(
        &self,
        env: &mut Env,
        target: &Entity,
    ) -> Result<Option<TargetMotion>, SdkError> {
        let ticks = self.max_ticks();
        let position = target.position(env)?;
        let remote_player = target.is_remote_player(env)?;

        let (movement, steps, stepped, remote) = match target.interpolation(env, ticks)? {
            Interpolation::Idle if remote_player => (Vec3::ZERO, 0, None, true),
            Interpolation::Idle => (position - target.previous_position(env)?, 0, None, false),
            Interpolation::Linear { steps, .. } if steps <= 0 => return Ok(None),
            Interpolation::Linear {
                target: destination,
                steps,
            } => (destination - position, steps, None, true),
            Interpolation::Stepped {
                target: destination,
                positions,
            } => (destination - position, 0, Some(positions), true),
            Interpolation::Unsupported => return Ok(None),
        };

        if !movement.length_squared().is_finite()
            || movement.length_squared() > MAX_TARGET_STEP * MAX_TARGET_STEP
        {
            return Ok(None);
        }

        let bounds = target.bounding_box(env)?;
        let mut boxes = vec![bounds];

        for tick in 1..=ticks {
            let progress = if !remote {
                tick as f64
            } else if steps == 0 {
                0.0
            } else {
                (tick as f64 / f64::from(steps)).min(1.0)
            };
            let offset = match &stepped {
                Some(positions) => positions[tick - 1] - position,
                None => movement.scale(progress),
            };

            if !offset.length_squared().is_finite() {
                return Ok(None);
            }

            boxes.push(bounds.offset(offset));
        }

        Ok(Some(TargetMotion {
            boxes,
            destination: bounds.offset(movement),
            remote,
        }))
    }

    fn predict_shift_ticks(
        &self,
        env: &mut Env,
        game: &Game,
        target: &Entity,
        reach: f64,
        limit: usize,
        moved: bool,
    ) -> Result<usize, SdkError> {
        let Some(motion) = self.target_motion(env, target)? else {
            return Ok(0);
        };

        if limit == 0 {
            return Ok(0);
        }

        let Some(movement) = game.player.movement(env)? else {
            return Ok(0);
        };

        let mut simulation = PlayerSimulation::new(movement, is_legacy()?);
        let mut moved = moved;

        for tick in 1..=limit {
            let eye = simulation.eye();

            simulation.step(env, &game.level, &game.player)?;

            let next_eye = simulation.eye();
            let before = motion.box_at(tick - 1);
            let next = motion.box_at(tick);
            let before_server = motion.server_box(tick - 1);
            let next_server = motion.server_box(tick);

            let target_step = next.center() - before.center();
            let server_step = next_server.center() - before_server.center();

            if (!motion.remote && collides(env, game, target, next)?)
                || !safe_approach(before, eye, next_eye - target_step)
                || !safe_approach(before_server, eye, next_eye - server_step)
            {
                return Ok(0);
            }

            let before_distance = before
                .distance_squared(eye)
                .max(before_server.distance_squared(eye));
            let next_distance = next
                .distance_squared(next_eye)
                .max(next_server.distance_squared(next_eye));

            if next_distance > reach * reach && next_distance >= before_distance - 1.0E-4 {
                return Ok(0);
            }

            moved |= eye.distance_squared(next_eye) > 1.0E-8;

            if moved
                && in_range(eye, before, before_server, reach)
                && in_range(next_eye, next, next_server, reach)
                && predicted_hit(env, game, eye, before, reach)?
                && predicted_hit(env, game, eye, before_server, reach)?
                && predicted_hit(env, game, next_eye, next, reach)?
                && predicted_hit(env, game, next_eye, next_server, reach)?
            {
                return Ok(tick);
            }
        }

        Ok(0)
    }

    fn in_attack_range(
        &self,
        env: &mut Env,
        game: &Game,
        target: &Entity,
        reach: f64,
    ) -> Result<bool, SdkError> {
        let (Some(motion), Some(eye)) = (self.target_motion(env, target)?, eye(env, &game.player)?)
        else {
            return Ok(false);
        };

        Ok(in_range(eye, motion.box_at(0), motion.server_box(0), reach))
    }
}

impl Game {
    fn current(env: &mut Env) -> Result<Option<Self>, SdkError> {
        let minecraft = Minecraft::get(env)?;

        let (Some(player), Some(level)) = (minecraft.player(env)?, minecraft.level(env)?) else {
            return Ok(None);
        };

        Ok(Some(Self {
            minecraft,
            level,
            player,
        }))
    }
}

impl Cycle {
    fn new(target: Entity, mode: Mode, limit: usize) -> Self {
        Self {
            target,
            mode,
            limit,
            executed: 1,
            granted: 0,
            cancelled: 0,
            frozen: 0,
            attacked: false,
            finished: false,
            attack_distance: f64::NAN,
            final_distance: f64::NAN,
            final_reach: 0.0,
            result: None,
        }
    }
}

impl TargetMotion {
    fn box_at(&self, ticks: usize) -> Aabb {
        self.boxes[ticks.min(self.boxes.len() - 1)]
    }

    fn server_box(&self, ticks: usize) -> Aabb {
        if self.remote {
            self.destination
        } else {
            self.box_at(ticks)
        }
    }
}

impl Feature for TickBaseFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "tick_base",
            name: "Tick Base",
            category: Category::Combat,
            description: "Abuses game tick to gain advantage in a fight",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.mode, self.max_ticks, self.cooldown_ticks, self.debug]
    }

    fn on_pre_tick(&mut self, env: &mut Env, event: &mut GameTick) -> Result<(), SdkError> {
        let Some(game) = self.game(env)? else {
            return self.reset(env);
        };

        if event.is_cancelled() {
            return Ok(());
        }

        if self.state.cycle.is_some() {
            return self.burst_tick(env, &game, event);
        }

        if !matches!(self.state.timer, Timer::Running) {
            return Ok(());
        }

        self.plan(env, &game)
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.state.context = None;
        self.state.cycle = None;
        self.state.timer = Timer::Running;
        self.state.cooldown = 0;
        self.interrupted = false;

        Ok(())
    }

    fn on_receive_packet(
        &mut self,
        _env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        let interrupts = match event.kind {
            InboundPacketKind::Setback => true,
            InboundPacketKind::Velocity { entity } => self
                .state
                .context
                .as_ref()
                .is_some_and(|context| context.player_id == entity),
            _ => false,
        };

        if interrupts {
            self.interrupted = true;
        }

        Ok(())
    }

    fn on_attack(&mut self, env: &mut Env, event: &mut AttackEntity) -> Result<(), SdkError> {
        if self.state.cycle.is_none() {
            return Ok(());
        }

        let Some(game) = Game::current(env)? else {
            event.cancel();
            return Ok(());
        };

        let aborted = self.aborts(env, &game)?;

        let Some(cycle) = &self.state.cycle else {
            return Ok(());
        };

        if aborted
            || !event.target.is_same(env, &cycle.target)?
            || !self.in_attack_range(env, &game, &cycle.target, entity_reach())?
        {
            event.cancel();
            return Ok(());
        }

        let Some(cycle) = &mut self.state.cycle else {
            return Ok(());
        };

        if let Some(eye) = eye(env, &game.player)? {
            cycle.attack_distance = cycle.target.bounding_box(env)?.distance_squared(eye).sqrt();
        }

        cycle.attacked = true;
        cycle.finished = true;
        cycle.result = Some("Attack sent");

        Ok(())
    }

    fn on_advance_timer(
        &mut self,
        env: &mut Env,
        event: &mut AdvanceTimer,
    ) -> Result<(), SdkError> {
        if let Timer::Frozen {
            until,
            partial_tick,
            burst,
        } = &mut self.state.timer
        {
            event.step.ticks = 0;
            event.step.partial_tick = *partial_tick.get_or_insert(event.step.partial_tick);

            if Instant::now() < *until {
                return Ok(());
            }

            self.state.timer = match *burst {
                0 => Timer::Running,
                pending => Timer::Burst { pending },
            };
        }

        let finished = self
            .state
            .cycle
            .as_ref()
            .is_some_and(|cycle| cycle.finished || cycle.attacked);
        let exhausted = matches!(self.state.timer, Timer::Burst { pending: 0 });

        if finished || exhausted {
            return self.complete(env);
        }

        let State {
            cycle: Some(cycle),
            timer: Timer::Burst { pending },
            ..
        } = &mut self.state
        else {
            return Ok(());
        };

        let room = 10_u32.saturating_sub(event.step.ticks.max(0) as u32);
        let granted = (*pending).min(room);

        event.step.ticks += granted as i32;
        *pending -= granted;
        cycle.granted += granted;

        Ok(())
    }
}

fn is_legacy() -> Result<bool, SdkError> {
    Ok(backend()?.info().version.is_legacy())
}

fn eye(env: &mut Env, player: &LocalPlayer) -> Result<Option<Vec3>, SdkError> {
    Ok(player
        .movement(env)?
        .map(|movement| PlayerSimulation::new(movement, false).eye()))
}

fn is_valid_target(env: &mut Env, game: &Game, target: &Entity) -> Result<bool, SdkError> {
    if !target.is_valid_target(env, &game.player)? || super::anti_bot::is_bot(env, target)? {
        return Ok(false);
    }

    let id = target.id(env)?;

    let Some(loaded) = game.level.entity(env, id)? else {
        return Ok(false);
    };

    loaded.is_same(env, target)
}

fn collides(env: &mut Env, game: &Game, target: &Entity, bounds: Aabb) -> Result<bool, SdkError> {
    Ok(game
        .level
        .collisions(env, target, bounds)?
        .iter()
        .any(|obstacle| obstacle.intersects(bounds)))
}

fn in_range(eye: Vec3, bounds: Aabb, server_bounds: Aabb, reach: f64) -> bool {
    bounds.distance_squared(eye) <= reach * reach
        && server_bounds.distance_squared(eye) <= reach * reach
}

fn predicted_hit(
    env: &mut Env,
    game: &Game,
    eye: Vec3,
    bounds: Aabb,
    reach: f64,
) -> Result<bool, SdkError> {
    let center = bounds.center();
    let points = [
        bounds.closest_point(eye),
        center,
        Vec3 {
            y: bounds.max.y - 0.01,
            ..center
        },
    ];
    let area = bounds.union(Aabb { min: eye, max: eye });
    let obstacles = game.level.collisions(env, &game.player, area)?;

    Ok(points.into_iter().any(|point| {
        eye.distance(point) <= reach
            && !obstacles.iter().any(|obstacle| {
                obstacle
                    .ray_entry(eye, point)
                    .is_some_and(|entry| entry < 1.0)
            })
    }))
}

fn closest_approach_squared(bounds: Aabb, start: Vec3, end: Vec3) -> f64 {
    let mut minimum = bounds
        .distance_squared(start)
        .min(bounds.distance_squared(end));
    let mut lower = 0.0;
    let mut upper = 1.0;

    for _ in 0..32 {
        let first = lower + (upper - lower) / 3.0;
        let second = upper - (upper - lower) / 3.0;
        let first_distance = bounds.distance_squared(start.lerp(end, first));
        let second_distance = bounds.distance_squared(start.lerp(end, second));

        minimum = minimum.min(first_distance).min(second_distance);

        if first_distance <= second_distance {
            upper = second;
        } else {
            lower = first;
        }
    }

    minimum
}

fn safe_approach(bounds: Aabb, start: Vec3, end: Vec3) -> bool {
    closest_approach_squared(bounds, start, end) + 1.0E-4 >= bounds.distance_squared(end)
}

fn print_result(env: &mut Env, cycle: &Cycle, owed: u32) -> Result<(), SdkError> {
    let timing = match cycle.mode {
        Mode::Future => format!("Frozen after {owed}"),
        Mode::Past => format!("Frozen before {}", cycle.frozen),
    };
    let color = if cycle.attacked { 'a' } else { 'e' };
    let hit = if cycle.attacked {
        format!("{:.2}b", cycle.attack_distance)
    } else {
        "none".to_owned()
    };

    Chat::display(
        env,
        &format!(
            "§{color}Tick Base [{}] {} | {} ticks",
            cycle.mode.label(),
            cycle.result.unwrap_or("Max ticks reached"),
            cycle.executed
        ),
    )?;
    Chat::display(
        env,
        &format!(
            "§7Hit {hit} | End {:.2}/{:.2}b | {timing} ticks",
            cycle.final_distance, cycle.final_reach
        ),
    )
}

pub fn is_tick_shifting() -> bool {
    feature::with_enabled::<TickBaseFeature, _>(|feature| feature.is_shifting()).unwrap_or(false)
}
