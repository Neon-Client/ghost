use std::sync::Arc;

use jni::Env;
use neon_sdk::{
    Aabb, CrossbowProjectile, Hand, Handle, HudItem, ItemKind, ItemStack, LocalPlayer,
    ProjectileKind, SdkError, Vec3, backend, gui_size,
};
use neon_ui::{Color, Ui};

use crate::{
    feature::{Category, Feature, Listed, Metadata, Toggle, WorldFrame, visual::esp::clip_point},
    game::{
        hud_items::{self, HudItemLayer},
        rotation,
    },
    menu::gui_scale,
    render::Scene,
    settings,
    ui::{
        canvas::{Align, Canvas, Text},
        font::FontFace,
        theme,
    },
};

pub struct TrajectoriesFeature {
    inherit_velocity: Toggle,
    labels: Vec<LandingLabel>,
}

struct LandingLabel {
    ndc_x: f32,
    ndc_y: f32,
    seconds: f64,
}

struct HitTarget {
    id: i32,
    hit_box: Aabb,
    render_box: Aabb,
}

#[derive(Clone, Copy)]
struct Launch {
    speed: f64,
    gravity: f64,
    drag: f64,
    is_arrow: bool,
    inherits_shooter_motion: bool,
    pitch_offset: f32,
}

struct TrajectoryParams {
    start: Vec3,
    velocity: Vec3,
    gravity: f64,
    drag: f64,
    is_arrow: bool,
    shooter_id: Option<i32>,
    projectile_id: Option<i32>,
    line_color: Color,
    hit_color: Color,
    item_stack: Option<Handle>,
    item_offset: [f32; 2],
}

impl TrajectoriesFeature {
    pub fn new() -> Self {
        Self {
            inherit_velocity: Toggle::new("inherit_velocity", "Inherit Velocity", false),
            labels: Vec::new(),
        }
    }
}

