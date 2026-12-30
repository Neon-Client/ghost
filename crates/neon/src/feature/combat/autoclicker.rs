use std::{
    f32::consts::{PI, TAU},
    time::{Duration, Instant},
};

use jni::Env;
use neon_sdk::{
    Hand, ItemKind, LocalPlayer, Minecraft, MouseButton, Rotation, SdkError, backend, mouse_gcd,
};

use crate::{
    feature::{
        Category, Feature, Listed, Metadata, MultiChoice, Number, NumberRange, Options, Toggle,
        Unit,
        combat::{anti_bot, autoblock},
    },
    game::rotation::{self, Owner, Priority},
    options, settings,
};

options! {
    pub enum Button {
        Left = "Left",
        Right = "Right",
    }
}

options! {
    pub enum RightLimit {
        Blocks = "Blocks",
        Projectiles = "Projectiles",
    }
}

pub struct AutoClickerFeature {
    buttons: MultiChoice<Button>,
    left: ClickSettings,
    right: ClickSettings,
    cooldown_threshold: Number<f32>,
    weapon_cooldown: Toggle,
    remove_hit_delay: Toggle,
    break_blocks: Toggle,
    inventory_click: Toggle,
    inventory_next: Option<Instant>,
    inventory_rate: f64,
    allow_item_use: Toggle,
    right_limit: MultiChoice<RightLimit>,
    right_start_delay: Number<i32>,
    right_held_since: Option<Instant>,
    jitter_aim: Toggle,
    jitter_horizontal: Number<f32>,
    jitter_vertical: Number<f32>,
    jitter_silent: Toggle,
    left_cycle: Option<Cycle>,
    right_cycle: Option<Cycle>,
    tremor: Option<Tremor>,
}

struct ClickSettings {
    cps: NumberRange<i32>,
    drift: Number,
    jitter: Number,
    require_mouse_down: Toggle,
}

struct Cycle {
    down: bool,
    next_edge: Option<Instant>,
    rate: f64,
}

struct Tremor {
    offset: Rotation,
    velocity: Rotation,
    applied: Rotation,
    axis: f32,
    side: f32,
    frequency: f32,
    damping: f32,
    tension: f32,
    last_press: Option<Instant>,
    last_frame: Instant,
}

impl Button {
    fn mouse_button(self) -> MouseButton {
        match self {
            Self::Left => MouseButton::Left,
            Self::Right => MouseButton::Right,
        }
    }
}

impl ClickSettings {
    fn is_static(&self) -> bool {
        let cps = self.cps.get();

        cps.start() == cps.end()
    }

    fn edge_delay(&self, rate: f64) -> Duration {
        let jitter = if self.is_static() {
            1.0
        } else {
            1.0 + (fastrand::f64() * 2.0 - 1.0) * self.jitter.get()
        };

        Duration::from_secs_f64(0.5 * jitter / rate)
    }

    fn next_due(&self, due: Instant, now: Instant, delay: Duration) -> Instant {
        let next = due + delay;

        if self.is_static() && next > now {
            next
        } else {
            now + delay
        }
    }

    fn cooldown_jitter_delay(&self) -> Duration {
        let max_delay = self.jitter.get() * 0.080;

        Duration::from_secs_f64(fastrand::f64() * max_delay)
    }

    fn drifted(&self, rate: f64) -> f64 {
        let cps = self.cps.get();
        let (low, high) = (f64::from(*cps.start()), f64::from(*cps.end()));

        let step = (fastrand::f64() - 0.5) * (high - low) * self.drift.get();

        (rate + step).clamp(low, high)
    }
}

impl Tremor {
    fn new(now: Instant) -> Self {
        Self {
            offset: Rotation::new(0.0, 0.0),
            velocity: Rotation::new(0.0, 0.0),
            applied: Rotation::new(0.0, 0.0),
            axis: fastrand::f32() * PI,
            side: 1.0,
            frequency: 5.0,
            damping: 0.45,
            tension: 0.6,
            last_press: None,
            last_frame: now,
        }
    }

    fn angular(&self) -> f32 {
        TAU * self.frequency
    }

