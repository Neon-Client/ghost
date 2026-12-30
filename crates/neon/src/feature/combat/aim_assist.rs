use std::time::{Duration, Instant};

use jni::Env;
use neon_sdk::{
    Aabb, Entity, EntityType, LocalPlayer, Minecraft, MouseButton, Rotation, SdkError, Vec3,
    backend,
};
use neon_ui::{Color, Ui};

use crate::{
    feature::{
        Category, Choice, ColorPicker, Feature, Listed, Metadata, MultiChoice, Number, Toggle,
        Unit, WorldFrame,
    },
    game::rotation::{self, Owner},
    options,
    render::Scene,
    settings,
};

const LEGACY_COLLISION_BORDER: f64 = 0.1;

const AIM_INSET: f64 = 0.05;

options! {
    pub enum TargetKind {
        Players = "Players",
        Monsters = "Monsters",
        Animals = "Animals",
        Team = "Team",
    }
}

options! {
    pub enum AimPoint {
        Closest = "Closest",
        Crosshair = "Crosshair",
        Center = "Center",
        Head = "Head",
    }
}

pub struct AimAssistFeature {
    aim_point: Choice<AimPoint>,
    range: Number<f64>,
    fov: Number<i32>,
    horizontal_speed: Number<i32>,
    vertical_speed: Number<i32>,
    silent: Toggle,
    require_mouse_down: Toggle,
    ignore_invisible: Toggle,
    targets: MultiChoice<TargetKind>,
    fov_circle: Toggle,
    highlight_target: Toggle,
    fov_circle_color: ColorPicker,
    highlight_color: ColorPicker,
    randomize: Toggle,
    horizontal_offset: Number<f64>,
    vertical_offset: Number<f64>,
    speed_variation: Number<i32>,
    state: State,
}

struct State {
    target_id: Option<i32>,
    focal_y: Option<f32>,
    wander: Wanders,
}

#[derive(Default)]
struct Wanders {
    horizontal_offset: Wander,
    vertical_offset: Wander,
    horizontal_speed: Wander,
    vertical_speed: Wander,
}

#[derive(Default)]
struct Wander {
    from: f64,
    to: f64,
    started: Option<Instant>,
    duration: Duration,
}

#[derive(Clone, Copy, Default)]
struct Offset {
    horizontal: f64,
    vertical: f64,
}

struct Target {
    id: i32,
    desired: Rotation,
    angle: f32,
}

impl AimAssistFeature {
    pub fn new() -> Self {
        Self {
            aim_point: Choice::new("aim_point", "Aim point", AimPoint::Closest).description(
                "Closest aims at the point of the hitbox nearest your eyes for the most reach. \
                 Crosshair aims at the point of the hitbox nearest where you are looking",
            ),
            range: Number::new("range", "Range", 1.0..=8.0, 4.5).step(0.1),
            fov: Number::new("fov", "FOV", 5..=360, 60).unit(Unit::Degrees),
            horizontal_speed: Number::new("horizontal_speed", "Horizontal speed", 0..=180, 30)
                .unit(Unit::Degrees)
                .description(
                    "Most it corrects horizontally per second. The same at any distance from the \
                     target, so moving your mouse faster than this always wins",
                ),
            vertical_speed: Number::new("vertical_speed", "Vertical speed", 0..=180, 15)
                .unit(Unit::Degrees)
                .description(
                    "Most it corrects vertically per second. The same at any distance from the \
                     target, so moving your mouse faster than this always wins",
                ),
            silent: Toggle::new("silent", "Silent", false),
            require_mouse_down: Toggle::new("only_while_clicking", "Require mouse down", true),
            ignore_invisible: Toggle::new("ignore_invisible", "Ignore invisible", true),
            targets: MultiChoice::new("targets", "Targets", &[TargetKind::Players])
                .required()
                .description(
                    "Which entities to aim at. Team also aims at players on your own team, \
                     who are skipped otherwise",
                ),
            fov_circle: Toggle::new("fov_circle", "Show FOV circle", false),
            highlight_target: Toggle::new("highlight_target", "Highlight target", false),
            fov_circle_color: ColorPicker::new(
                "fov_circle_color",
                "FOV circle color",
                Color::WHITE,
            ),
            highlight_color: ColorPicker::new("highlight_color", "Highlight color", Color::WHITE),
            randomize: Toggle::new("randomize", "Randomize", false),
            horizontal_offset: Number::new(
                "random_horizontal_offset",
                "Horizontal offset",
                0.0..=0.5,
                0.15,
            )
            .step(0.01)
            .description(
                "How far left and right the aim point drifts across the hitbox, in blocks",
            ),
            vertical_offset: Number::new(
                "random_vertical_offset",
                "Vertical offset",
                0.0..=1.0,
                0.25,
            )
            .step(0.01)
            .description("How far up and down the aim point drifts across the hitbox, in blocks"),
            speed_variation: Number::new("random_speed", "Speed variation", 0..=100, 30)
                .unit(Unit::Percentage)
                .description("How much the horizontal and vertical speeds drift up and down"),
            state: State {
                target_id: None,
                focal_y: None,
                wander: Wanders::default(),
            },
        }
    }