impl Feature for TrajectoriesFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "trajectories",
            name: "Trajectories",
            category: Category::Visual,
            description: "Shows projectile trajectories",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.inherit_velocity => is_modern()]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.labels.clear();
        hud_items::set(HudItemLayer::Trajectories, Vec::new());

        Ok(())
    }

    fn on_hud(&mut self, ui: &mut Ui) {
        let labels = std::mem::take(&mut self.labels);

        if labels.is_empty() {
            return;
        }

        let screen = ui.screen_rect();
        let ui_scale = gui_scale(screen.width(), screen.height());
        let mut canvas = Canvas::new(ui.painter(), ui_scale, theme::classic_gradient());

        let width = canvas.size[0];
        let height = canvas.size[1];

        for label in &labels {
            let x = (label.ndc_x * 0.5 + 0.5) * width;
            let y = (0.5 - label.ndc_y * 0.5) * height + 10.0;
            let text = format!("{:.2}s", label.seconds);

            canvas.text(
                Text::new(&text, x, y, 8.0)
                    .face(FontFace::Semibold)
                    .align(Align::Center)
                    .color(Color::WHITE)
                    .shadow(),
            );
        }

        canvas.finish();
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        let local_id = frame.local.id(env)?;
        let partial_tick = frame.camera.partial_tick;
        let held_launch = held_launch(env, &frame.local)?.filter(|launch| launch.speed > 0.0);
        let entities = frame.level.entities(env)?;

        let mut projectiles = Vec::new();

        for entity in &entities {
            let Some(projectile) = entity.projectile(env)? else {
                continue;
            };

            let id = entity.id(env)?;
            let velocity = entity.velocity(env)?;

            if id != local_id && !projectile.grounded && velocity.length_squared() >= 0.001 {
                projectiles.push((
                    id,
                    entity.position(env)?,
                    velocity,
                    projectile,
                    entity.projectile_item(env)?,
                ));
            }
        }

        if held_launch.is_none() && projectiles.is_empty() {
            hud_items::set(HudItemLayer::Trajectories, Vec::new());
            self.labels.clear();

            return Ok(());
        }

        let mut targets = Vec::with_capacity(entities.len());

        for entity in &entities {
            if entity.is_alive(env)? && !entity.is_spectator(env)? {
                let id = entity.id(env)?;
                let pos = entity.position(env)?;
                let prev = entity.previous_position(env)?;

                let delta = Vec3 {
                    x: (prev.x - pos.x) * (1.0 - f64::from(partial_tick)),
                    y: (prev.y - pos.y) * (1.0 - f64::from(partial_tick)),
                    z: (prev.z - pos.z) * (1.0 - f64::from(partial_tick)),
                };
                let bounds = entity.bounding_box(env)?;

                targets.push(HitTarget {
                    id,
                    hit_box: bounds.inflate(0.3),
                    render_box: bounds.offset(delta),
                });
            }
        }

        let [gui_width, gui_height] = gui_size(env)?;

        let item_offset = [-8.0 / gui_width as f32, -10.0 / gui_height as f32];

        let mut labels = Vec::new();
        let mut hud_items = Vec::new();

        if let Some(launch) = held_launch {
            let eye = frame.local.unbobbed_eye_position(env, partial_tick)?;
            let look = rotation::current().unwrap_or(frame.local.rotation(env)?);
            let mut velocity =
                launch_velocity(look.yaw, look.pitch + launch.pitch_offset, launch.speed);

            if is_modern() && self.inherit_velocity.get() && launch.inherits_shooter_motion {
                velocity = velocity + frame.local.inherited_motion(env)?;
            }

            draw_trajectory(
                env,
                frame,
                scene,
                &targets,
                &mut labels,
                &mut hud_items,
                TrajectoryParams {
                    start: eye,
                    velocity,
                    gravity: launch.gravity,
                    drag: launch.drag,
                    is_arrow: launch.is_arrow,
                    shooter_id: Some(local_id),
                    projectile_id: None,
                    line_color: Color::WHITE,
                    hit_color: Color::rgba(255, 255, 255, 120),
                    item_stack: None,
                    item_offset,
                },
            )?;
        }

        for (id, position, velocity, projectile, item_stack) in projectiles {
            let (line_color, hit_color) = projectile_colors(projectile.kind);
            let gravity = match projectile.kind {
                ProjectileKind::Arrow | ProjectileKind::Potion => 0.05,
                ProjectileKind::ExperienceBottle => 0.07,
                ProjectileKind::WindCharge => 0.0,
                ProjectileKind::EnderPearl | ProjectileKind::Other => 0.03,
            };

            draw_trajectory(
                env,
                frame,
                scene,
                &targets,
                &mut labels,
                &mut hud_items,
                TrajectoryParams {
                    start: position,
                    velocity,
                    gravity,
                    drag: 0.99,
                    is_arrow: projectile.kind == ProjectileKind::Arrow,
                    shooter_id: projectile.shooter_id,
                    projectile_id: Some(id),
                    line_color,
                    hit_color,
                    item_stack,
                    item_offset,
                },
            )?;
        }

        hud_items::set(HudItemLayer::Trajectories, hud_items);
        self.labels = labels;

        Ok(())
    }
}

