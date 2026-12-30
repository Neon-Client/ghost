use jni::Env;
use neon_sdk::{
    InboundPacketKind, Minecraft, OutboundPacketKind, ReceivePacket, SdkError, SendPacket, Vec3,
    set_ignore_horizontal_velocity,
};

use crate::{
    feature::{Listed, Number, Unit},
    settings,
};

pub(super) struct NormalMode {
    x_velocity: Number<i32>,
    y_velocity: Number<i32>,
    velocity_tick: Number<i32>,
    state: State,
}

struct State {
    flying_tick: i32,
    took_knockback: bool,
}

impl NormalMode {
    pub(super) fn new() -> Self {
        Self {
            x_velocity: Number::new("x_velocity", "X velocity", 0..=100, 0).unit(Unit::Percentage),
            y_velocity: Number::new("y_velocity", "Y velocity", 0..=100, 0).unit(Unit::Percentage),
            velocity_tick: Number::new("velocity_tick", "Velocity tick", 0..=7, 0)
                .unit(Unit::Ticks),
            state: State {
                flying_tick: 0,
                took_knockback: false,
            },
        }
    }

    pub(super) fn settings(&self, active: bool) -> Vec<Listed<'_>> {
        settings![
            self.x_velocity => active,
            self.y_velocity => active,
            self.velocity_tick => active,
        ]
    }

    pub(super) fn on_send_packet(
        &mut self,
        env: &mut Env,
        event: &mut SendPacket,
    ) -> Result<(), SdkError> {
        if !matches!(event.kind, OutboundPacketKind::PlayerMove { .. }) {
            return Ok(());
        }

        let Some(player) = Minecraft::get(env)?.player(env)? else {
            return Ok(());
        };

        let velocity_tick = self.velocity_tick.get();

        self.state.flying_tick += 1;

        let should_apply = if velocity_tick != 0
            && self.state.flying_tick == velocity_tick
            && self.state.took_knockback
        {
            self.state.took_knockback = false;
            true
        } else {
            false
        };

        if should_apply {
            let current = player.velocity(env)?;
            let x = f64::from(self.x_velocity.get()) / 100.0;
            let y = f64::from(self.y_velocity.get()) / 100.0;

            player.set_velocity(
                env,
                Vec3 {
                    x: current.x * x,
                    y: current.y * y,
                    z: current.z * x,
                },
            )?;
        }

        Ok(())
    }

    pub(super) fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        let is_entity_velocity = match event.kind {
            InboundPacketKind::Velocity { entity } => {
                let Some(player) = Minecraft::get(env)?.player(env)? else {
                    return Ok(());
                };

                if entity != player.id(env)? {
                    return Ok(());
                }

                true
            }

            InboundPacketKind::Explosion => {
                if Minecraft::get(env)?.player(env)?.is_none() {
                    return Ok(());
                }

                let Some(packet) = event.packet() else {
                    return Ok(());
                };

                let Some(velocity) = packet.velocity(env)? else {
                    return Ok(());
                };

                if velocity.length_squared() <= 0.0 {
                    return Ok(());
                }

                false
            }

            _ => return Ok(()),
        };

        self.apply_velocity(env, event, is_entity_velocity)
    }

    fn apply_velocity(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
        is_entity_velocity: bool,
    ) -> Result<(), SdkError> {
        self.state.flying_tick = 0;
        self.state.took_knockback = true;

        if self.velocity_tick.get() != 0 {
            return Ok(());
        }

        let x = f64::from(self.x_velocity.get()) / 100.0;
        let y = f64::from(self.y_velocity.get()) / 100.0;

        if x == 0.0 && y == 0.0 {
            let _ = event.hold();

            return Ok(());
        }

        if x == 0.0 && is_entity_velocity {
            set_ignore_horizontal_velocity(true);
        }

        if let Some(packet) = event.packet() {
            packet.scale_velocity(env, x, y)?;
        }

        Ok(())
    }

    pub(super) fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.state.flying_tick = 0;
        self.state.took_knockback = false;
        set_ignore_horizontal_velocity(false);

        Ok(())
    }
}
