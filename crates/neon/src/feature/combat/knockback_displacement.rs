use std::collections::HashMap;

use jni::Env;
use neon_sdk::{
    Aabb, AttackEntity, Entity, ItemKind, Level, LocalPlayer, Minecraft, MouseButton, Rotation,
    SdkError, Vec3, backend, correct_movement_input, correct_movement_keys,
};

use crate::{
    feature::{Category, Choice, Feature, Listed, Metadata, Number, Options, Toggle, Unit},
    game::{
        held_item,
        rotation::{self, Owner, Priority},
    },
    options, settings,
};

options! {
    pub enum Side {
        Adaptive = "Adaptive",
        Left = "Push left",
        Right = "Push right",
        Either = "Either side",
        FollowStrafe = "Follow strafe",
        OpposeStrafe = "Oppose strafe",
    }
}

pub struct KnockbackDisplacementFeature {
    mode: Choice<Side>,
    remember_strafe: Toggle,
    yaw_shift: Number<f32>,
    void_range: Number,
    cooldown: Number<i32>,
    sword_only: Toggle,
    enchant_only: Toggle,
    back_turned: Toggle,
    state: State,
}

struct State {
    rotated: Option<Rotation>,
    replayed: bool,
    player_hit: bool,
    ticks_since_hit: u32,
    ticks_since_shift: u32,
    strafe_side: i8,
}

struct Charge {
    item_strength: f64,
    sprinting: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Obstacle {
    Clear,
    Curb,
    Wall,
}

struct Search<'a> {
    level: &'a Level,
    player: &'a LocalPlayer,
    target: Vec3,
    min_y: i32,
    voids: HashMap<(i32, i32), bool>,
    obstacles: HashMap<(i32, i32), Obstacle>,
}

struct Push {
    carry_x: f64,
    carry_z: f64,
    base_x: f64,
    base_z: f64,
}

impl State {
    const fn new() -> Self {
        Self {
            rotated: None,
            replayed: false,
            player_hit: false,
            ticks_since_hit: 0,
            ticks_since_shift: 0,
            strafe_side: 0,
        }
    }
}

impl KnockbackDisplacementFeature {
    pub fn new() -> Self {
        Self {
            mode: Choice::new("mode", "Mode", Side::Adaptive),
            remember_strafe: Toggle::new("remember_strafe", "Remember strafe", false),
            yaw_shift: Number::new("yaw_shift", "Yaw shift", 0.0..=180.0, 90.0)
                .step(1.0)
                .unit(Unit::Degrees),
            void_range: Number::new("void_range", "Void range", 1.0..=6.0, 3.0).step(0.25),
            cooldown: Number::new("timeout", "Timeout", 0..=40, 0).unit(Unit::Ticks),
            sword_only: Toggle::new("sword_only", "Sword only", false),
            enchant_only: Toggle::new("enchant_only", "Knockback enchant only", false),
            back_turned: Toggle::new("back_turned", "Only when back is turned", false),
            state: State::new(),
        }
    }

    fn side(&self) -> i8 {
        match self.mode.get() {
            Side::Left => -1,
            Side::Right => 1,
            Side::Either if fastrand::bool() => 1,
            Side::Either => -1,
            Side::FollowStrafe => self.state.strafe_side,
            Side::OpposeStrafe => -self.state.strafe_side,
            Side::Adaptive => 0,
        }
    }

    fn shifted_yaw(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        target: &Entity,
        look: Rotation,
        charge: &Charge,
    ) -> Result<Option<f32>, SdkError> {
        if self.mode.get() == Side::Adaptive {
            return self.adaptive_yaw(env, minecraft, player, target, look.yaw, charge);
        }

        let side = self.side();

        if side == 0 {
            return Ok(None);
        }

        let shift = self.yaw_shift.get() - fastrand::f32() * 10.0;

        Ok(Some(look.yaw + shift * f32::from(side)))
    }

