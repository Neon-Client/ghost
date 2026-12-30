use jni::Env;
use neon_sdk::{
    Camera, EntityHighlights, EntityType, SdkError, clear_entity_highlights, set_entity_highlights,
};
use neon_ui::{Color, Ui};
use neon_world_render::HighlightConfig;

use crate::{
    feature::{
        self, Category, Choice, ColorPicker, Feature, Listed, Metadata, MultiChoice, Number,
        Toggle, WorldFrame, combat::anti_bot,
    },
    menu::gui_scale,
    options,
    render::Scene,
    settings,
    ui::{
        canvas::{Align, Canvas, Fill, Paint, Text},
        color::{Rgba, rgb, rgba},
        font::FontFace,
        theme,
    },
};

const NEAR_CLIP: f32 = 0.001;

options! {
    pub enum Target {
        LocalPlayer = "Local Player",
        Player = "Player",
        Mobs = "Mobs",
        Animals = "Animals",
        Items = "Items",
    }
}

options! {
    pub enum TwoDComponent {
        Box = "Box",
        HealthBar = "Health Bar",
        ArmorBar = "Armor Bar",
    }
}

options! {
    pub enum GlowPreset {
        Low = "Low",
        Medium = "Medium",
        High = "High",
    }
}

impl Target {
    pub(crate) fn classify(
        env: &mut Env,
        entity: &neon_sdk::Entity,
        frame: &WorldFrame,
    ) -> Result<Option<Self>, SdkError> {
        let entity_type = entity.entity_type(env)?;

        if entity_type == EntityType::Player {
            if entity.is_same(env, &frame.local)? {
                return Ok(frame.camera.third_person.then_some(Self::LocalPlayer));
            }

            if entity.is_spectator(env)? {
                return Ok(None);
            }

            return Ok(Some(Self::Player));
        }

        if entity_type == EntityType::Item {
            return Ok(Some(Self::Items));
        }

        if !entity.is_living(env)? || entity_type == EntityType::ArmorStand {
            return Ok(None);
        }

        Ok(Some(if entity_type.is_animal() {
            Self::Animals
        } else {
            Self::Mobs
        }))
    }

    pub(crate) fn is_living(self) -> bool {
        self != Self::Items
    }
}