    pub fn target_id(&self) -> Option<i32> {
        self.state.target_id
    }

    fn find_target(
        &self,
        env: &mut Env,
        minecraft: &Minecraft,
        player: &LocalPlayer,
        camera_rotation: Rotation,
        aim_rotation: Rotation,
        offset: Offset,
    ) -> Result<Option<Target>, SdkError> {
        let Some(level) = minecraft.level(env)? else {
            return Ok(None);
        };

        let eye = player.eye_position(env)?;
        let look = aim_rotation.look_vector();
        let range = self.range.get();
        let range_squared = range * range;
        let max_half_fov = (self.fov.get() as f32) * 0.5;
        let aim_point = self.aim_point.get();
        let ignore_invisible = self.ignore_invisible.get();
        let border = if backend()?.info().version.is_legacy() {
            LEGACY_COLLISION_BORDER
        } else {
            0.0
        };

        let candidates = if self.targets.contains(TargetKind::Monsters)
            || self.targets.contains(TargetKind::Animals)
        {
            level.entities(env)?
        } else {
            level.players(env)?
        };

        let mut best: Option<Target> = None;

        for candidate in candidates {
            if !self.is_valid_target(env, player, &candidate, ignore_invisible)? {
                continue;
            }

            let bounds = candidate.bounding_box(env)?.inflate(border);

            if bounds.distance_squared(eye) > range_squared {
                continue;
            }

            let point = offset_point(
                aim_point_for(aim_point, bounds, eye, look),
                bounds,
                eye,
                offset,
            );
            let desired = Rotation::to(eye, point);
            let angle = camera_rotation.fov_to(desired);

            if max_half_fov < 180.0 && angle > max_half_fov {
                continue;
            }

            if best.as_ref().is_none_or(|current| angle < current.angle) {
                best = Some(Target {
                    id: candidate.id(env)?,
                    desired,
                    angle,
                });
            }
        }

        Ok(best)
    }

    fn is_valid_target(
        &self,
        env: &mut Env,
        player: &LocalPlayer,
        candidate: &Entity,
        ignore_invisible: bool,
    ) -> Result<bool, SdkError> {
        if !candidate.is_valid_target(env, player)? {
            return Ok(false);
        }

        if ignore_invisible && candidate.is_invisible(env)? {
            return Ok(false);
        }

        if super::anti_bot::is_bot(env, candidate)? {
            return Ok(false);
        }

        let kind = candidate.entity_type(env)?;

        if kind == EntityType::Player {
            return Ok(if candidate.is_teammate(env, player)? {
                self.targets.contains(TargetKind::Team)
            } else {
                self.targets.contains(TargetKind::Players)
            });
        }

        if kind == EntityType::ArmorStand {
            return Ok(false);
        }

        Ok(if kind.is_animal() {
            self.targets.contains(TargetKind::Animals)
        } else {
            self.targets.contains(TargetKind::Monsters)
        })
    }
}