    fn kick(&mut self, now: Instant, horizontal: f32, vertical: f32) {
        let cps = self.last_press.replace(now).map_or(8.0, |last| {
            (1.0 / now.saturating_duration_since(last).as_secs_f32()).clamp(2.0, 20.0)
        });

        self.tension = (cps / 12.0).clamp(0.3, 1.5) * (0.8 + fastrand::f32() * 0.4);
        self.frequency = (cps * 0.5).clamp(3.0, 9.0) * (0.85 + fastrand::f32() * 0.3);
        self.damping = 0.3 + fastrand::f32() * 0.3;
        self.axis += (fastrand::f32() - 0.5) * 0.3;

        if fastrand::f32() < 0.75 {
            self.side = -self.side;
        }

        let slip = if fastrand::f32() < 0.05 { 1.8 } else { 1.0 };
        let impulse = self.angular() * self.tension * 1.4;

        let swing = impulse * slip * (0.55 + fastrand::f32() * 0.45) * self.side;

        self.velocity.yaw += self.axis.cos() * horizontal * swing;
        self.velocity.pitch += self.axis.sin() * vertical * swing;
        self.velocity.pitch += vertical * impulse * 0.3 * fastrand::f32();
    }

    fn step(&mut self, now: Instant, clicking: bool, horizontal: f32, vertical: f32) {
        let dt = now
            .saturating_duration_since(self.last_frame)
            .as_secs_f32()
            .min(0.05);

        self.last_frame = now;

        let angular = self.angular();
        let stiffness = angular * angular;
        let friction = 2.0 * self.damping * angular;
        let steps = (dt / 0.002).ceil().max(1.0);
        let h = dt / steps;

        let noise = if clicking {
            self.tension * angular.powf(1.5) * 0.3 * h.sqrt()
        } else {
            0.0
        };

        for _ in 0..steps as u32 {
            self.velocity.yaw += (fastrand::f32() * 2.0 - 1.0) * horizontal * noise;
            self.velocity.pitch += (fastrand::f32() * 2.0 - 1.0) * vertical * noise;
            self.velocity.yaw -= (stiffness * self.offset.yaw + friction * self.velocity.yaw) * h;
            self.velocity.pitch -=
                (stiffness * self.offset.pitch + friction * self.velocity.pitch) * h;
            self.offset.yaw += self.velocity.yaw * h;
            self.offset.pitch += self.velocity.pitch * h;
        }
    }

    fn snapped(&self, gcd: f32) -> Rotation {
        Rotation::new(snap(self.offset.yaw, gcd), snap(self.offset.pitch, gcd))
    }

    fn is_still(&self) -> bool {
        self.velocity.yaw.hypot(self.velocity.pitch) < 0.5
    }
}

impl AutoClickerFeature {
    pub fn new() -> Self {
        Self {
            buttons: MultiChoice::new("buttons", "Buttons", &[Button::Left]).required(),
            left: ClickSettings {
                cps: NumberRange::new("cps", "Clicks per second", 1..=20, [9, 13]),
                drift: Number::new("drift", "Drift", 0.0..=1.0, 0.3),
                jitter: Number::new("jitter", "Jitter", 0.0..=0.5, 0.15),
                require_mouse_down: Toggle::new("require_mouse_down", "Require mouse down", true),
            },
            right: ClickSettings {
                cps: NumberRange::new("right_cps", "Clicks per second", 1..=20, [9, 13]),
                drift: Number::new("right_drift", "Drift", 0.0..=1.0, 0.3),
                jitter: Number::new("right_jitter", "Jitter", 0.0..=0.5, 0.15),
                require_mouse_down: Toggle::new(
                    "right_require_mouse_down",
                    "Require mouse down",
                    true,
                ),
            },
            cooldown_threshold: Number::new(
                "cooldown_threshold",
                "Cooldown threshold",
                0.5..=1.0,
                1.0,
            )
            .step(0.01),
            weapon_cooldown: Toggle::new("weapon_cooldown", "Weapon cooldown", false),
            remove_hit_delay: Toggle::new("remove_hit_delay", "Remove hit delay", true),
            break_blocks: Toggle::new("break_blocks", "Break blocks", true),
            inventory_click: Toggle::new("inventory_click", "Inventory clicking", false)
                .description(
                    "In a container, hold shift and left click to keep shift clicking the slot \
                     under your mouse at your left click CPS",
                ),
            inventory_next: None,
            inventory_rate: 0.0,
            allow_item_use: Toggle::new("allow_item_use", "Allow item use", true),
            right_limit: MultiChoice::new("right_limit", "Limit to", &[]).description(
                "Only right click while holding one of these. Select none to click with anything",
            ),
            right_start_delay: Number::new("right_start_delay", "Start delay", 50..=2000, 50)
                .step(10)
                .unit(Unit::Milliseconds)
                .description("How long to wait after right click becomes active before clicking"),
            right_held_since: None,
            jitter_aim: Toggle::new("jitter_aim", "Jitter aim", false),
            jitter_horizontal: Number::new(
                "jitter_horizontal",
                "Horizontal jitter",
                0.0..=5.0,
                1.0,
            )
            .step(0.1)
            .unit(Unit::Degrees),
            jitter_vertical: Number::new("jitter_vertical", "Vertical jitter", 0.0..=5.0, 1.0)
                .step(0.1)
                .unit(Unit::Degrees),
            jitter_silent: Toggle::new("jitter_silent", "Silent jitter", false),
            left_cycle: None,
            right_cycle: None,
            tremor: None,
        }
    }

