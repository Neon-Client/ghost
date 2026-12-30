use std::collections::BTreeMap;

use jni::Env;
use neon_sdk::{
    Aabb, AttackEntity, Chat, EntityReach, EntityType, InboundPacketKind, Minecraft,
    OutboundPacketKind, ReceivePacket, Rotation, SdkError, SendPacket, Vec3, backend,
};

use crate::{
    feature::{Choice, Listed, Toggle},
    game::rotation,
    options, settings,
};

const LEGACY_COLLISION_BORDER: f64 = 0.1;
const SAFETY_MARGIN: f64 = 0.002;

options! {
    pub enum UncertaintyMode {
        Union = "Union",
        Sweep = "Sweep",
    }
}

pub(super) struct UncertaintyAbuseMode {
    mode: Choice<UncertaintyMode>,
    debug: Toggle,
    state: State,
}

struct TrackedTarget {
    previous_feet: Vec3,
    union_ticks: u8,
}

#[derive(Clone, Copy)]
struct ExtendedHit {
    entity_id: i32,
    distance: f64,
}

struct State {
    positionless_streak: u32,
    last_rotation: Option<Rotation>,
    previous_rotation: Option<Rotation>,
    last_extended: Option<ExtendedHit>,
    targets: BTreeMap<i32, TrackedTarget>,
}

impl UncertaintyAbuseMode {
    pub(super) fn new() -> Self {
        Self {
            mode: Choice::new(
                "uncertainty_mode",
                "Uncertainty mode",
                UncertaintyMode::Union,
            ),
            debug: Toggle::new("debug", "Debug", false),
            state: State {
                positionless_streak: 0,
                last_rotation: None,
                previous_rotation: None,
                last_extended: None,
                targets: BTreeMap::new(),
            },
        }
    }

    fn is_legacy() -> bool {
        backend()
            .map(|b| b.info().version.is_legacy())
            .unwrap_or(false)
    }

    fn extra_margin(mode: UncertaintyMode, positionless_streak: u32, legacy: bool) -> f64 {
        let mut margin = match mode {
            UncertaintyMode::Union => 0.0005,
            UncertaintyMode::Sweep => 0.0001,
        };

        const LEGACY_UNCERTAIN_OFFSET: f64 = 0.03;

        match mode {
            UncertaintyMode::Union => {
                if positionless_streak >= 1 {
                    margin += if legacy {
                        LEGACY_UNCERTAIN_OFFSET
                    } else {
                        0.0002
                    };
                }
            }

            UncertaintyMode::Sweep => {
                if legacy && positionless_streak >= 2 {
                    margin += LEGACY_UNCERTAIN_OFFSET;
                }
            }
        }

        (margin - SAFETY_MARGIN).max(0.0)
    }