    fn adaptive_yaw(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        target: &Entity,
        base_yaw: f32,
        charge: &Charge,
    ) -> Result<Option<f32>, SdkError> {
        let Some(level) = minecraft.level(env)? else {
            return Ok(None);
        };

        let legacy = is_legacy();
        let max_distance = self.void_range.get();
        let sprint_input = sprint_input(env, player)?;

        let target_position = target.position(env)?;
        let player_position = player.position(env)?;
        let target_velocity = target.velocity(env)?;

        let push_x = target_position.x - player_position.x;
        let push_z = target_position.z - player_position.z;

        let push_length = push_x.hypot(push_z);
        let base_weight = if legacy { 0.4 } else { 0.2 };
        let carry_weight = if legacy { 0.5 } else { 0.25 };

        let push = Push {
            carry_x: target_velocity.x * carry_weight,
            carry_z: target_velocity.z * carry_weight,
            base_x: if push_length > 1e-4 {
                push_x / push_length * base_weight
            } else {
                0.0
            },
            base_z: if push_length > 1e-4 {
                push_z / push_length * base_weight
            } else {
                0.0
            },
        };

        let mut search = Search {
            level: &level,
            player,
            target: target_position,
            min_y: if legacy { 0 } else { -64 },
            voids: HashMap::new(),
            obstacles: HashMap::new(),
        };

        let natural_strength = charge.item_strength + if charge.sprinting { 0.5 } else { 0.0 };
        let natural_score =
            search.score(env, base_yaw, 0.0, &push, natural_strength, max_distance)?;

        let mut best: Option<(f32, f64)> = None;

        for step in -36..36 {
            let delta = step as f32 * 5.0;

            if delta.abs() < 10.0 {
                continue;
            }

            let yaw = base_yaw + delta;
            let keeps_sprint =
                charge.sprinting && sprint_input.is_some_and(|input| input.preserves_sprint(yaw));
            let strength = charge.item_strength + if keeps_sprint { 0.5 } else { 0.0 };

            if strength <= 0.0 {
                continue;
            }

            let score = search.score(env, yaw, delta, &push, strength, max_distance)?;

            if score > best.map_or(0.0, |(_, best)| best) {
                best = Some((yaw, score));
            }
        }

        Ok(best
            .filter(|&(_, score)| natural_score <= 0.0 || score - natural_score >= 0.45)
            .map(|(yaw, _)| yaw))
    }

    fn track_strafe(&mut self, env: &mut Env, player: &LocalPlayer) -> Result<(), SdkError> {
        let Some(movement) = player.movement(env)? else {
            return Ok(());
        };

        let sign = (movement.strafe > 0.0) as i8 - (movement.strafe < 0.0) as i8;

        if !self.remember_strafe.get() || sign != 0 {
            self.state.strafe_side = sign;
        }

        Ok(())
    }

    fn restore_and_replay(&mut self, env: &mut Env, minecraft: &Minecraft) -> Result<(), SdkError> {
        rotation::cancel(env, Owner::KnockbackDisplacement)?;

        if minecraft.has_screen(env)? {
            return Ok(());
        }

        if self.state.ticks_since_hit >= 10
            && let Some(target) = minecraft.crosshair_entity(env)?
            && target.is_remote_player(env)?
        {
            self.state.ticks_since_hit = 0;
        }

        minecraft.reset_attack_delay(env)?;
        minecraft.click(env, MouseButton::Left)
    }
}

