use std::{
    collections::{BTreeMap, btree_map::Entry},
    time::Duration,
};

use jni::Env;
use neon_sdk::{
    Entity, EntityType, InboundPacketKind, Level, LocalPlayer, Minecraft, Packet, ReceivePacket,
    SdkError, Vec3,
};
use neon_ui::Color;

use super::tracked::Tracked;
use crate::{
    feature::{
        self, Category, ColorPicker, Feature, Listed, Metadata, Number, NumberRange, Toggle, Unit,
        WorldFrame,
    },
    game::lag::{self, Delayer, Direction},
    render::Scene,
    settings,
};

pub struct BackTrackFeature {
    delay: Number<f64>,
    delay_increment: Number<f64>,
    activation_range: NumberRange<f64>,
    only_on_hurt_time: Toggle,
    hurt_time_ticks: Number<i32>,
    choke: Toggle,
    only_when_moving: Toggle,
    release_on_velocity: Toggle,
    show_box: Toggle,
    box_color: ColorPicker,
    state: State,
}

struct State {
    tracked: BTreeMap<i32, Tracked>,
    world: Option<World>,
    target: Option<Entity>,
    running: bool,
    release_pending: bool,
    velocity_released: bool,
    world_ticks: u32,
    delay: f64,
}

struct World {
    level: Level,
    player: LocalPlayer,
    player_id: i32,
}

impl BackTrackFeature {
    pub fn new() -> Self {
        Self {
            delay: Number::new("delay", "Delay", 60.0..=6000.0, 250.0).unit(Unit::Milliseconds),
            delay_increment: Number::new("delay_increment", "Delay increment", 0.0..=1000.0, 0.0)
                .unit(Unit::Milliseconds),
            activation_range: NumberRange::new(
                "activation_range",
                "Activation range",
                0.0..=15.0,
                [2.0, 6.0],
            ),
            only_on_hurt_time: Toggle::new("only_on_hurt_time", "Only on hurt time", false),
            hurt_time_ticks: Number::new("hurt_time_ticks", "Hurt time ticks", 0..=9, 0)
                .unit(Unit::Ticks),
            choke: Toggle::new("choke", "Choke", false),
            only_when_moving: Toggle::new("only_when_moving", "Only when moving", false),
            release_on_velocity: Toggle::new("release_on_velocity", "Release on velocity", false),
            show_box: Toggle::new("show_box", "Show box", true),
            box_color: ColorPicker::new("box_color", "Box color", Color::WHITE),
            state: State {
                tracked: BTreeMap::new(),
                world: None,
                target: None,
                running: false,
                release_pending: false,
                velocity_released: false,
                world_ticks: 0,
                delay: 0.0,
            },
        }
    }

    fn real_position(&self, id: i32) -> Option<Vec3> {
        self.state
            .tracked
            .get(&id)
            .filter(|_| self.state.running)
            .map(|tracked| tracked.position)
    }

    fn conditions(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        target: &mut Option<Entity>,
        tracked: &BTreeMap<i32, Tracked>,
    ) -> Result<bool, SdkError> {
        if self.only_when_moving.get() && !player.is_moving(env)? {
            return Ok(false);
        }

        if let Some(pointed) = minecraft.crosshair_entity(env)?
            && pointed.is_alive(env)?
        {
            *target = Some(pointed);
        }

        let Some(entity) = target.as_ref() else {
            return Ok(false);
        };

        if !is_valid_target(env, player, entity)? {
            *target = None;

            return Ok(false);
        }

        if self.only_on_hurt_time.get() && entity.entity_type(env)? == EntityType::Player {
            let hurt_time = entity.hurt_time(env)?;
            let elapsed = hurt_time.duration - hurt_time.remaining;

            if hurt_time.remaining == 0 || elapsed < self.hurt_time_ticks.get() {
                return Ok(false);
            }
        }

        let origin = player.position(env)?;
        let mut distance = origin.distance(entity.position(env)?);

        if let Some(tracked) = tracked.get(&entity.id(env)?) {
            let fake = origin.distance(tracked.position);

            if fake < distance && distance - fake >= 0.08 {
                return Ok(false);
            }

            distance = fake;
        }

        Ok(self.activation_range.get().contains(&distance))
    }
}

impl State {
    fn release_all(&mut self) {
        self.release_pending = false;
        self.tracked.clear();

        lag::release(Direction::Inbound, Delayer::Backtrack);
    }

    fn reset(&mut self) {
        self.running = false;
        self.target = None;

        self.release_all();
    }

    fn release_due(&self) {
        lag::release_older(
            Direction::Inbound,
            Delayer::Backtrack,
            Duration::from_secs_f64(self.delay / 1000.0),
        );
    }
}