fn draw_trajectory(
    env: &mut Env,
    frame: &WorldFrame,
    scene: &mut Scene,
    targets: &[HitTarget],
    labels: &mut Vec<LandingLabel>,
    hud_items: &mut Vec<HudItem>,
    params: TrajectoryParams,
) -> Result<(), SdkError> {
    let mut current_pos = params.start;
    let mut current_vel = params.velocity;
    let mut hit_target: Option<&HitTarget> = None;
    let mut hit_pos: Option<Vec3> = None;
    let mut flight_ticks = 0.0_f64;

    for tick in 0..300 {
        let next_pos = current_pos + current_vel;
        let block_hit = frame
            .level
            .clip_blocks(env, &frame.local, current_pos, next_pos)?;

        let segment_end = block_hit.unwrap_or(next_pos);

        if let Some((target, position)) = find_entity_hit(
            targets,
            current_pos,
            segment_end,
            params.shooter_id,
            params.projectile_id,
        ) {
            scene
                .line(point(current_pos), point(position))
                .color(params.line_color)
                .draw();
            hit_target = Some(target);
            hit_pos = Some(position);
            flight_ticks = tick as f64 + segment_fraction(current_pos, next_pos, position);
            break;
        }

        if let Some(position) = block_hit {
            scene
                .line(point(current_pos), point(position))
                .color(params.line_color)
                .draw();
            hit_pos = Some(position);
            flight_ticks = tick as f64 + segment_fraction(current_pos, next_pos, position);
            break;
        }

        scene
            .line(point(current_pos), point(next_pos))
            .color(params.line_color)
            .draw();

        current_pos = next_pos;

        let in_water = frame.level.is_liquid(env, current_pos)?;

        current_vel = advance_velocity(
            current_vel,
            params.gravity,
            params.drag,
            params.is_arrow,
            in_water,
        );
    }

    if let Some(hit) = hit_pos {
        if let Some(stack) = params.item_stack {
            let [cx, cy, _, cw] = clip_point(&frame.camera, point(hit));

            let ndc = (cw > 0.001).then_some([cx / cw, cy / cw]);

            if let Some([ndc_x, ndc_y]) = ndc {
                labels.push(LandingLabel {
                    ndc_x,
                    ndc_y,
                    seconds: flight_ticks / 20.0,
                });
            }

            hud_items.push(HudItem {
                position: hit,
                ndc,
                stack: Arc::new(stack),
                offset: params.item_offset,
            });
        }

        let fill = if hit_target.is_some() {
            Color::rgba(255, 0, 0, 120)
        } else {
            params.hit_color
        };
        let [r, g, b, _] = fill.to_array();

        const HIT_BOX_HALF: f64 = 0.25;

        let outline = Color::rgba(r, g, b, 255);
        let marker = Aabb {
            min: Vec3 {
                x: hit.x - HIT_BOX_HALF,
                y: hit.y - HIT_BOX_HALF,
                z: hit.z - HIT_BOX_HALF,
            },
            max: Vec3 {
                x: hit.x + HIT_BOX_HALF,
                y: hit.y + HIT_BOX_HALF,
                z: hit.z + HIT_BOX_HALF,
            },
        };

        scene
            .cuboid(point(marker.min), point(marker.max))
            .fill(fill)
            .outline(outline)
            .draw();

        if let Some(target) = hit_target {
            scene
                .cuboid(point(target.render_box.min), point(target.render_box.max))
                .fill(Color::rgba(255, 0, 0, 50))
                .outline(Color::rgba(255, 0, 0, 255))
                .draw();
        }
    }

    Ok(())
}

fn is_modern() -> bool {
    backend().is_ok_and(|backend| !backend.info().version.is_legacy())
}

fn point(vec: Vec3) -> [f64; 3] {
    [vec.x, vec.y, vec.z]
}

fn projectile_colors(kind: ProjectileKind) -> (Color, Color) {
    match kind {
        ProjectileKind::EnderPearl => (
            Color::rgba(140, 255, 200, 200),
            Color::rgba(140, 255, 200, 120),
        ),
        ProjectileKind::Arrow => (Color::rgba(255, 80, 80, 200), Color::rgba(255, 80, 80, 120)),
        ProjectileKind::WindCharge => (
            Color::rgba(200, 220, 255, 200),
            Color::rgba(200, 220, 255, 120),
        ),

        ProjectileKind::Potion | ProjectileKind::ExperienceBottle | ProjectileKind::Other => {
            (Color::rgba(255, 165, 0, 200), Color::rgba(255, 165, 0, 120))
        }
    }
}

fn held_launch(env: &mut Env, player: &LocalPlayer) -> Result<Option<Launch>, SdkError> {
    for hand in [Hand::Main, Hand::Off] {
        let Some(stack) = player.held_item(env, hand)? else {
            continue;
        };

        if let Some(launch) = launch(env, player, &stack)? {
            return Ok(Some(launch));
        }
    }

    Ok(None)
}