    fn clicker(&mut self, button: Button) -> (&ClickSettings, &mut Option<Cycle>) {
        match button {
            Button::Left => (&self.left, &mut self.left_cycle),
            Button::Right => (&self.right, &mut self.right_cycle),
        }
    }

    fn release(
        &mut self,
        env: &mut Env,
        minecraft: &Minecraft,
        button: Button,
    ) -> Result<(), SdkError> {
        if button == Button::Right {
            self.right_held_since = None;
        }

        let (_, cycle) = self.clicker(button);

        let Some(cycle) = cycle.take() else {
            return Ok(());
        };

        let mouse_button = button.mouse_button();
        let held = minecraft.is_button_held(env, mouse_button)?;

        if cycle.down != held {
            minecraft.press(env, mouse_button, held)?;
        }

        Ok(())
    }

    fn supports_weapon_cooldown(&self) -> bool {
        backend().is_ok_and(|backend| !backend.info().version.is_legacy())
    }

    fn uses_weapon_cooldown(&self) -> bool {
        self.buttons.contains(Button::Left)
            && self.weapon_cooldown.get()
            && self.supports_weapon_cooldown()
    }

    fn jitter(&mut self) {
        if !self.jitter_aim.get() {
            return;
        }

        let now = Instant::now();

        self.tremor.get_or_insert_with(|| Tremor::new(now)).kick(
            now,
            self.jitter_horizontal.get(),
            self.jitter_vertical.get(),
        );
    }

    fn update_jitter(
        &mut self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
    ) -> Result<(), SdkError> {
        let clicking = self.left_cycle.is_some() && self.jitter_aim.get();

        let Some(tremor) = self.tremor.as_mut() else {
            return Ok(());
        };

        tremor.step(
            Instant::now(),
            clicking,
            self.jitter_horizontal.get(),
            self.jitter_vertical.get(),
        );

        let gcd = mouse_gcd(minecraft.mouse_sensitivity(env)?);
        let target = tremor.snapped(gcd);
        let settled = !clicking && target.yaw == 0.0 && target.pitch == 0.0 && tremor.is_still();

        if self.jitter_silent.get() {
            if settled {
                self.tremor = None;
                return Ok(());
            }

            let camera = player.rotation(env)?;

            rotation::to(
                Owner::AutoClicker,
                Rotation::new(camera.yaw + target.yaw, camera.pitch + target.pitch).clamp_pitch(),
            )
            .silent(true)
            .priority(Priority::Low)
            .apply();

            return Ok(());
        }

        let step_yaw = target.yaw - tremor.applied.yaw;
        let step_pitch = target.pitch - tremor.applied.pitch;

        tremor.applied = target;

        if settled {
            self.tremor = None;
        }

        if step_yaw == 0.0 && step_pitch == 0.0 {
            return Ok(());
        }

        player.turn(env, step_yaw, step_pitch)
    }

    fn matches_right_limit(
        &self,
        env: &mut Env,
        player: &LocalPlayer,
    ) -> Result<Option<bool>, SdkError> {
        let limits = self.right_limit.selected();

        if limits.is_empty() {
            return Ok(None);
        }

        let Some(stack) = player.held_item(env, Hand::Main)? else {
            return Ok(Some(false));
        };

        let kind = stack.kind(env)?;

        Ok(Some(limits.into_iter().any(|limit| match limit {
            RightLimit::Blocks => kind == ItemKind::Block,
            RightLimit::Projectiles => is_projectile(kind),
        })))
    }