impl Feature for KnockbackDisplacementFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "knockback_displacement",
            name: "Knockback Displacement",
            category: Category::Combat,
            description: "Knocks attacked players in another direction",
        }
    }

    fn suffix(&self) -> Option<String> {
        Some(self.mode.get().label().to_owned())
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let mode = self.mode.get();
        let adaptive = mode == Side::Adaptive;
        let strafe = matches!(mode, Side::FollowStrafe | Side::OpposeStrafe);

        settings![
            self.mode,
            self.remember_strafe => strafe,
            self.yaw_shift => !adaptive,
            self.void_range => adaptive,
            self.cooldown,
            self.sword_only; "Filters",
            self.enchant_only; "Filters",
            self.back_turned; "Filters",
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let shifted = self.state.rotated.take();

        self.state.ticks_since_hit = self.state.ticks_since_hit.saturating_add(1);
        self.state.ticks_since_shift = self.state.ticks_since_shift.saturating_add(1);
        self.state.replayed = shifted.is_some();
        self.state.player_hit = false;

        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            return rotation::cancel(env, Owner::KnockbackDisplacement);
        };

        self.track_strafe(env, &player)?;

        if shifted.is_some() {
            self.restore_and_replay(env, &minecraft)?;
        }

        Ok(())
    }

    fn on_frame(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        if let Some(rotation) = self.state.rotated {
            request(rotation).apply();
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.state = State::new();

        rotation::cancel(env, Owner::KnockbackDisplacement)
    }

    fn on_attack(&mut self, env: &mut Env, event: &mut AttackEntity) -> Result<(), SdkError> {
        if self.state.rotated.is_some() {
            event.cancel();
            return Ok(());
        }

        if !event.target.is_remote_player(env)? {
            return Ok(());
        }

        self.state.player_hit = true;

        if self.state.replayed
            || self.state.ticks_since_hit < 9
            || self.state.ticks_since_shift < self.cooldown.get() as u32
        {
            return Ok(());
        }

        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            return Ok(());
        };

        if self.sword_only.get() && !held_item::is_holding(env, &player, ItemKind::Sword)? {
            return Ok(());
        }

        let knockback = player.knockback_strength(env)?;
        let sprinting = player.is_sprinting(env)?;

        if knockback <= 0.0 && (self.enchant_only.get() || !sprinting) {
            return Ok(());
        }

        let look = rotation::current().unwrap_or(player.rotation(env)?);

        if self.back_turned.get() && look.delta_to(event.target.rotation(env)?).yaw.abs() >= 90.0 {
            return Ok(());
        }

        let charge = Charge {
            item_strength: f64::from(knockback) * 0.5,
            sprinting: sprinting && (is_legacy() || player.attack_cooldown(env)? > 0.9),
        };

        let Some(yaw) = self.shifted_yaw(env, &minecraft, &player, &event.target, look, &charge)?
        else {
            return Ok(());
        };

        let pitch_offset = 10.0 + fastrand::f32() * 10.0;
        let pitch = if fastrand::bool() {
            look.pitch + pitch_offset
        } else {
            look.pitch - pitch_offset
        };
        let shifted = Rotation::new(yaw, pitch).clamp_pitch();

        event.cancel();
        request(shifted).apply_now(env)?;
        self.state.rotated = Some(shifted);
        self.state.ticks_since_shift = 0;

        Ok(())
    }

    fn on_post_attack(
        &mut self,
        _env: &mut Env,
        _event: &mut AttackEntity,
    ) -> Result<(), SdkError> {
        if self.state.ticks_since_hit >= 10 && self.state.player_hit {
            self.state.ticks_since_hit = 0;
        }

        Ok(())
    }
}

#[derive(Clone, Copy)]
struct SprintInput {
    forward: f32,
    strafe: f32,
    camera_yaw: f32,
}

impl SprintInput {
    fn preserves_sprint(self, yaw: f32) -> bool {
        correct_movement_keys(self.forward, self.strafe, self.camera_yaw, yaw).0 > 0
    }
}