fn launch(
    env: &mut Env,
    player: &LocalPlayer,
    stack: &ItemStack,
) -> Result<Option<Launch>, SdkError> {
    let thrown = Launch {
        speed: 1.5,
        gravity: 0.03,
        drag: 0.99,
        is_arrow: false,
        inherits_shooter_motion: true,
        pitch_offset: 0.0,
    };
    let lobbed_pitch = if is_modern() { 0.0 } else { -20.0 };

    Ok(Some(match stack.kind(env)? {
        ItemKind::Bow => {
            let charged = stack.use_duration(env, player)? - player.item_use_remaining(env)?;
            let charge = charged as f32 / 20.0;
            let power = ((charge * charge + charge * 2.0) / 3.0).min(1.0);

            Launch {
                speed: f64::from(power) * 3.0,
                gravity: 0.05,
                is_arrow: true,
                ..thrown
            }
        }

        ItemKind::Crossbow => match stack.crossbow_projectile(env)? {
            Some(CrossbowProjectile::Firework) => Launch {
                speed: 1.6,
                gravity: 0.0,
                drag: 1.0,
                is_arrow: true,
                inherits_shooter_motion: false,
                ..thrown
            },
            Some(CrossbowProjectile::Arrow) => Launch {
                speed: 3.15,
                gravity: 0.05,
                is_arrow: true,
                inherits_shooter_motion: false,
                ..thrown
            },
            None => return Ok(None),
        },
        ItemKind::Trident => Launch {
            speed: 2.5,
            gravity: 0.05,
            is_arrow: true,
            ..thrown
        },
        ItemKind::SplashPotion => Launch {
            speed: 0.5,
            gravity: 0.05,
            pitch_offset: lobbed_pitch,
            ..thrown
        },
        ItemKind::ExperienceBottle => Launch {
            speed: 0.7,
            gravity: 0.07,
            pitch_offset: lobbed_pitch,
            ..thrown
        },
        ItemKind::WindCharge => Launch {
            gravity: 0.0,
            ..thrown
        },
        ItemKind::Snowball | ItemKind::Egg | ItemKind::EnderPearl => thrown,
        ItemKind::Sword | ItemKind::Block | ItemKind::Other => return Ok(None),
    }))
}

fn launch_velocity(yaw: f32, pitch: f32, speed: f64) -> Vec3 {
    let yaw_rad = f64::from(yaw).to_radians();
    let pitch_rad = f64::from(pitch).to_radians();
    let cos_pitch = pitch_rad.cos();

    let direction = Vec3 {
        x: -yaw_rad.sin() * cos_pitch,
        y: -pitch_rad.sin(),
        z: yaw_rad.cos() * cos_pitch,
    };
    let length = direction.length_squared().sqrt();

    if length == 0.0 {
        Vec3::ZERO
    } else {
        direction.scale(speed / length)
    }
}

fn advance_velocity(
    velocity: Vec3,
    gravity: f64,
    drag: f64,
    is_arrow: bool,
    in_water: bool,
) -> Vec3 {
    let current_drag = if in_water {
        if is_arrow { 0.6 } else { 0.8 }
    } else {
        drag
    };

    Vec3 {
        x: velocity.x * current_drag,
        y: velocity.y * current_drag - gravity,
        z: velocity.z * current_drag,
    }
}

fn find_entity_hit(
    targets: &[HitTarget],
    start: Vec3,
    end: Vec3,
    shooter_id: Option<i32>,
    projectile_id: Option<i32>,
) -> Option<(&HitTarget, Vec3)> {
    let segment_box = Aabb {
        min: Vec3 {
            x: start.x.min(end.x),
            y: start.y.min(end.y),
            z: start.z.min(end.z),
        },
        max: Vec3 {
            x: start.x.max(end.x),
            y: start.y.max(end.y),
            z: start.z.max(end.z),
        },
    };

    let mut closest: Option<(&HitTarget, Vec3, f64)> = None;

    for target in targets {
        if shooter_id == Some(target.id) || projectile_id == Some(target.id) {
            continue;
        }

        if !target.hit_box.intersects(segment_box) {
            continue;
        }

        if let Some(entry) = target.hit_box.ray_entry(start, end) {
            let hit = start.lerp(end, entry);
            let dist_sq = start.distance_squared(hit);

            if closest.is_none_or(|(_, _, best)| dist_sq < best) {
                closest = Some((target, hit, dist_sq));
            }
        }
    }

    closest.map(|(target, hit, _)| (target, hit))
}

fn segment_fraction(start: Vec3, end: Vec3, hit: Vec3) -> f64 {
    let length = start.distance(end);

    if length == 0.0 {
        0.0
    } else {
        (start.distance(hit) / length).min(1.0)
    }
}
