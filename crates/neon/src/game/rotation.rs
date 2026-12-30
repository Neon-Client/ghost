use std::time::Instant;

use jni::Env;
use neon_sdk::{
    LocalPlayer, Minecraft, Rotation, SdkError, SilentRotation, mouse_gcd, set_silent_rotation,
};
use parking_lot::Mutex;

static MANAGER: Mutex<Manager> = Mutex::new(Manager::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Priority {
    Low = 0,
    Normal = 1,
    High = 2,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    AimAssist,
    AutoClicker,
    KnockbackDisplacement,
    FreeLook,
}

#[derive(Clone, Copy, Debug)]
pub struct Request {
    owner: Owner,
    target: Rotation,
    silent: bool,
    horizontal_speed: f32,
    vertical_speed: f32,
    priority: Priority,
    reset_pending: bool,
    raytrace: bool,
    correct_movement: bool,
    linear: bool,
}

#[derive(Clone, Copy)]
struct SilentState {
    current: Rotation,
    previous: Rotation,
    raytrace: bool,
    correct_movement: bool,
}

struct Manager {
    pending_request: Option<Request>,
    active_owner: Option<Owner>,
    last_frame: Option<Instant>,
    pending_yaw: f32,
    pending_pitch: f32,
    silent: Option<SilentState>,
    return_speed: (f32, f32),
}

impl Request {
    pub fn silent(mut self, silent: bool) -> Self {
        self.silent = silent;
        self
    }

    pub fn speed(mut self, horizontal: f32, vertical: f32) -> Self {
        self.horizontal_speed = horizontal.max(0.0);
        self.vertical_speed = vertical.max(0.0);
        self
    }

    pub fn instant(mut self) -> Self {
        self.horizontal_speed = f32::INFINITY;
        self.vertical_speed = f32::INFINITY;
        self
    }

    pub fn priority(mut self, priority: Priority) -> Self {
        self.priority = priority;
        self
    }

    pub fn raytrace(mut self, raytrace: bool) -> Self {
        self.raytrace = raytrace;
        self
    }

    pub fn correct_movement(mut self, correct: bool) -> Self {
        self.correct_movement = correct;
        self
    }

    pub fn linear(mut self, linear: bool) -> Self {
        self.linear = linear;
        self
    }

    pub fn reset_pending(mut self, reset: bool) -> Self {
        self.reset_pending = reset;
        self
    }

    pub fn apply(self) {
        let mut manager = MANAGER.lock();

        let replace = manager
            .pending_request
            .is_none_or(|current| self.priority >= current.priority);

        if replace {
            manager.pending_request = Some(self);
        }
    }

    pub fn apply_now(self, env: &mut Env) -> Result<(), SdkError> {
        self.apply();

        frame(env)
    }
}

pub fn to(owner: Owner, target: Rotation) -> Request {
    Request {
        owner,
        target,
        silent: false,
        horizontal_speed: f32::INFINITY,
        vertical_speed: f32::INFINITY,
        priority: Priority::Normal,
        reset_pending: false,
        raytrace: true,
        correct_movement: true,
        linear: false,
    }
}

pub fn current() -> Option<Rotation> {
    MANAGER.lock().silent.map(|silent| silent.current)
}

pub fn release(owner: Owner) {
    let mut manager = MANAGER.lock();

    if manager
        .pending_request
        .is_some_and(|request| request.owner == owner)
    {
        manager.pending_request = None;
    }
}

pub fn cancel(env: &mut Env, owner: Owner) -> Result<(), SdkError> {
    let silent = {
        let mut manager = MANAGER.lock();

        if manager
            .pending_request
            .is_some_and(|request| request.owner == owner)
        {
            manager.pending_request = None;
        }

        if manager.active_owner == Some(owner) {
            let silent = manager.silent;

            manager.reset_all();
            silent
        } else {
            None
        }
    };

    if let Some(silent) = silent
        && let Some(player) = Minecraft::get(env)?.player(env)?
    {
        sync_camera_winding(env, &player, silent.current.yaw)?;
    }

    Ok(())
}

pub(crate) fn tick() {
    let mut manager = MANAGER.lock();

    if let Some(silent) = manager.silent.as_mut() {
        silent.previous = silent.current;
        set_silent_rotation(Some(SilentRotation {
            current: silent.current,
            previous: silent.previous,
            raytrace: silent.raytrace,
            correct_movement: silent.correct_movement,
        }));
    }
}

pub(crate) fn frame(env: &mut Env) -> Result<(), SdkError> {
    let request = MANAGER.lock().pending_request.take();
    let minecraft = Minecraft::get(env)?;

    let Some(player) = minecraft.player(env)? else {
        MANAGER.lock().reset_all();
        return Ok(());
    };

    let in_game = minecraft.is_in_game(env)? && player.is_alive(env)?;

    if !in_game {
        let silent = {
            let mut manager = MANAGER.lock();

            let silent = manager.silent;

            manager.reset_all();
            silent
        };

        if let Some(silent) = silent {
            sync_camera_winding(env, &player, silent.current.yaw)?;
        }

        return Ok(());
    }

    let camera_rotation = player.rotation(env)?;
    let gcd = mouse_gcd(minecraft.mouse_sensitivity(env)?);
    let now = Instant::now();

    if let Some(request) = request {
        if request.horizontal_speed <= 0.0 && request.vertical_speed <= 0.0 {
            return return_to_camera(env, &player, camera_rotation, gcd, now);
        }

        if !request.silent {
            let previous_silent = {
                let mut manager = MANAGER.lock();

                let silent = manager.silent;

                if silent.is_some() {
                    manager.clear_silent();
                }
                silent
            };

            if let Some(silent) = previous_silent {
                sync_camera_winding(env, &player, silent.current.yaw)?;
            }

            let camera_rotation = player.rotation(env)?;
            let delta = camera_rotation.delta_to(request.target);

            let (step_yaw, step_pitch) = {
                let mut manager = MANAGER.lock();

                if manager.active_owner != Some(request.owner) || request.reset_pending {
                    manager.active_owner = Some(request.owner);
                    manager.pending_yaw = 0.0;
                    manager.pending_pitch = 0.0;
                }

                let Some(dt) =
                    manager.frame_dt(now, request.horizontal_speed, request.vertical_speed)
                else {
                    return Ok(());
                };

                let raw_yaw = request.step(delta.yaw, request.horizontal_speed, dt);
                let raw_pitch = request.step(delta.pitch, request.vertical_speed, dt);

                (
                    quantize_axis(&mut manager.pending_yaw, raw_yaw, delta.yaw, gcd),
                    quantize_axis(&mut manager.pending_pitch, raw_pitch, delta.pitch, gcd),
                )
            };

            if step_yaw != 0.0 || step_pitch != 0.0 {
                player.turn(env, step_yaw, step_pitch)?;
            }

            return Ok(());
        }

        let mut manager = MANAGER.lock();

        if manager.active_owner != Some(request.owner) || request.reset_pending {
            manager.active_owner = Some(request.owner);
            manager.pending_yaw = 0.0;
            manager.pending_pitch = 0.0;
        }

        manager.return_speed = (request.horizontal_speed, request.vertical_speed);

        let silent = *manager.silent.get_or_insert(SilentState {
            current: camera_rotation,
            previous: camera_rotation,
            raytrace: request.raytrace,
            correct_movement: request.correct_movement,
        });

        let Some(dt) = manager.frame_dt(now, request.horizontal_speed, request.vertical_speed)
        else {
            set_silent_rotation(Some(SilentRotation {
                current: silent.current,
                previous: silent.previous,
                raytrace: silent.raytrace,
                correct_movement: silent.correct_movement,
            }));
            return Ok(());
        };

        let delta = silent.current.delta_to(request.target);

        let raw_yaw = request.step(delta.yaw, request.horizontal_speed, dt);
        let raw_pitch = request.step(delta.pitch, request.vertical_speed, dt);

        let step_yaw = quantize_axis(&mut manager.pending_yaw, raw_yaw, delta.yaw, gcd);
        let step_pitch = quantize_axis(&mut manager.pending_pitch, raw_pitch, delta.pitch, gcd);

        let updated = SilentState {
            current: Rotation::new(
                silent.current.yaw + step_yaw,
                silent.current.pitch + step_pitch,
            )
            .clamp_pitch(),
            previous: silent.previous,
            raytrace: request.raytrace,
            correct_movement: request.correct_movement,
        };

        manager.silent = Some(updated);
        set_silent_rotation(Some(SilentRotation {
            current: updated.current,
            previous: updated.previous,
            raytrace: updated.raytrace,
            correct_movement: updated.correct_movement,
        }));

        return Ok(());
    }

    return_to_camera(env, &player, camera_rotation, gcd, now)
}

pub(crate) fn shut_down(env: &mut Env) -> Result<(), SdkError> {
    let silent = {
        let mut manager = MANAGER.lock();

        let silent = manager.silent;

        manager.reset_all();
        silent
    };

    if let Some(silent) = silent
        && let Some(player) = Minecraft::get(env)?.player(env)?
    {
        sync_camera_winding(env, &player, silent.current.yaw)?;
    }

    Ok(())
}

fn return_to_camera(
    env: &mut Env,
    player: &LocalPlayer,
    camera_rotation: Rotation,
    gcd: f32,
    now: Instant,
) -> Result<(), SdkError> {
    let mut manager = MANAGER.lock();

    let Some(silent) = manager.silent else {
        manager.reset_timing();
        return Ok(());
    };

    let (horizontal, vertical) = manager.return_speed;

    let Some(dt) = manager.frame_dt(now, horizontal, vertical) else {
        return Ok(());
    };

    let delta = silent.current.delta_to(camera_rotation);
    let threshold = gcd.max(0.5);

    if (horizontal <= 0.0 || delta.yaw.abs() <= threshold)
        && (vertical <= 0.0 || delta.pitch.abs() <= threshold)
    {
        manager.reset_all();
        drop(manager);
        sync_camera_winding(env, player, silent.current.yaw)?;
        return Ok(());
    }

    let raw_yaw = smooth_step(delta.yaw, horizontal, dt);
    let raw_pitch = smooth_step(delta.pitch, vertical, dt);

    let step_yaw = quantize_axis(&mut manager.pending_yaw, raw_yaw, delta.yaw, gcd);
    let step_pitch = quantize_axis(&mut manager.pending_pitch, raw_pitch, delta.pitch, gcd);

    let updated = SilentState {
        current: Rotation::new(
            silent.current.yaw + step_yaw,
            silent.current.pitch + step_pitch,
        )
        .clamp_pitch(),
        previous: silent.previous,
        raytrace: silent.raytrace,
        correct_movement: silent.correct_movement,
    };

    manager.silent = Some(updated);
    set_silent_rotation(Some(SilentRotation {
        current: updated.current,
        previous: updated.previous,
        raytrace: updated.raytrace,
        correct_movement: updated.correct_movement,
    }));

    Ok(())
}

impl Request {
    fn step(&self, delta: f32, speed: f32, dt: f32) -> f32 {
        if self.linear {
            linear_step(delta, speed, dt)
        } else {
            smooth_step(delta, speed, dt)
        }
    }
}

impl Manager {
    const fn new() -> Self {
        Self {
            pending_request: None,
            active_owner: None,
            last_frame: None,
            pending_yaw: 0.0,
            pending_pitch: 0.0,
            silent: None,
            return_speed: (30.0, 15.0),
        }
    }

    fn frame_dt(&mut self, now: Instant, horizontal: f32, vertical: f32) -> Option<f32> {
        const MAX_FRAME_DT: f32 = 0.05;

        let Some(last) = self.last_frame.replace(now) else {
            if horizontal.is_infinite() && vertical.is_infinite() {
                return Some(MAX_FRAME_DT);
            }

            return None;
        };

        let dt = now
            .saturating_duration_since(last)
            .as_secs_f32()
            .min(MAX_FRAME_DT);

        (dt > 0.0).then_some(dt)
    }

    fn reset_timing(&mut self) {
        self.last_frame = None;
        self.active_owner = None;
        self.pending_yaw = 0.0;
        self.pending_pitch = 0.0;
    }

    fn clear_silent(&mut self) {
        self.silent = None;
        set_silent_rotation(None);
    }

    fn reset_all(&mut self) {
        self.pending_request = None;
        self.reset_timing();
        self.clear_silent();
    }
}

fn sync_camera_winding(
    env: &mut Env,
    player: &LocalPlayer,
    silent_yaw: f32,
) -> Result<(), SdkError> {
    let camera_yaw = player.rotation(env)?.yaw;
    let offset = ((silent_yaw - camera_yaw) / 360.0).round() * 360.0;

    if offset != 0.0 {
        player.turn(env, offset, 0.0)?;
    }

    Ok(())
}

fn smooth_step(delta: f32, speed: f32, dt: f32) -> f32 {
    if speed <= 0.0 || delta.abs() < 1e-4 {
        return 0.0;
    }

    if speed.is_infinite() {
        return delta;
    }

    let rate = speed * 0.15;
    let factor = 1.0 - (-rate * dt).exp();

    delta * factor
}

fn linear_step(delta: f32, speed: f32, dt: f32) -> f32 {
    if speed <= 0.0 || delta.abs() < 1e-4 {
        return 0.0;
    }

    if speed.is_infinite() {
        return delta;
    }

    let limit = speed * dt;

    delta.clamp(-limit, limit)
}

fn quantize_axis(pending: &mut f32, raw_step: f32, remaining_delta: f32, gcd: f32) -> f32 {
    if raw_step == 0.0 {
        *pending = 0.0;
        return 0.0;
    }

    if *pending != 0.0 && pending.signum() != raw_step.signum() {
        *pending = 0.0;
    }

    *pending += raw_step;

    if gcd <= 1e-6 {
        let out = *pending;

        *pending = 0.0;
        return out;
    }

    let quantized = (*pending / gcd).trunc() * gcd;

    if quantized == 0.0 {
        return 0.0;
    }

    if quantized.abs() > remaining_delta.abs() {
        *pending = 0.0;
        return (remaining_delta / gcd).trunc() * gcd;
    }

    *pending -= quantized;
    quantized
}
