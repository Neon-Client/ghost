use std::collections::{BTreeMap, BTreeSet, VecDeque};

use jni::Env;
use neon_jvm::JvmError;
use neon_sdk::{
    EntityType, InboundPacketKind, Level, LocalPlayer, Minecraft, Packet, ReceivePacket, SdkError,
    Vec3,
};
use neon_ui::Color;

use super::tracked::Tracked;
use crate::{
    feature::{Category, ColorPicker, Feature, Listed, Metadata, Toggle, WorldFrame},
    game::lag,
    render::Scene,
    settings,
};

pub struct LegacyRaytraceFeature {
    legacy_position_box: Toggle,
    legacy_position_color: ColorPicker,
    state: State,
}

struct State {
    world: Option<World>,
    positions: BTreeMap<i32, Positions>,
    active_entities: BTreeSet<i32>,
    pending_entities: BTreeSet<i32>,
    pending_movements: VecDeque<Packet>,
}

struct Positions {
    server: Vec3,
    legacy: Tracked,
}

struct World {
    level: Level,
    player: LocalPlayer,
    player_id: i32,
}

impl LegacyRaytraceFeature {
    pub fn new() -> Self {
        Self {
            legacy_position_box: Toggle::new("legacy_position_box", "Legacy position box", true),
            legacy_position_color: ColorPicker::new(
                "legacy_position_color",
                "Legacy position color",
                Color::WHITE,
            ),
            state: State {
                world: None,
                positions: BTreeMap::new(),
                active_entities: BTreeSet::new(),
                pending_entities: BTreeSet::new(),
                pending_movements: VecDeque::new(),
            },
        }
    }

    fn dispatch_movements(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.state.pending_movements.is_empty() {
            return Ok(());
        }

        let packets = self.state.take_pending();

        Minecraft::get(env)?.run_queued_packets(env)?;
        process_packets(env, packets)
    }
}

impl State {
    fn take_pending(&mut self) -> Vec<Packet> {
        let drained = self.pending_movements.drain(..).collect();

        self.pending_entities.clear();

        drained
    }
}