    fn inventory_click(
        &mut self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
    ) -> Result<bool, SdkError> {
        let active = self.buttons.contains(Button::Left)
            && self.inventory_click.get()
            && minecraft.is_container_open(env)?
            && minecraft.is_button_held(env, MouseButton::Left)?
            && minecraft.is_shift_held(env)?;

        if !active {
            self.inventory_next = None;

            return Ok(false);
        }

        let now = Instant::now();

        let Some(due) = self.inventory_next else {
            self.inventory_rate = f64::from(self.left.cps.sample());
            self.inventory_next = Some(now + self.left.edge_delay(self.inventory_rate) * 2);

            return Ok(true);
        };

        if now < due {
            return Ok(true);
        }

        if let Some(slot) = minecraft.hovered_slot(env)? {
            minecraft.click_slot(env, player, slot, 0, true)?;
        }

        self.inventory_rate = self.left.drifted(self.inventory_rate);

        let delay = self.left.edge_delay(self.inventory_rate) * 2;

        self.inventory_next = Some(self.left.next_due(due, now, delay));

        Ok(true)
    }

    fn cooldown_hold_duration(&self) -> Duration {
        Duration::from_secs_f64(0.035 + fastrand::f64() * 0.020)
    }

    fn click(
        &mut self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        button: Button,
    ) -> Result<(), SdkError> {
        let mouse_button = button.mouse_button();
        let (settings, _) = self.clicker(button);
        let require_mouse_down = settings.require_mouse_down.get();

        let active = minecraft.is_in_game(env)?
            && (!require_mouse_down || minecraft.is_button_held(env, mouse_button)?);

        let yields_to_player = active
            && match button {
                Button::Left => {
                    (!autoblock::is_active() && player.is_using_item(env)?)
                        || (self.break_blocks.get() && minecraft.is_crosshair_on_block(env)?)
                        || is_aiming_at_bot(env, minecraft)?
                }

                Button::Right => match self.matches_right_limit(env, player)? {
                    Some(matched) => !matched,
                    None => self.allow_item_use.get() && is_holding_usable_item(env, player)?,
                },
            };

        if yields_to_player || !active {
            return self.release(env, minecraft, button);
        }

        let now = Instant::now();

        if button == Button::Right && self.right_cycle.is_none() {
            let since = *self.right_held_since.get_or_insert(now);
            let delay = Duration::from_millis(self.right_start_delay.get().max(0) as u64);

            if now.saturating_duration_since(since) < delay {
                return Ok(());
            }
        }

        if button == Button::Left && self.uses_weapon_cooldown() {
            let cooldown = player.attack_cooldown(env)?;
            let threshold = self.cooldown_threshold.get();
            let hold_duration = self.cooldown_hold_duration();
            let (settings, cycle) = self.clicker(button);
            let jitter_delay = settings.cooldown_jitter_delay();

            let cycle = cycle.get_or_insert_with(|| Cycle {
                down: true,
                next_edge: Some(now + hold_duration),
                rate: 0.0,
            });

            let down = if cycle.down {
                if cycle.next_edge.is_some_and(|edge| now < edge) {
                    return Ok(());
                }

                cycle.down = false;
                cycle.next_edge = None;
                false
            } else {
                if cooldown < threshold {
                    cycle.next_edge = None;
                    return Ok(());
                }

                let ready_at = *cycle.next_edge.get_or_insert_with(|| now + jitter_delay);

                if now < ready_at {
                    return Ok(());
                }

                cycle.down = true;
                cycle.next_edge = Some(now + hold_duration);
                true
            };

            minecraft.press(env, mouse_button, down)?;

            if button == Button::Left && down {
                autoblock::notify_left_click();
                self.jitter();
            }

            return Ok(());
        }

        let (settings, cycle) = self.clicker(button);
        let initial_rate = f64::from(settings.cps.sample());

        let initial_edge = settings.edge_delay(initial_rate);
        let cycle = cycle.get_or_insert_with(|| Cycle {
            down: true,
            next_edge: Some(now + initial_edge),
            rate: initial_rate,
        });

        let edge = cycle.next_edge.unwrap_or(now);

        if now < edge {
            return Ok(());
        }

        let next_rate = settings.drifted(cycle.rate);

        cycle.down = !cycle.down;
        cycle.rate = next_rate;
        cycle.next_edge = Some(settings.next_due(edge, now, settings.edge_delay(next_rate)));

        minecraft.press(env, mouse_button, cycle.down)?;

        if button == Button::Left && cycle.down {
            autoblock::notify_left_click();
            self.jitter();
        }

        Ok(())
    }
}