impl Feature for AimAssistFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "aim_assist",
            name: "Aim Assist",
            category: Category::Combat,
            description: "Assists aiming toward nearby targets",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.aim_point,
            self.range,
            self.fov,
            self.horizontal_speed,
            self.vertical_speed,
            self.randomize,
            self.horizontal_offset => self.randomize.get(),
            self.vertical_offset => self.randomize.get(),
            self.speed_variation => self.randomize.get(),
            self.silent,
            self.require_mouse_down,
            self.ignore_invisible,
            self.targets,
            self.fov_circle,
            self.highlight_target,
            self.fov_circle_color => self.fov_circle.get(),
            self.highlight_color => self.highlight_target.get(),
        ]
    }

    fn on_disable(&mut self, env: &mut Env) -> Result<(), SdkError> {
        self.state.target_id = None;
        self.state.focal_y = None;

        rotation::cancel(env, Owner::AimAssist)
    }

    fn on_frame(&mut self, env: &mut Env) -> Result<(), SdkError> {
        let minecraft = Minecraft::get(env)?;
        let Some(player) = minecraft.player(env)? else {
            self.state.target_id = None;
            rotation::release(Owner::AimAssist);
            return Ok(());
        };

        let mut horizontal = self.horizontal_speed.get() as f32;
        let mut vertical = self.vertical_speed.get() as f32;
        let mut offset = Offset::default();

        if self.randomize.get() {
            let now = Instant::now();
            let wander = &mut self.state.wander;
            let variation = f64::from(self.speed_variation.get()) / 100.0;

            offset = Offset {
                horizontal: wander.horizontal_offset.sample(now) * self.horizontal_offset.get(),
                vertical: wander.vertical_offset.sample(now) * self.vertical_offset.get(),
            };
            horizontal *= (1.0 + wander.horizontal_speed.sample(now) * variation).max(0.0) as f32;
            vertical *= (1.0 + wander.vertical_speed.sample(now) * variation).max(0.0) as f32;
        }

        let active = (horizontal > 0.0 || vertical > 0.0)
            && minecraft.is_in_game(env)?
            && player.is_alive(env)?
            && (!self.require_mouse_down.get()
                || minecraft.is_button_held(env, MouseButton::Left)?);

        if !active {
            self.state.target_id = None;
            rotation::release(Owner::AimAssist);
            return Ok(());
        }

        let camera_rotation = player.rotation(env)?;
        let silent = self.silent.get();

        let aim_rotation = if silent {
            rotation::current().unwrap_or(camera_rotation)
        } else {
            camera_rotation
        };

        let Some(target) = self.find_target(
            env,
            &minecraft,
            &player,
            camera_rotation,
            aim_rotation,
            offset,
        )?
        else {
            self.state.target_id = None;
            rotation::release(Owner::AimAssist);
            return Ok(());
        };

        let target_changed = self.state.target_id.replace(target.id) != Some(target.id);

        rotation::to(Owner::AimAssist, target.desired)
            .silent(silent)
            .speed(horizontal, vertical)
            .linear(true)
            .reset_pending(target_changed)
            .apply();

        Ok(())
    }

    fn on_hud(&mut self, ui: &mut Ui) {
        let Some(focal_y) = self.state.focal_y.take() else {
            return;
        };

        if !self.fov_circle.get() {
            return;
        }

        let screen = ui.screen_rect();
        let Some(radius) = fov_circle_radius(self.fov.get() as f32, focal_y, screen.height())
        else {
            return;
        };

        if radius > screen.width().hypot(screen.height()) {
            return;
        }

        ui.painter()
            .circle_stroke(screen.center(), radius, 1.25, self.fov_circle_color.get());
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        if self.fov_circle.get() {
            let matrix = &frame.camera.view_projection;
            let focal_y =
                (matrix[1] * matrix[1] + matrix[5] * matrix[5] + matrix[9] * matrix[9]).sqrt();

            self.state.focal_y = (focal_y.is_finite() && focal_y > 0.0).then_some(focal_y);
        } else {
            self.state.focal_y = None;
        }

        if self.highlight_target.get()
            && let Some(target_id) = self.state.target_id
            && let Some(entity) = frame.level.entity(env, target_id)?
            && entity.is_alive(env)?
        {
            let feet = entity.interpolated_position(env, frame.camera.partial_tick)?;
            let bounds = Aabb::around(feet, entity.size(env)?);

            scene
                .cuboid(
                    [bounds.min.x, bounds.min.y, bounds.min.z],
                    [bounds.max.x, bounds.max.y, bounds.max.z],
                )
                .color(self.highlight_color.get())
                .draw();
        }

        Ok(())
    }
}