    pub(super) fn settings(&self, active: bool) -> Vec<Listed<'_>> {
        settings![self.mode => active, self.debug => active]
    }

    pub(super) fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let (Some(player), Some(level)) = (minecraft.player(env)?, minecraft.level(env)?) else {
            self.state.positionless_streak = 0;
            self.state.last_rotation = None;
            self.state.previous_rotation = None;
            self.state.last_extended = None;
            self.state.targets.clear();
            return Ok(());
        };

        let current_rot = rotation::current().unwrap_or(player.rotation(env)?);

        self.state.previous_rotation = self.state.last_rotation.replace(current_rot);
        self.state.targets.retain(|_, target| {
            target.union_ticks = target.union_ticks.saturating_sub(1);
            target.union_ticks > 0
        });

        let tracked_ids: Vec<i32> = self.state.targets.keys().copied().collect();

        if !tracked_ids.is_empty() {
            let mut missing = Vec::new();

            for id in tracked_ids {
                if level.entity(env, id)?.is_none() {
                    missing.push(id);
                }
            }

            for id in missing {
                self.state.targets.remove(&id);
            }
        }

        Ok(())
    }

    pub(super) fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.state.positionless_streak = 0;
        self.state.last_rotation = None;
        self.state.previous_rotation = None;
        self.state.last_extended = None;
        self.state.targets.clear();

        Ok(())
    }

    pub(super) fn on_entity_reach(
        &mut self,
        env: &mut Env,
        event: &mut EntityReach,
    ) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let (Some(player), Some(level)) = (minecraft.player(env)?, minecraft.level(env)?) else {
            return Ok(());
        };

        let mode = self.mode.get();
        let base_reach = event.distance;
        let max_reach = base_reach + 0.15;
        let legacy = Self::is_legacy();
        let collision_border = if legacy { LEGACY_COLLISION_BORDER } else { 0.0 };

        let target_snapshot: Vec<(i32, Vec3)> = self
            .state
            .targets
            .iter()
            .filter(|(_, t)| t.union_ticks > 0)
            .map(|(&id, t)| (id, t.previous_feet))
            .collect();
        let positionless_streak = self.state.positionless_streak;
        let previous_rotation = self.state.previous_rotation;

        let extra_margin = Self::extra_margin(mode, positionless_streak, legacy);
        let use_mouse_delay = mode == UncertaintyMode::Union;

        if extra_margin <= 0.0 && target_snapshot.is_empty() && !use_mouse_delay {
            self.state.last_extended = None;
            return Ok(());
        }

        let eye = player.eye_position(env)?;
        let current_rot = rotation::current().unwrap_or(player.rotation(env)?);
        let current_look = current_rot.look_vector();

        let live_end = eye + current_look.scale(max_reach);

        let mut allowed_looks = Vec::with_capacity(3);

        allowed_looks.push(current_look);

        if use_mouse_delay && let Some(prev) = previous_rotation {
            allowed_looks.push(Rotation::new(prev.yaw, current_rot.pitch).look_vector());

            if !legacy {
                allowed_looks.push(prev.look_vector());
            }
        }

        let ac_max_reach = (base_reach - SAFETY_MARGIN).max(0.0);
        let mut required_reach = base_reach;
        let mut best_extended: Option<ExtendedHit> = None;

        for candidate in level.players(env)? {
            if candidate.is_same(env, &player)?
                || !candidate.is_alive(env)?
                || candidate.is_spectator(env)?
            {
                continue;
            }

            let raw_box = candidate.bounding_box(env)?;
            let client_box = expand_aabb(raw_box, collision_border);

            let Some(live_entry) = client_box.ray_entry(eye, live_end) else {
                continue;
            };
            let live_distance = live_entry * max_reach;

            if live_distance <= required_reach {
                continue;
            }

            let id = candidate.id(env)?;
            let prev_box = if !target_snapshot.is_empty()
                && let Some(&(_, prev_feet)) = target_snapshot.iter().find(|&&(tid, _)| tid == id)
            {
                let size = candidate.size(env)?;
                Some(Aabb::around(prev_feet, size))
            } else {
                None
            };

            let total_margin = collision_border + extra_margin;
            let admitted = match (mode, prev_box) {
                (UncertaintyMode::Sweep, Some(prev)) => {
                    let start_box = expand_aabb(prev, total_margin);
                    let end_box = expand_aabb(raw_box, total_margin);

                    allowed_looks.iter().any(|&look| {
                        let end = eye + look.scale(ac_max_reach);
                        swept_ray_distance(start_box, end_box, eye, end)
                            .is_some_and(|dist| dist <= ac_max_reach)
                    })
                }

                _ => {
                    let ac_base = prev_box.map_or(raw_box, |prev| raw_box.union(prev));
                    let ac_box = expand_aabb(ac_base, total_margin);

                    ac_box.distance_squared(eye) == 0.0
                        || allowed_looks.iter().any(|&look| {
                            let end = eye + look.scale(ac_max_reach);
                            ac_box.ray_entry(eye, end).is_some()
                        })
                }
            };

            if admitted {
                let needed = (live_distance + 0.001).min(max_reach);

                if needed > required_reach {
                    required_reach = needed;
                    best_extended = Some(ExtendedHit {
                        entity_id: id,
                        distance: live_distance,
                    });
                }
            }
        }

        self.state.last_extended = best_extended;
        event.distance = event.distance.max(required_reach);

        Ok(())
    }

    pub(super) fn on_receive_packet(
        &mut self,
        env: &mut Env,
        event: &mut ReceivePacket,
    ) -> Result<(), SdkError> {
        match &event.kind {
            InboundPacketKind::Join => {
                self.state.positionless_streak = 0;
                self.state.last_extended = None;
                self.state.targets.clear();
            }

            InboundPacketKind::Removal { entities } => {
                for id in entities {
                    self.state.targets.remove(id);
                }
            }

            InboundPacketKind::Movement {
                entity: entity_id, ..
            } => {
                let entity_id = *entity_id;
                let minecraft = Minecraft::get(env)?;
                let (Some(player), Some(level)) = (minecraft.player(env)?, minecraft.level(env)?)
                else {
                    return Ok(());
                };

                if entity_id == player.id(env)? {
                    return Ok(());
                }

                let Some(entity) = level.entity(env, entity_id)? else {
                    return Ok(());
                };

                if entity.entity_type(env)? != EntityType::Player
                    || entity.is_same(env, &player)?
                    || entity.is_local_authoritative(env)?
                {
                    return Ok(());
                }

                let union_ticks = match self.mode.get() {
                    UncertaintyMode::Union => 2,
                    UncertaintyMode::Sweep => 1,
                };
                let previous_feet = entity.position(env)?;

                self.state.targets.insert(
                    entity_id,
                    TrackedTarget {
                        previous_feet,
                        union_ticks,
                    },
                );
            }

            _ => {}
        }

        Ok(())
    }

    pub(super) fn on_send_packet(
        &mut self,
        _env: &mut Env,
        event: &mut SendPacket,
    ) -> Result<(), SdkError> {
        match event.kind {
            OutboundPacketKind::PlayerMove { position: None } => {
                self.state.positionless_streak = self.state.positionless_streak.saturating_add(1);
            }

            OutboundPacketKind::PlayerMove { position: Some(_) } => {
                self.state.positionless_streak = 0;
            }

            _ => {}
        }

        Ok(())
    }

    pub(super) fn on_attack(
        &mut self,
        env: &mut Env,
        event: &mut AttackEntity,
    ) -> Result<(), SdkError> {
        if !self.debug.get() {
            return Ok(());
        }

        let Some(player) = Minecraft::get(env)?.player(env)? else {
            return Ok(());
        };

        let target_id = event.target.id(env)?;
        let extended = self.state.last_extended.take();

        let distance = if let Some(hit) = extended
            && hit.entity_id == target_id
        {
            hit.distance
        } else {
            let legacy = Self::is_legacy();
            let collision_border = if legacy { LEGACY_COLLISION_BORDER } else { 0.0 };
            let eye = player.eye_position(env)?;
            let current_rot = rotation::current().unwrap_or(player.rotation(env)?);

            let look_end = eye + current_rot.look_vector().scale(6.0);
            let client_box = expand_aabb(event.target.bounding_box(env)?, collision_border);

            client_box
                .ray_entry(eye, look_end)
                .map_or_else(|| client_box.distance_squared(eye).sqrt(), |t| t * 6.0)
        };

        if distance > 3.0 {
            let name = event.target.name(env)?;

            Chat::display(
                env,
                &format!("[Uncertainty Reach] Landed {distance:.4}b hit on {name}"),
            )?;
        }

        Ok(())
    }
}

