use std::time::Duration;

use jni::Env;
use neon_sdk::{
    Aabb, AttackEntity, Entity, LocalPlayer, Minecraft, OutboundPacketKind, SdkError, SendPacket,
    Vec3,
};
use neon_ui::Color;

use crate::{
    feature::{
        Category, ColorPicker, Feature, Listed, Metadata, Number, NumberRange, Toggle, Unit,
        WorldFrame,
        combat::{backtrack::target_position, tick_base::is_tick_shifting},
    },
    game::lag::{self, Delayer, Direction},
    render::Scene,
    settings,
};

pub struct LagRangeFeature {
    delay: Number<i32>,
    range: NumberRange<f64>,
    flush_sprint_reset: Toggle,
    show_real_position: Toggle,
    position_color: ColorPicker,
    state: State,
}

struct State {
    target: Option<Vec3>,
    trail: Option<[Vec3; 2]>,
    approaching: bool,
    released: bool,
    sprinting: bool,
}

impl LagRangeFeature {
    pub fn new() -> Self {
        Self {
            delay: Number::new("delay", "Delay", 50..=1000, 200).unit(Unit::Milliseconds),
            range: NumberRange::new("range", "Range", 0.0..=20.0, [10.0, 15.0]),
            flush_sprint_reset: Toggle::new("flush_sprint_reset", "Flush on sprint reset", true),
            show_real_position: Toggle::new("show_real_position", "Show real position", true),
            position_color: ColorPicker::new("position_color", "Position color", Color::WHITE),
            state: State {
                target: None,
                trail: None,
                approaching: false,
                released: false,
                sprinting: false,
            },
        }
    }

    fn delay(&self) -> Duration {
        Duration::from_millis(self.delay.get() as u64)
    }

    fn find_target(&self, env: &mut Env, player: &LocalPlayer) -> Result<Option<Vec3>, SdkError> {
        let Some(level) = Minecraft::get(env)?.level(env)? else {
            return Ok(None);
        };

        let origin = player.position(env)?;
        let range = self.range.sample();
        let mut nearest = None;

        for candidate in level.players(env)? {
            if !is_valid_target(env, player, &candidate)? {
                continue;
            }

            let position = target_position(env, &candidate)?;
            let distance = position.distance_squared(origin);

            if distance <= range * range && nearest.is_none_or(|(_, nearest)| distance < nearest) {
                nearest = Some((position, distance));
            }
        }

        Ok(nearest.map(|(position, _)| position))
    }
}

impl State {
    fn reset(&mut self) {
        self.target = None;
        self.trail = None;
        self.approaching = false;
        self.released = false;

        lag::release(Direction::Outbound, Delayer::LagRange);
    }
}

impl Feature for LagRangeFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "lag_range",
            name: "Lag Range",
            category: Category::Combat,
            description: "Delays outbound packets when approaching targets",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.delay,
            self.range,
            self.flush_sprint_reset,
            self.show_real_position,
            self.position_color => self.show_real_position.get(),
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.state.reset();

            return Ok(());
        };

        let sprinting = player.is_sprinting(env)?;
        let sprint_reset = self.state.sprinting && !sprinting && self.flush_sprint_reset.get();

        self.state.sprinting = sprinting;

        let target = if is_tick_shifting() || !player.is_alive(env)? {
            None
        } else {
            self.find_target(env, &player)?
        };

        let Some(target) = target else {
            self.state.reset();

            return Ok(());
        };

        let holding = lag::is_holding(Direction::Outbound, Delayer::LagRange);

        self.state.target = Some(target);
        self.state.trail = match (holding, lag::sent_position()) {
            (true, Some(server)) => {
                Some([self.state.trail.map_or(server, |[_, last]| last), server])
            }

            _ => None,
        };

        if sprint_reset {
            self.state.released = true;

            lag::release(Direction::Outbound, Delayer::LagRange);
        } else {
            lag::release_older(Direction::Outbound, Delayer::LagRange, self.delay());
        }

        Ok(())
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.state.sprinting = false;
        self.state.reset();

        Ok(())
    }

    fn on_frame(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        lag::release_older(Direction::Outbound, Delayer::LagRange, self.delay());

        Ok(())
    }

    fn on_send_packet(&mut self, _env: &mut Env, event: &mut SendPacket) -> Result<(), SdkError> {
        if let (
            OutboundPacketKind::PlayerMove {
                position: Some(position),
            },
            Some(target),
        ) = (event.kind, self.state.target)
        {
            self.state.approaching = lag::sent_position().is_some_and(|server| {
                target.distance_squared(position) < target.distance_squared(server)
            });
        }

        lag::release_older(Direction::Outbound, Delayer::LagRange, self.delay());

        if self.state.target.is_some() && self.state.approaching && !self.state.released {
            lag::hold_outbound(Delayer::LagRange, event);

            return Ok(());
        }

        lag::release(Direction::Outbound, Delayer::LagRange);

        if matches!(
            event.kind,
            OutboundPacketKind::PlayerMove { position: Some(_) }
        ) {
            self.state.released = false;
        }

        Ok(())
    }

    fn on_attack(&mut self, env: &mut Env, event: &mut AttackEntity) -> Result<(), SdkError> {
        if !lag::is_holding(Direction::Outbound, Delayer::LagRange)
            || event.target.hurt_time(env)?.remaining >= 5
        {
            return Ok(());
        }

        self.state.released = true;

        lag::release(Direction::Outbound, Delayer::LagRange);

        Ok(())
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        let Some([previous, current]) = self.state.trail else {
            return Ok(());
        };

        let position = previous.lerp(current, f64::from(frame.camera.partial_tick));

        if !self.show_real_position.get()
            || (!frame.camera.third_person
                && frame.local.position(env)?.distance_squared(position) <= 1.0)
        {
            return Ok(());
        }

        let bounds = Aabb::around(position, frame.local.size(env)?);

        scene
            .cuboid(
                [bounds.min.x, bounds.min.y, bounds.min.z],
                [bounds.max.x, bounds.max.y, bounds.max.z],
            )
            .color(self.position_color.get())
            .draw();

        Ok(())
    }
}

fn is_valid_target(env: &mut Env, player: &LocalPlayer, target: &Entity) -> Result<bool, SdkError> {
    Ok(!target.is_same(env, player)?
        && target.is_alive(env)?
        && !target.is_spectator(env)?
        && !super::anti_bot::is_bot(env, target)?)
}