fn fov_circle_radius(fov_degrees: f32, focal_y: f32, screen_height: f32) -> Option<f32> {
    let half_fov = fov_degrees * 0.5;

    if half_fov <= 0.0 || half_fov >= 89.5 || focal_y <= 0.0 || screen_height <= 0.0 {
        return None;
    }

    let radius = half_fov.to_radians().tan() * focal_y * (screen_height * 0.5);

    (radius.is_finite() && radius > 0.0).then_some(radius)
}

fn aim_point_for(mode: AimPoint, bounds: Aabb, eye: Vec3, look: Vec3) -> Vec3 {
    match mode {
        AimPoint::Closest => inset_by(bounds, AIM_INSET).closest_point(eye),

        AimPoint::Crosshair => {
            let inset = inset_aabb(bounds, 0.1);
            let depth = (bounds.center() - eye).dot(look).max(0.0);
            let ray_point = eye + look.scale(depth);

            inset.closest_point(ray_point)
        }

        AimPoint::Center => bounds.center(),

        AimPoint::Head => {
            let center = bounds.center();

            Vec3 {
                x: center.x,
                y: bounds.min.y + (bounds.max.y - bounds.min.y) * 0.85,
                z: center.z,
            }
        }
    }
}

impl Wander {
    fn sample(&mut self, now: Instant) -> f64 {
        let started = *self.started.get_or_insert_with(|| {
            self.to = random_unit();
            now
        });
        let elapsed = now.saturating_duration_since(started);

        if elapsed >= self.duration {
            self.from = self.to;
            self.to = random_unit();
            self.started = Some(now);
            self.duration = Duration::from_millis(fastrand::u64(250..=700));

            return self.from;
        }

        let progress = elapsed.as_secs_f64() / self.duration.as_secs_f64();
        let eased = progress * progress * (3.0 - 2.0 * progress);

        self.from + (self.to - self.from) * eased
    }
}

fn random_unit() -> f64 {
    fastrand::f64() * 2.0 - 1.0
}

fn offset_point(point: Vec3, bounds: Aabb, eye: Vec3, offset: Offset) -> Vec3 {
    if offset.horizontal == 0.0 && offset.vertical == 0.0 {
        return point;
    }

    let towards = Vec3 {
        y: 0.0,
        ..point - eye
    };
    let length = towards.horizontal_length();

    let side = if length > 1.0E-6 {
        Vec3 {
            x: -towards.z / length,
            y: 0.0,
            z: towards.x / length,
        }
    } else {
        Vec3::ZERO
    };
    let shifted = point
        + side.scale(offset.horizontal)
        + Vec3 {
            y: offset.vertical,
            ..Vec3::ZERO
        };

    inset_by(bounds, AIM_INSET).closest_point(shifted)
}

fn inset_by(bounds: Aabb, amount: f64) -> Aabb {
    let center = bounds.center();
    let shrink = |low: f64, high: f64, middle: f64| {
        if high - low > amount * 2.0 {
            (low + amount, high - amount)
        } else {
            (middle, middle)
        }
    };

    let (min_x, max_x) = shrink(bounds.min.x, bounds.max.x, center.x);
    let (min_y, max_y) = shrink(bounds.min.y, bounds.max.y, center.y);
    let (min_z, max_z) = shrink(bounds.min.z, bounds.max.z, center.z);

    Aabb {
        min: Vec3 {
            x: min_x,
            y: min_y,
            z: min_z,
        },
        max: Vec3 {
            x: max_x,
            y: max_y,
            z: max_z,
        },
    }
}

fn inset_aabb(bounds: Aabb, ratio: f64) -> Aabb {
    let margin = (bounds.max - bounds.min).scale(ratio);

    Aabb {
        min: bounds.min + margin,
        max: bounds.max - margin,
    }
}