fn expand_aabb(aabb: Aabb, amount: f64) -> Aabb {
    Aabb {
        min: Vec3 {
            x: aabb.min.x - amount,
            y: aabb.min.y - amount,
            z: aabb.min.z - amount,
        },
        max: Vec3 {
            x: aabb.max.x + amount,
            y: aabb.max.y + amount,
            z: aabb.max.z + amount,
        },
    }
}

fn swept_ray_distance(start: Aabb, end: Aabb, eye: Vec3, ray_end: Vec3) -> Option<f64> {
    let ray = ray_end - eye;
    let mut ray_fractions = [0.0_f64; 12];
    let mut path_fractions = [0.0_f64; 12];
    let mut next_ray = [0.0_f64; 12];
    let mut next_path = [0.0_f64; 12];

    ray_fractions[1] = 1.0;
    ray_fractions[2] = 1.0;
    path_fractions[2] = 1.0;
    path_fractions[3] = 1.0;

    let mut vertices = 4usize;

    let axes = [
        (eye.x, ray.x, start.min.x, start.max.x, end.min.x, end.max.x),
        (eye.y, ray.y, start.min.y, start.max.y, end.min.y, end.max.y),
        (eye.z, ray.z, start.min.z, start.max.z, end.min.z, end.max.z),
    ];

    for (eye_c, ray_c, s_min, s_max, e_min, e_max) in axes {
        for (ray_coeff, path_coeff, limit) in [
            (-ray_c, e_min - s_min, eye_c - s_min),
            (ray_c, s_max - e_max, s_max - eye_c),
        ] {
            let mut next_count = 0usize;
            let mut prev = vertices - 1;

            let mut prev_val =
                ray_coeff * ray_fractions[prev] + path_coeff * path_fractions[prev] - limit;

            for curr in 0..vertices {
                let curr_val =
                    ray_coeff * ray_fractions[curr] + path_coeff * path_fractions[curr] - limit;
                let prev_in = prev_val <= 0.0;
                let curr_in = curr_val <= 0.0;

                if prev_in != curr_in {
                    let frac = prev_val / (prev_val - curr_val);

                    next_ray[next_count] =
                        ray_fractions[prev] + frac * (ray_fractions[curr] - ray_fractions[prev]);
                    next_path[next_count] =
                        path_fractions[prev] + frac * (path_fractions[curr] - path_fractions[prev]);
                    next_count += 1;
                }

                if curr_in {
                    next_ray[next_count] = ray_fractions[curr];
                    next_path[next_count] = path_fractions[curr];
                    next_count += 1;
                }

                prev = curr;
                prev_val = curr_val;
            }

            if next_count == 0 {
                return None;
            }

            std::mem::swap(&mut ray_fractions, &mut next_ray);
            std::mem::swap(&mut path_fractions, &mut next_path);
            vertices = next_count;
        }
    }

    let mut min_fraction = 1.0_f64;

    for &frac in &ray_fractions[..vertices] {
        min_fraction = min_fraction.min(frac);
    }

    Some(min_fraction * ray.length_squared().sqrt())
}