impl GlowPreset {
    fn params(self) -> (u32, f32) {
        match self {
            Self::Low => (2, 3.0),
            Self::Medium => (3, 3.0),
            Self::High => (3, 5.0),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct NdcBounds {
    pub(crate) min_x: f32,
    pub(crate) max_x: f32,
    pub(crate) min_y: f32,
    pub(crate) max_y: f32,
}

struct Projected2d {
    bounds: NdcBounds,
    color: Color,
    opacity: f32,
    health: Option<f32>,
    armor: Option<f32>,
}

struct PointerItem {
    dx: f32,
    dz: f32,
    yaw: f32,
    pitch: f32,
    color: Color,
    name: Option<String>,
}

struct FrameData {
    boxes: Vec<Projected2d>,
    pointers: Vec<PointerItem>,
}

pub struct ESPFeature {
    targets: MultiChoice<Target>,
    invisibles: Toggle,
    fov_opacity: Toggle,
    two_d: MultiChoice<TwoDComponent>,
    box_corners: Toggle,
    snap_lines: Toggle,
    high_health_color: ColorPicker,
    low_health_color: ColorPicker,
    bounding_box: Toggle,
    outline: Toggle,
    outline_width: Number<f32>,
    glow: Toggle,
    glow_preset: Choice<GlowPreset>,
    glow_width: Number<f32>,
    glow_cutout: Toggle,
    pointers: Toggle,
    pointers_size: Number<i32>,
    pointers_distance: Number<i32>,
    pointers_names: Toggle,
    players_color: ColorPicker,
    mobs_color: ColorPicker,
    animals_color: ColorPicker,
    items_color: ColorPicker,
    hurt_color: ColorPicker,
    data: FrameData,
}

impl ESPFeature {
    pub fn new() -> Self {
        Self {
            targets: MultiChoice::new("targets", "Targets", &[Target::LocalPlayer, Target::Player]),
            invisibles: Toggle::new("invisibles", "Invisibles", true),
            fov_opacity: Toggle::new("fov_opacity", "FOV Opacity", false),
            two_d: MultiChoice::new("two_d", "Components", &[]),
            box_corners: Toggle::new("box_corners", "Box Corners", false),
            snap_lines: Toggle::new("snap_lines", "Snap Lines", false),
            high_health_color: ColorPicker::new("high_health_color", "High Health", rgb(0, 255, 0)),
            low_health_color: ColorPicker::new("low_health_color", "Low Health", rgb(255, 0, 0)),
            bounding_box: Toggle::new("bounding_box", "Bounding Box", false),
            outline: Toggle::new("outline", "Outline", false),
            outline_width: Number::new("outline_width", "Outline Width", 1.0..=50.0, 1.0).step(0.5),
            glow: Toggle::new("glow", "Glow", false),
            glow_preset: Choice::new("glow_preset", "Glow Preset", GlowPreset::Medium),
            glow_width: Number::new("glow_width", "Glow Width", 1.0..=50.0, 10.0).step(0.5),
            glow_cutout: Toggle::new("glow_cutout", "Glow Cutout", false),
            pointers: Toggle::new("pointers", "Enabled", false),
            pointers_size: Number::new("pointers_size", "Size", 5..=15, 8),
            pointers_distance: Number::new("pointers_distance", "Distance", 50..=250, 120),
            pointers_names: Toggle::new("pointers_names", "Show Names", false),
            players_color: ColorPicker::new("players_color", "Players", rgb(66, 149, 245)),
            mobs_color: ColorPicker::new("mobs_color", "Mobs", rgb(213, 64, 247)),
            animals_color: ColorPicker::new("animals_color", "Animals", rgb(89, 247, 64)),
            items_color: ColorPicker::new("items_color", "Items", rgb(255, 162, 0)),
            hurt_color: ColorPicker::new("hurt_color", "Hurt", rgb(255, 80, 80)),
            data: FrameData {
                boxes: Vec::new(),
                pointers: Vec::new(),
            },
        }
    }

    fn target_color(&self, target: Target) -> Color {
        match target {
            Target::LocalPlayer | Target::Player => self.players_color.get(),
            Target::Mobs => self.mobs_color.get(),
            Target::Animals => self.animals_color.get(),
            Target::Items => self.items_color.get(),
        }
    }
}

impl Feature for ESPFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "esp",
            name: "ESP",
            category: Category::Visual,
            description: "Highlights players and or entities through walls for improved visibility",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        let has_box = self.two_d.contains(TwoDComponent::Box);
        let has_health = self.two_d.contains(TwoDComponent::HealthBar);

        settings![
            self.targets,
            self.invisibles,
            self.fov_opacity,
            self.two_d; "2D",
            self.box_corners => has_box; "2D",
            self.high_health_color => has_health; "2D",
            self.low_health_color => has_health; "2D",
            self.bounding_box; "3D",
            self.snap_lines; "3D",
            self.glow; "Glow",
            self.glow_preset; "Glow",
            self.glow_width; "Glow",
            self.glow_cutout; "Glow",
            self.outline; "Outline",
            self.outline_width; "Outline",
            self.pointers; "Pointers",
            self.pointers_size; "Pointers",
            self.pointers_distance; "Pointers",
            self.pointers_names; "Pointers",
            self.players_color; "Entity Colors",
            self.mobs_color; "Entity Colors",
            self.animals_color; "Entity Colors",
            self.items_color; "Entity Colors",
            self.hurt_color; "Highlight Colors",
        ]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.data.boxes.clear();
        self.data.pointers.clear();
        clear_entity_highlights();

        Ok(())
    }

    fn on_hud(&mut self, ui: &mut Ui) {
        let boxes = std::mem::take(&mut self.data.boxes);
        let pointers = std::mem::take(&mut self.data.pointers);

        if boxes.is_empty() && pointers.is_empty() {
            return;
        }

        let screen = ui.screen_rect();
        let scale = gui_scale(screen.width(), screen.height());
        let mut canvas = Canvas::new(ui.painter(), scale, theme::classic_gradient());

        let width = canvas.size[0];
        let height = canvas.size[1];
        let draw_box = self.two_d.contains(TwoDComponent::Box);
        let corners = self.box_corners.get();
        let high_hp = self.high_health_color.get();
        let low_hp = self.low_health_color.get();

        for entry in &boxes {
            let left = snap((entry.bounds.min_x * 0.5 + 0.5) * width, scale);
            let right = snap((entry.bounds.max_x * 0.5 + 0.5) * width, scale);
            let top = snap((0.5 - entry.bounds.max_y * 0.5) * height, scale);
            let bottom = snap((0.5 - entry.bounds.min_y * 0.5) * height, scale);

            let box_w = right - left;
            let box_h = bottom - top;

            if box_w <= 0.0 || box_h <= 0.0 {
                continue;
            }

            let outline = scale_alpha(rgb(6, 6, 6), entry.opacity);
            let color = scale_alpha(entry.color, entry.opacity);

            if draw_box {
                if corners {
                    let len = snap((box_w * 0.25).min(box_h * 0.5), scale);

                    draw_corners(&mut canvas, [left, top, box_w, box_h], len, 1.5, outline);
                    draw_corners(
                        &mut canvas,
                        [left + 0.5, top + 0.5, box_w - 1.0, box_h - 1.0],
                        (len - 1.0).max(0.5),
                        0.5,
                        color,
                    );
                } else {
                    draw_box_outline(&mut canvas, left, top, box_w, box_h, 1.5, outline);
                    draw_box_outline(
                        &mut canvas,
                        left + 0.5,
                        top + 0.5,
                        box_w - 1.0,
                        box_h - 1.0,
                        0.5,
                        color,
                    );
                }
            }

            if let Some(ratio) = entry.health {
                canvas.fill(
                    Fill::rect(left - 3.0, top, 2.0, box_h)
                        .color(scale_alpha(rgba(6, 6, 6, 150), entry.opacity)),
                );

                let fill_h = (box_h - 1.0) * ratio;

                if fill_h > 0.0 {
                    canvas.fill(
                        Fill::rect(
                            left - 2.5,
                            top + 0.5 + (box_h - 1.0) * (1.0 - ratio),
                            1.0,
                            fill_h,
                        )
                        .color(scale_alpha(high_hp, entry.opacity))
                        .gradient(scale_alpha(low_hp, entry.opacity))
                        .paint(Paint::Vertical),
                    );
                }
            }

            if let Some(ratio) = entry.armor {
                canvas.fill(
                    Fill::rect(left, top + box_h + 1.0, box_w, 2.0)
                        .color(scale_alpha(rgba(6, 6, 6, 150), entry.opacity)),
                );

                let fill_w = (box_w - 1.0) * ratio;

                if fill_w > 0.0 {
                    canvas.fill(
                        Fill::rect(left + 0.5, top + box_h + 1.5, fill_w, 1.0)
                            .color(scale_alpha(rgb(0, 78, 255), entry.opacity))
                            .gradient(scale_alpha(rgb(0, 217, 255), entry.opacity))
                            .paint(Paint::Horizontal),
                    );
                }
            }
        }

        if !pointers.is_empty() {
            let center_x = width * 0.5;
            let center_y = height * 0.5;
            let size = self.pointers_size.get() as f32;
            let distance = self.pointers_distance.get() as f32;

            for pointer in &pointers {
                let angle_deg = pointer.dz.atan2(pointer.dx).to_degrees() - 90.0 - pointer.yaw;
                let angle = angle_deg.to_radians();
                let vertical = (pointer.pitch / 90.0).clamp(0.0, 0.6);
                let tilt = (45.0 * (1.0 + vertical)).to_radians().cos();
                let px = center_x + angle.sin() * distance;

                let py = center_y - angle.cos() * distance * tilt;

                canvas.triangle(
                    px,
                    py,
                    size,
                    angle,
                    pointer.color.with_alpha(255),
                    pointer.color.with_alpha(100),
                );

                if let Some(name) = &pointer.name {
                    canvas.text(
                        Text::new(name, px, py + size * 0.7, 7.0)
                            .face(FontFace::Medium)
                            .align(Align::Center)
                            .color(Color::WHITE)
                            .shadow(),
                    );
                }
            }
        }

        canvas.finish();
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        scene: &mut Scene,
    ) -> Result<(), SdkError> {
        let draw_box = self.two_d.contains(TwoDComponent::Box);
        let draw_health = self.two_d.contains(TwoDComponent::HealthBar);
        let draw_armor = self.two_d.contains(TwoDComponent::ArmorBar);

        let draw_2d = draw_box || draw_health || draw_armor;
        let draw_3d = self.bounding_box.get();
        let draw_snap = self.snap_lines.get();
        let draw_outline = self.outline.get();
        let draw_glow = self.glow.get();

        let draw_shader = draw_outline || draw_glow;
        let draw_pointers = self.pointers.get();

        if !draw_2d && !draw_3d && !draw_snap && !draw_shader && !draw_pointers {
            self.data.boxes.clear();
            self.data.pointers.clear();
            clear_entity_highlights();

            return Ok(());
        }

        let mut highlights = EntityHighlights::default();

        let show_invisibles = self.invisibles.get();
        let use_fov_opacity = self.fov_opacity.get();
        let partial_tick = frame.camera.partial_tick;
        let local_pos = if draw_snap {
            Some(frame.local.interpolated_position(env, partial_tick)?)
        } else {
            None
        };
        let local_rot = if draw_pointers {
            Some(frame.local.rotation(env)?)
        } else {
            None
        };
        let mut boxes = Vec::new();
        let mut pointers = Vec::new();

        let players_only = !self.targets.contains(Target::Mobs)
            && !self.targets.contains(Target::Animals)
            && !self.targets.contains(Target::Items);
        let entities = if players_only {
            frame.level.players(env)?
        } else {
            frame.level.entities(env)?
        };

        for entity in entities {
            let Some(target) = Target::classify(env, &entity, frame)? else {
                continue;
            };

            if !self.targets.contains(target)
                || !entity.is_alive(env)?
                || (!show_invisibles && entity.is_invisible(env)?)
                || anti_bot::is_bot(env, &entity)?
            {
                continue;
            }

            let is_local = target == Target::LocalPlayer;
            let is_living = target.is_living();
            let color = if is_living && entity.hurt_time(env)?.remaining > 0 {
                self.hurt_color.get()
            } else {
                self.target_color(target)
            };
            let feet = entity.interpolated_position(env, partial_tick)?;
            let size = entity.size(env)?;
            let half = f64::from(size.width) / 2.0;
            let height = f64::from(size.height);

            let opacity = if use_fov_opacity {
                screen_center_opacity(&frame.camera, [feet.x, feet.y + height * 0.5, feet.z])
            } else {
                1.0
            };
            let faded = scale_alpha(color, opacity);

            if draw_shader {
                highlights.insert(entity.id(env)?, pack_argb(faded));
            }

            if draw_3d {
                let min = [feet.x - half - 0.14, feet.y - 0.07, feet.z - half - 0.14];
                let max = [
                    feet.x + half + 0.14,
                    feet.y + height + 0.21,
                    feet.z + half + 0.14,
                ];

                scene
                    .cuboid(min, max)
                    .fill(scale_alpha(color.with_alpha(45), opacity))
                    .outline(faded)
                    .draw();
            }

            if draw_snap
                && !is_local
                && let Some(origin) = local_pos
            {
                scene
                    .line([origin.x, origin.y, origin.z], [feet.x, feet.y, feet.z])
                    .color(faded)
                    .draw();
            }

            let bounds_2d = if draw_2d || draw_pointers {
                let min = [feet.x - half - 0.07, feet.y - 0.01, feet.z - half - 0.07];
                let max = [
                    feet.x + half + 0.07,
                    feet.y + height + 0.15,
                    feet.z + half + 0.07,
                ];

                project_aabb(&frame.camera, min, max)
            } else {
                None
            };

            if draw_2d && let Some(bounds) = bounds_2d {
                let health = if draw_health && is_living {
                    Some(entity.health_ratio(env)?.1)
                } else {
                    None
                };

                let armor = if draw_armor && is_living {
                    let value = entity.armor(env)?;

                    Some((value as f32 / 20.0).clamp(0.0, 1.0))
                } else {
                    None
                };

                boxes.push(Projected2d {
                    bounds,
                    color,
                    opacity,
                    health,
                    armor,
                });
            }

            if draw_pointers
                && !is_local
                && bounds_2d.is_none()
                && let Some(rot) = local_rot
            {
                let name = if self.pointers_names.get() {
                    entity.name(env).ok()
                } else {
                    None
                };

                pointers.push(PointerItem {
                    dx: (feet.x - frame.camera.position.x) as f32,
                    dz: (feet.z - frame.camera.position.z) as f32,
                    yaw: rot.yaw,
                    pitch: rot.pitch,
                    color,
                    name,
                });
            }
        }

        self.data.boxes = boxes;
        self.data.pointers = pointers;
        set_entity_highlights(highlights);

        Ok(())
    }
}

fn pack_argb(color: Color) -> u32 {
    ((color.alpha_i().clamp(0, 255) as u32) << 24)
        | ((color.red().clamp(0, 255) as u32) << 16)
        | ((color.green().clamp(0, 255) as u32) << 8)
        | (color.blue().clamp(0, 255) as u32)
}

fn snap(value: f32, scale: f32) -> f32 {
    (value * scale).round() / scale
}

fn draw_box_outline(
    canvas: &mut Canvas,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    thickness: f32,
    color: Color,
) {
    let inner_h = (height - thickness * 2.0).max(0.0);

    canvas.fill(Fill::rect(x, y, width, thickness).color(color));
    canvas.fill(Fill::rect(x, y + height - thickness, width, thickness).color(color));
    canvas.fill(Fill::rect(x, y + thickness, thickness, inner_h).color(color));
    canvas.fill(Fill::rect(x + width - thickness, y + thickness, thickness, inner_h).color(color));
}

fn draw_corners(
    canvas: &mut Canvas,
    [x, y, width, height]: [f32; 4],
    length: f32,
    thickness: f32,
    color: Color,
) {
    let leg = (length - thickness).max(0.0);

    canvas.fill(Fill::rect(x, y, length, thickness).color(color));
    canvas.fill(Fill::rect(x, y + thickness, thickness, leg).color(color));

    canvas.fill(Fill::rect(x + width - length, y, length, thickness).color(color));
    canvas.fill(Fill::rect(x + width - thickness, y + thickness, thickness, leg).color(color));

    canvas.fill(Fill::rect(x, y + height - thickness, length, thickness).color(color));
    canvas.fill(Fill::rect(x, y + height - length, thickness, leg).color(color));

    canvas.fill(
        Fill::rect(
            x + width - length,
            y + height - thickness,
            length,
            thickness,
        )
        .color(color),
    );
    canvas
        .fill(Fill::rect(x + width - thickness, y + height - length, thickness, leg).color(color));
}

fn scale_alpha(color: Color, opacity: f32) -> Color {
    color.with_alpha((color.alpha_i() as f32 * opacity.clamp(0.0, 1.0)).round() as i32)
}

pub(crate) fn clip_point(camera: &Camera, point: [f64; 3]) -> [f32; 4] {
    let x = (point[0] - camera.position.x) as f32;
    let y = (point[1] - camera.position.y) as f32;
    let z = (point[2] - camera.position.z) as f32;
    let matrix = &camera.view_projection;

    [
        matrix[0] * x + matrix[4] * y + matrix[8] * z + matrix[12],
        matrix[1] * x + matrix[5] * y + matrix[9] * z + matrix[13],
        matrix[2] * x + matrix[6] * y + matrix[10] * z + matrix[14],
        matrix[3] * x + matrix[7] * y + matrix[11] * z + matrix[15],
    ]
}

pub(crate) fn highlight_config() -> HighlightConfig {
    feature::with_enabled::<ESPFeature, _>(|esp| {
        let (glow_iterations, glow_offset) = esp.glow_preset.get().params();

        HighlightConfig {
            outline: esp.outline.get(),
            outline_width: esp.outline_width.get(),
            glow: esp.glow.get(),
            glow_width: esp.glow_width.get(),
            glow_iterations,
            glow_offset,
            glow_cutout: esp.glow_cutout.get(),
        }
    })
    .unwrap_or_default()
}

pub(crate) fn has_2d_box_or_health(target: Target, invisible: bool) -> bool {
    feature::with_enabled::<ESPFeature, _>(|esp| {
        if !esp.two_d.contains(TwoDComponent::Box) && !esp.two_d.contains(TwoDComponent::HealthBar)
        {
            return false;
        }

        esp.targets.contains(target) && (esp.invisibles.get() || !invisible)
    })
    .unwrap_or(false)
}

pub(crate) fn project_player_2d_bounds(
    camera: &Camera,
    feet: neon_sdk::Vec3,
    size: neon_sdk::Size,
) -> Option<NdcBounds> {
    let half = f64::from(size.width) / 2.0;
    let height = f64::from(size.height);
    let min = [feet.x - half - 0.07, feet.y - 0.01, feet.z - half - 0.07];

    let max = [
        feet.x + half + 0.07,
        feet.y + height + 0.15,
        feet.z + half + 0.07,
    ];

    project_aabb(camera, min, max)
}

fn lerp_clip(from: [f32; 4], to: [f32; 4], t: f32) -> [f32; 4] {
    std::array::from_fn(|axis| from[axis] + (to[axis] - from[axis]) * t)
}

pub(crate) fn project_aabb(camera: &Camera, min: [f64; 3], max: [f64; 3]) -> Option<NdcBounds> {
    let corners = [
        clip_point(camera, [min[0], min[1], min[2]]),
        clip_point(camera, [max[0], min[1], min[2]]),
        clip_point(camera, [min[0], max[1], min[2]]),
        clip_point(camera, [max[0], max[1], min[2]]),
        clip_point(camera, [min[0], min[1], max[2]]),
        clip_point(camera, [max[0], min[1], max[2]]),
        clip_point(camera, [min[0], max[1], max[2]]),
        clip_point(camera, [max[0], max[1], max[2]]),
    ];

    let mut min_x = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_y = f32::NEG_INFINITY;

    const AABB_EDGES: [(usize, usize); 12] = [
        (0, 1),
        (2, 3),
        (4, 5),
        (6, 7),
        (0, 2),
        (1, 3),
        (4, 6),
        (5, 7),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];

    for (start, end) in AABB_EDGES {
        let mut a = corners[start];
        let mut b = corners[end];

        if a[3] < NEAR_CLIP && b[3] < NEAR_CLIP {
            continue;
        }

        if a[3] < NEAR_CLIP {
            a = lerp_clip(a, b, (NEAR_CLIP - a[3]) / (b[3] - a[3]));
        } else if b[3] < NEAR_CLIP {
            b = lerp_clip(b, a, (NEAR_CLIP - b[3]) / (a[3] - b[3]));
        }

        for point in [a, b] {
            let x = point[0] / point[3];
            let y = point[1] / point[3];

            min_x = min_x.min(x);
            max_x = max_x.max(x);
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
    }

    if !min_x.is_finite() || max_x < -1.0 || min_x > 1.0 || max_y < -1.0 || min_y > 1.0 {
        return None;
    }

    Some(NdcBounds {
        min_x,
        max_x,
        min_y,
        max_y,
    })
}

fn screen_center_opacity(camera: &Camera, point: [f64; 3]) -> f32 {
    let clip = clip_point(camera, point);

    const MIN_FOV_OPACITY: f32 = 0.1;

    if clip[3] < NEAR_CLIP {
        return MIN_FOV_OPACITY;
    }

    let nx = clip[0] / clip[3];
    let ny = clip[1] / clip[3];

    let distance = (nx * nx + ny * ny).sqrt().clamp(0.0, 1.0);
    let falloff = distance * distance * (3.0 - 2.0 * distance);

    1.0 - (1.0 - MIN_FOV_OPACITY) * falloff
}