impl Feature for LegacyRaytraceFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "legacy_raytrace",
            name: "Legacy Raytrace",
            category: Category::Combat,
            description: "Allows attacks to land on the previous position for one movement update",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.legacy_position_box,
            self.legacy_position_color => self.legacy_position_box.get(),
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let (Some(player), Some(level)) = (minecraft.player(env)?, minecraft.level(env)?) else {
            self.state.world = None;
            self.state.positions.clear();
            self.state.active_entities.clear();

            let packets = self.state.take_pending();

            return process_packets(env, packets);
        };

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
            self.state.positions.clear();
            self.state.active_entities.clear();

            let packets = self.state.take_pending();

            if !packets.is_empty() {
                minecraft.run_queued_packets(env)?;
            }

            return process_packets(env, packets);
        }

        for positions in self.state.positions.values_mut() {
            positions.legacy.advance();
        }

        let tracked_ids: Vec<i32> = self.state.positions.keys().copied().collect();

        if tracked_ids.is_empty() {
            return Ok(());
        }

        let mut missing = Vec::new();

        for id in tracked_ids {
            if level.entity(env, id)?.is_none() {
                missing.push(id);
            }
        }

        for id in missing {
            self.state.positions.remove(&id);
            self.state.active_entities.remove(&id);
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.state.world = None;
        self.state.positions.clear();
        self.state.active_entities.clear();

        let packets = self.state.take_pending();

        if !packets.is_empty() {
            Minecraft::get(env)?.run_queued_packets(env)?;
        }

        process_packets(env, packets)
    }

    fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        if event.packet().is_none() {
            return Ok(());
        }

        match &event.kind {
            InboundPacketKind::Join => {
                self.state.positions.clear();
                self.state.active_entities.clear();

                let packets = self.state.take_pending();

                lag::process_after_dispatch(packets);

                Ok(())
            }

            InboundPacketKind::Removal { entities } => {
                for entity_id in entities {
                    self.state.positions.remove(entity_id);
                    self.state.active_entities.remove(entity_id);
                }

                Ok(())
            }

            InboundPacketKind::Movement {
                entity: entity_id, ..
            } => {
                let entity_id = *entity_id;
                let packets = {
                    let state = &mut self.state;
                    let Some(world) = &state.world else {
                        return Ok(());
                    };

                    if entity_id == world.player_id {
                        return Ok(());
                    }

                    let Some(entity) = world.level.entity(env, entity_id)? else {
                        return Ok(());
                    };

                    if !entity.is_living(env)?
                        || entity.is_same(env, &world.player)?
                        || entity.is_local_authoritative(env)?
                    {
                        return Ok(());
                    }

                    let current = match state.positions.get(&entity_id) {
                        Some(positions) => positions.server,
                        None => entity.server_position(env)?,
                    };

                    let Some(packet) = event.packet() else {
                        return Ok(());
                    };

                    let Some(next_position) = packet.position(env, current)? else {
                        return Ok(());
                    };

                    let player_position = world.player.position(env)?;
                    let previous_distance = current.distance_squared(player_position);
                    let next_distance = next_position.distance_squared(player_position);

                    let positions = state
                        .positions
                        .entry(entity_id)
                        .or_insert_with(|| Positions {
                            server: current,
                            legacy: Tracked::new(current),
                        });

                    positions.server = next_position;
                    positions.legacy.move_to(current, 1);

                    if next_distance > previous_distance {
                        let flushed = if state.pending_entities.contains(&entity_id) {
                            state.take_pending()
                        } else {
                            Vec::new()
                        };

                        if !lag::has_inbound()
                            && let Some(packet) = event.hold()
                        {
                            state.pending_movements.push_back(packet);
                            state.pending_entities.insert(entity_id);
                            state.active_entities.insert(entity_id);
                        } else {
                            state.active_entities.remove(&entity_id);
                        }

                        flushed
                    } else {
                        state.active_entities.remove(&entity_id);

                        state.take_pending()
                    }
                };

                lag::process_after_dispatch(packets);

                Ok(())
            }

            _ => Ok(()),
        }
    }

    fn on_legacy_raytrace(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.dispatch_movements(env)
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        if !self.legacy_position_box.get() {
            return Ok(());
        }

        let color = self.legacy_position_color.get();
        let partial_tick = f64::from(frame.camera.partial_tick);

        for id in &self.state.active_entities {
            let Some(Positions { legacy, .. }) = self.state.positions.get(id) else {
                continue;
            };
            let Some(entity) = frame.level.entity(env, *id)? else {
                continue;
            };

            if entity.entity_type(env)? != EntityType::Player
                || entity.is_same(env, &frame.local)?
                || entity.is_spectator(env)?
                || entity.position(env)?.distance_squared(legacy.position) < 1.0E-8
            {
                continue;
            }

            let feet = legacy.previous.lerp(legacy.rendered, partial_tick);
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
                .fill_alpha(50)
                .draw();
        }

        Ok(())
    }
}

fn process_packets(env: &mut Env, packets: Vec<Packet>) -> Result<(), SdkError> {
    for packet in packets {
        if let Err(error) = packet.process(env) {
            if let Some(java_err) = lag::take_java_exception(env) {
                if !lag::is_thread_exit_exception(&java_err) {
                    log::debug!("Legacy raytrace skipped movement packet: {java_err}");
                }
            } else if matches!(
                error,
                SdkError::Jvm(JvmError::Jni(jni::errors::Error::JavaException))
            ) {
                env.exception_clear();
                log::warn!("Legacy raytrace movement packet threw JavaException on main thread");
            } else {
                return Err(error);
            }
        }
    }

    Ok(())
}