impl Feature for BackTrackFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "back_track",
            name: "Back Track",
            category: Category::Combat,
            description: "Delays inbound packets to hit targets at previous positions",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.delay,
            self.delay_increment,
            self.activation_range,
            self.only_on_hurt_time,
            self.hurt_time_ticks => self.only_on_hurt_time.get(),
            self.choke,
            self.only_when_moving,
            self.release_on_velocity,
            self.show_box,
            self.box_color => self.show_box.get(),
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let (Some(player), Some(level)) = (minecraft.player(env)?, minecraft.level(env)?) else {
            leave(&mut self.state);

            return Ok(());
        };

        if minecraft.is_local_server(env)? {
            leave(&mut self.state);

            return Ok(());
        }

        let same_world = match &self.state.world {
            Some(world) => {
                world.level.is_same(env, &level)? && world.player.is_same(env, &player)?
            }

            None => false,
        };

        if !same_world {
            self.state.world = Some(World {
                player_id: player.id(env)?,
                level,
                player,
            });
            self.state.world_ticks = 0;
            self.state.running = false;
        }

        if !same_world || self.state.release_pending {
            self.state.tracked.clear();
        }

        for tracked in self.state.tracked.values_mut() {
            tracked.advance();
        }

        if self.state.world.is_none() {
            return Ok(());
        }

        let holding = lag::is_holding(Direction::Inbound, Delayer::Backtrack);
        let warmed_up = self.state.world_ticks >= 20;
        let mut target = self.state.target.take();

        let running = warmed_up
            && self.conditions(
                env,
                &minecraft,
                &self.state.world.as_ref().unwrap().player,
                &mut target,
                &self.state.tracked,
            )?;

        self.state.target = target;

        let dispatching = !running
            || !self.choke.get()
            || self.state.world.as_ref().unwrap().player.is_moving(env)?;

        let was_running = self.state.running;

        self.state.running = running;

        if !same_world
            || self.state.release_pending
            || !warmed_up
            || (!running && (holding || was_running))
        {
            if !warmed_up {
                self.state.target = None;
            }

            self.state.release_all();
        } else if running && dispatching {
            self.state.release_due();
        }

        let delay = self.delay.get();
        let increment = self.delay_increment.get();

        self.state.delay = if increment == 0.0 {
            delay
        } else if self.state.running {
            (self.state.delay + increment).min(delay)
        } else {
            0.0
        };
        self.state.world_ticks += 1;
        self.state.velocity_released = false;

        Ok(())
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        leave(&mut self.state);

        Ok(())
    }

    fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        let player_id = self.state.world.as_ref().map(|world| world.player_id);

        let releases = match event.kind {
            InboundPacketKind::Join => {
                self.state.world_ticks = 0;
                true
            }

            InboundPacketKind::Setback => true,

            InboundPacketKind::Velocity { entity } => {
                self.release_on_velocity.get() && Some(entity) == player_id
            }

            _ => false,
        };

        if releases {
            if !matches!(event.kind, InboundPacketKind::Velocity { .. }) {
                self.state.running = false;
                self.state.target = None;
            }

            self.state.release_pending = true;
            self.state.velocity_released |=
                matches!(event.kind, InboundPacketKind::Velocity { .. });

            lag::release(Direction::Inbound, Delayer::Backtrack);

            return Ok(());
        }

        if event.kind == InboundPacketKind::Passive
            || !self.state.running
            || self.state.velocity_released
        {
            return Ok(());
        }

        if let Some(packet) = event.packet() {
            track(env, &mut self.state, packet, &event.kind)?;
        }

        lag::hold_inbound(Delayer::Backtrack, event);

        Ok(())
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        if !self.show_box.get() || !self.state.running {
            return Ok(());
        }

        let color = self.box_color.get();
        let partial_tick = f64::from(frame.camera.partial_tick);

        for (&id, tracked) in &self.state.tracked {
            let Some(entity) = frame.level.entity(env, id)? else {
                continue;
            };

            if entity.position(env)?.distance(tracked.position) == 0.0
                || entity.is_spectator(env)?
                || entity.is_invisible(env)?
            {
                continue;
            }

            let feet = tracked.previous.lerp(tracked.rendered, partial_tick);
            let size = entity.size(env)?;
            let half = f64::from(size.width) / 2.0;

            scene
                .cuboid(
                    [feet.x - half, feet.y, feet.z - half],
                    [
                        feet.x + half,
                        feet.y + f64::from(size.height),
                        feet.z + half,
                    ],
                )
                .color(color)
                .draw();
        }

        Ok(())
    }
}

pub fn target_position(env: &mut Env, target: &Entity) -> Result<Vec3, SdkError> {
    let id = target.id(env)?;

    if let Some(position) =
        feature::with_enabled::<BackTrackFeature, _>(|backtrack| backtrack.real_position(id))
            .flatten()
    {
        return Ok(position);
    }

    target.server_position(env)
}

fn is_valid_target(env: &mut Env, player: &LocalPlayer, target: &Entity) -> Result<bool, SdkError> {
    Ok(target.is_valid_target(env, player)? && !super::anti_bot::is_bot(env, target)?)
}

fn track(
    env: &mut Env,
    state: &mut State,
    packet: &Packet,
    kind: &InboundPacketKind,
) -> Result<(), SdkError> {
    let entity = match kind {
        InboundPacketKind::Movement { entity, .. } => *entity,

        InboundPacketKind::Removal { entities } => {
            for entity in entities {
                state.tracked.remove(entity);
            }

            return Ok(());
        }

        _ => return Ok(()),
    };

    let Some(world) = &state.world else {
        return Ok(());
    };

    if entity == world.player_id {
        return Ok(());
    }

    let tracked = match state.tracked.entry(entity) {
        Entry::Occupied(tracked) => tracked.into_mut(),

        Entry::Vacant(vacant) => {
            let Some(found) = world.level.entity(env, entity)? else {
                return Ok(());
            };

            if !found.is_living(env)? {
                return Ok(());
            }

            vacant.insert(Tracked::new(found.server_position(env)?))
        }
    };

    if let Some(position) = packet.position(env, tracked.position)? {
        tracked.move_to(position, 3);
    }

    Ok(())
}

fn leave(state: &mut State) {
    state.world = None;
    state.world_ticks = 0;

    state.reset();
}