impl Search<'_> {
    fn score(
        &mut self,
        env: &mut Env,
        yaw: f32,
        yaw_delta: f32,
        push: &Push,
        strength: f64,
        max_distance: f64,
    ) -> Result<f64, SdkError> {
        let radians = f64::from(yaw).to_radians();
        let knockback_x = push.carry_x + push.base_x - radians.sin() * strength;
        let knockback_z = push.carry_z + push.base_z + radians.cos() * strength;

        let speed = knockback_x.hypot(knockback_z);

        if speed < 0.05 {
            return Ok(0.0);
        }

        let direction_x = knockback_x / speed;
        let direction_z = knockback_z / speed;
        let target = self.target;

        let sample = |distance: f64| {
            (
                target.x + direction_x * distance,
                target.z + direction_z * distance,
            )
        };

        let mut first_void = None;
        let mut stepped_over_curb = false;

        const VOID_STEP: f64 = 0.5;

        if self.is_void(env, target.x, target.z)? {
            first_void = Some(0.0);
        } else {
            let steps = ((max_distance + 1e-6) / VOID_STEP) as u32;

            for step in 1..=steps {
                let distance = f64::from(step) * VOID_STEP;
                let (x, z) = sample(distance);

                match self.obstacle(env, x, z)? {
                    Obstacle::Wall => return Ok(0.0),
                    Obstacle::Curb => stepped_over_curb = true,
                    Obstacle::Clear => {}
                }

                if self.is_void(env, x, z)? {
                    first_void = Some(distance);
                    break;
                }
            }
        }

        let Some(first_void) = first_void else {
            return Ok(0.0);
        };

        let mut open_void = 0;

        const FOLLOW_THROUGH_STEPS: u32 = 5;

        for step in 1..=FOLLOW_THROUGH_STEPS {
            let (x, z) = sample(first_void + f64::from(step) * VOID_STEP);

            if self.obstacle(env, x, z)? == Obstacle::Wall || !self.is_void(env, x, z)? {
                break;
            }

            open_void += 1;
        }

        if open_void == 0 {
            return Ok(0.0);
        }

        let edge_proximity = (max_distance - first_void) / max_distance;
        let open_ratio = f64::from(open_void) / f64::from(FOLLOW_THROUGH_STEPS);

        let mut score = edge_proximity * 3.0 + open_ratio * 2.5 + speed * 2.0;

        if stepped_over_curb {
            score -= 0.75;
        }

        if open_void == 1 {
            score -= 1.25;
        }

        score -= f64::from(yaw_delta.abs()) * 0.002;

        Ok(score.max(0.0))
    }

    fn obstacle(&mut self, env: &mut Env, x: f64, z: f64) -> Result<Obstacle, SdkError> {
        let column = (x.floor() as i32, z.floor() as i32);

        if let Some(&obstacle) = self.obstacles.get(&column) {
            return Ok(obstacle);
        }

        let lower = (self.target.y + 0.2).floor();
        let upper = (self.target.y + 1.2).floor();

        let boxes = self
            .level
            .collisions(env, self.player, block_area(column, lower, upper))?;

        let obstacle = if boxes.iter().any(|bounds| bounds.max.y > upper) {
            Obstacle::Wall
        } else if boxes.is_empty() {
            Obstacle::Clear
        } else {
            Obstacle::Curb
        };

        self.obstacles.insert(column, obstacle);

        Ok(obstacle)
    }

    fn is_void(&mut self, env: &mut Env, x: f64, z: f64) -> Result<bool, SdkError> {
        let column = (x.floor() as i32, z.floor() as i32);

        if let Some(&void) = self.voids.get(&column) {
            return Ok(void);
        }

        let mut top = (self.target.y + 0.5).floor() as i32;
        let mut void = true;

        while top >= self.min_y {
            let bottom = (top - 15).max(self.min_y);
            let area = block_area(column, f64::from(bottom), f64::from(top));

            if !self.level.collisions(env, self.player, area)?.is_empty() {
                void = false;
                break;
            }

            top = bottom - 1;
        }

        self.voids.insert(column, void);

        Ok(void)
    }
}

fn block_area((x, z): (i32, i32), bottom: f64, top: f64) -> Aabb {
    const INSET: f64 = 1e-3;

    Aabb {
        min: Vec3 {
            x: f64::from(x) + INSET,
            y: bottom + INSET,
            z: f64::from(z) + INSET,
        },
        max: Vec3 {
            x: f64::from(x + 1) - INSET,
            y: top + 1.0 - INSET,
            z: f64::from(z + 1) - INSET,
        },
    }
}

fn request(rotation: Rotation) -> rotation::Request {
    rotation::to(Owner::KnockbackDisplacement, rotation)
        .silent(true)
        .raytrace(false)
        .instant()
        .priority(Priority::High)
}

fn sprint_input(env: &mut Env, player: &LocalPlayer) -> Result<Option<SprintInput>, SdkError> {
    let Some(movement) = player.movement(env)? else {
        return Ok(None);
    };

    let camera_yaw = player.rotation(env)?.yaw;
    let (forward, strafe) = match rotation::current() {
        Some(silent) => {
            correct_movement_input(movement.forward, movement.strafe, silent.yaw, camera_yaw)
        }

        None => (movement.forward, movement.strafe),
    };

    Ok(Some(SprintInput {
        forward,
        strafe,
        camera_yaw,
    }))
}

fn is_legacy() -> bool {
    backend().is_ok_and(|backend| backend.info().version.is_legacy())
}