impl Feature for AutoClickerFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "auto_clicker",
            name: "Auto Clicker",
            category: Category::Combat,
            description: "Automatically clicks for you",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let left = self.buttons.contains(Button::Left);
        let right = self.buttons.contains(Button::Right);
        let cooldown = self.uses_weapon_cooldown();

        settings![
            self.buttons,
            self.left.cps => left && !cooldown; "Left clicker",
            self.left.drift => left && !cooldown && !self.left.is_static(); "Left clicker",
            self.left.jitter => left && (cooldown || !self.left.is_static()); "Left clicker",
            self.left.require_mouse_down => left; "Left clicker",
            self.weapon_cooldown => left && self.supports_weapon_cooldown(); "Left clicker",
            self.cooldown_threshold => cooldown; "Left clicker",
            self.remove_hit_delay => left; "Left clicker",
            self.break_blocks => left; "Left clicker",
            self.inventory_click => left; "Left clicker",
            self.right_start_delay => right; "Right clicker",
            self.right.cps => right; "Right clicker",
            self.right.drift => right && !self.right.is_static(); "Right clicker",
            self.right.jitter => right && !self.right.is_static(); "Right clicker",
            self.right.require_mouse_down => right; "Right clicker",
            self.jitter_aim => left; "Left clicker",
            self.jitter_horizontal => left && self.jitter_aim.get(); "Left clicker",
            self.jitter_vertical => left && self.jitter_aim.get(); "Left clicker",
            self.jitter_silent => left && self.jitter_aim.get(); "Left clicker",
            self.right_limit => right; "Right clicker",
            self.allow_item_use => right; "Right clicker",
        ]
    }

    fn on_tick(&mut self, env: &mut Env) -> Result<(), SdkError> {
        if self.left_cycle.is_some() && self.remove_hit_delay.get() {
            Minecraft::get(env)?.reset_attack_delay(env)?;
        }

        Ok(())
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        for &button in Button::ALL {
            self.release(env, &minecraft, button)?;
        }

        self.tremor = None;

        rotation::cancel(env, Owner::AutoClicker)
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;

        let Some(player) = minecraft.player(env)? else {
            self.left_cycle = None;
            self.right_cycle = None;
            self.right_held_since = None;
            self.tremor = None;
            self.inventory_next = None;
            return Ok(());
        };

        self.inventory_click(env, &minecraft, &player)?;

        for &button in Button::ALL {
            if self.buttons.contains(button) {
                self.click(env, &minecraft, &player, button)?;
            } else {
                self.release(env, &minecraft, button)?;
            }
        }

        self.update_jitter(env, &minecraft, &player)
    }
}

fn snap(value: f32, gcd: f32) -> f32 {
    (value / gcd).round() * gcd
}

fn is_aiming_at_bot(env: &mut Env, minecraft: &Minecraft) -> Result<bool, SdkError> {
    match minecraft.crosshair_entity(env)? {
        Some(entity) => anti_bot::is_bot(env, &entity),
        None => Ok(false),
    }
}

fn is_projectile(kind: ItemKind) -> bool {
    matches!(
        kind,
        ItemKind::Snowball
            | ItemKind::Egg
            | ItemKind::EnderPearl
            | ItemKind::SplashPotion
            | ItemKind::ExperienceBottle
            | ItemKind::WindCharge
    )
}

fn is_holding_usable_item(env: &mut Env, player: &LocalPlayer) -> Result<bool, SdkError> {
    for hand in [Hand::Main, Hand::Off] {
        let Some(stack) = player.held_item(env, hand)? else {
            continue;
        };

        if stack.kind(env)? != ItemKind::Sword && stack.use_duration(env, player)? > 0 {
            return Ok(true);
        }
    }

    Ok(false)
}
