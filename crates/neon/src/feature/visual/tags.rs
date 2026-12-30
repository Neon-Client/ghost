use std::{collections::HashSet, sync::Arc};

use jni::Env;
use neon_sdk::{
    Entity, EquipmentSlot, Handle, HudItem, SdkError, Vec3, clear_hidden_nametags, gui_size,
    set_hidden_nametags,
};
use neon_ui::{Color, Ui};

use crate::{
    feature::{
        Category, Feature, Listed, Metadata, MultiChoice, Toggle, WorldFrame,
        visual::{
            esp::{Target, clip_point, has_2d_box_or_health, project_player_2d_bounds},
            target_display::draw_bar,
        },
    },
    game::hud_items::{self, HudItemLayer},
    menu::gui_scale,
    render::Scene,
    settings,
    ui::{
        canvas::{Align, Canvas, Fill, Text},
        color::{Rgba, rgb, rgba},
        font::FontFace,
        theme,
    },
};

struct TagItem {
    stack: Arc<Handle>,
    count: i32,
    enchantments: Vec<String>,
    durability: Option<f32>,
}

struct ItemInfo {
    lines: Vec<(String, Color)>,
    width: f32,
    height: f32,
}

struct TagEquipment {
    anchor: Vec3,
    anchor_ndc: [f32; 2],
    items: Vec<TagItem>,
}

struct TagEntry {
    ndc_x: f32,
    ndc_y: f32,
    depth: f64,
    above_box: bool,
    name: String,
    health: Option<(f32, f32)>,
    distance: Option<f32>,
    equipment: Option<TagEquipment>,
}

pub struct TagsFeature {
    targets: MultiChoice<Target>,
    invisibles: Toggle,
    show_health: Toggle,
    show_distance: Toggle,
    show_held_item: Toggle,
    show_armor: Toggle,
    show_enchantments: Toggle,
    show_item_count: Toggle,
    show_durability: Toggle,
    background: Toggle,
    entries: Vec<TagEntry>,
    gui_height: f32,
}

impl TagsFeature {
    pub fn new() -> Self {
        Self {
            targets: MultiChoice::new("targets", "Targets", &[Target::Player]),
            invisibles: Toggle::new("invisibles", "Invisibles", true),
            show_health: Toggle::new("show_health", "Health", true),
            show_distance: Toggle::new("show_distance", "Distance", false),
            show_held_item: Toggle::new("show_held_item", "Held Item", true),
            show_armor: Toggle::new("show_armor", "Armor", true),
            show_enchantments: Toggle::new("show_enchantments", "Enchantments", true),
            show_item_count: Toggle::new("show_item_count", "Item Count", true),
            show_durability: Toggle::new("show_durability", "Durability", true),
            background: Toggle::new("background", "Background", true),
            entries: Vec::new(),
            gui_height: 0.0,
        }
    }

    fn equipment(
        &self,
        env: &mut Env,
        entity: &Entity,
        anchor: Vec3,
        frame: &WorldFrame,
    ) -> Result<Option<TagEquipment>, SdkError> {
        let show_held = self.show_held_item.get();
        let show_armor = self.show_armor.get();

        if !show_held && !show_armor {
            return Ok(None);
        }

        let Some(anchor_ndc) = frame.camera.project(anchor) else {
            return Ok(None);
        };

        let show_enchantments = self.show_enchantments.get();
        let show_item_count = self.show_item_count.get();
        let show_durability = self.show_durability.get();
        let mut slots = Vec::with_capacity(5);

        if show_held {
            slots.push(EquipmentSlot::MainHand);
        }

        if show_armor {
            slots.extend([
                EquipmentSlot::Head,
                EquipmentSlot::Chest,
                EquipmentSlot::Legs,
                EquipmentSlot::Feet,
            ]);
        }

        let mut items = Vec::new();

        for slot in slots {
            let Some(stack) = entity.equipment(env, slot)? else {
                continue;
            };

            let count = if show_item_count {
                stack.count(env)?
            } else {
                1
            };
            let enchantments = if show_enchantments {
                stack
                    .enchantments(env)?
                    .into_iter()
                    .filter(|enchantment| enchantment.level > 0)
                    .map(|enchantment| {
                        format!(
                            "{}{}",
                            enchantment_abbreviation(&enchantment.id),
                            enchantment.level
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            };
            let durability = if show_durability {
                stack.durability_ratio(env)?
            } else {
                None
            };

            items.push(TagItem {
                stack: Arc::new(stack.into_handle()),
                count,
                enchantments,
                durability,
            });
        }

        if items.is_empty() {
            return Ok(None);
        }

        Ok(Some(TagEquipment {
            anchor,
            anchor_ndc,
            items,
        }))
    }
}

impl Feature for TagsFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "tags",
            name: "Tags",
            category: Category::Visual,
            description: "Displays name tags above entities",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![
            self.targets,
            self.invisibles,
            self.show_health,
            self.show_distance,
            self.show_held_item,
            self.show_armor,
            self.show_enchantments,
            self.show_item_count,
            self.show_durability,
            self.background,
        ]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.entries.clear();
        clear_hidden_nametags();
        hud_items::set(HudItemLayer::Tags, Vec::new());

        Ok(())
    }

    fn on_hud(&mut self, ui: &mut Ui) {
        let entries = std::mem::take(&mut self.entries);

        if entries.is_empty() {
            hud_items::set(HudItemLayer::Tags, Vec::new());

            return;
        }

        let screen = ui.screen_rect();
        let ui_scale = gui_scale(screen.width(), screen.height());
        let mut canvas = Canvas::new(ui.painter(), ui_scale, theme::classic_gradient());

        let width = canvas.size[0];
        let height = canvas.size[1];

        let draw_bg = self.background.get();
        let blur = theme::blur_enabled();
        let bg_color = rgba(19, 21, 28, if blur { 170 } else { 242 });
        let badge_bg = rgba(34, 38, 50, if blur { 205 } else { 235 });
        let shadow_color = rgba(0, 0, 0, 140);
        let shadow_radius = theme::shadow_radius();
        let name_color = rgba(248, 250, 255, 255);
        let distance_color = rgba(176, 184, 200, 255);
        let enchant_color = rgba(206, 170, 255, 255);
        let curse_color = rgba(255, 96, 96, 255);
        let count_color = rgba(248, 250, 255, 255);
        let icon_size = if self.gui_height > 0.0 {
            16.0 * height / self.gui_height
        } else {
            0.0
        };
        let mut hud_items = Vec::new();

        for entry in &entries {
            let anchor_x = (entry.ndc_x * 0.5 + 0.5) * width;
            let anchor_y =
                (0.5 - entry.ndc_y * 0.5) * height - if entry.above_box { 3.0 } else { 0.0 };

            let dist_str = entry.distance.map(|d| format!("{d:.0}m"));
            let hp_str = entry.health.map(|(hp, _)| format!("{hp:.1}"));

            const BADGE_FONT_SIZE: f32 = 6.0;
            const BADGE_PAD_X: f32 = 2.5;
            const FONT_SIZE: f32 = 7.25;

            let dist_text_w = dist_str.as_deref().map_or(0.0, |s| {
                canvas.text_width(s, FontFace::Medium, BADGE_FONT_SIZE)
            });
            let dist_block_w = if dist_str.is_some() {
                if draw_bg {
                    dist_text_w + BADGE_PAD_X * 2.0
                } else {
                    dist_text_w
                }
            } else {
                0.0
            };
            let name_w = canvas.text_width(&entry.name, FontFace::Semibold, FONT_SIZE);
            let hp_text_w = hp_str.as_deref().map_or(0.0, |s| {
                canvas.text_width(s, FontFace::Semibold, BADGE_FONT_SIZE)
            });
            let hp_block_w = if hp_str.is_some() {
                if draw_bg {
                    hp_text_w + BADGE_PAD_X * 2.0
                } else {
                    hp_text_w
                }
            } else {
                0.0
            };

            let mut total_w = name_w;

            const ELEMENT_GAP: f32 = 2.5;

            if dist_str.is_some() {
                total_w += dist_block_w + ELEMENT_GAP;
            }

            if hp_str.is_some() {
                total_w += ELEMENT_GAP + hp_block_w;
            }

            const PAD_X: f32 = 3.0;

            let left_pad = if dist_str.is_some() && draw_bg {
                2.0
            } else {
                PAD_X
            };
            let right_pad = if hp_str.is_some() && draw_bg {
                2.0
            } else {
                PAD_X
            };

            const TAG_HEIGHT: f32 = 12.0;

            let box_w = total_w + left_pad + right_pad;
            let box_x = anchor_x - box_w * 0.5;
            let box_y = anchor_y - TAG_HEIGHT;

            if draw_bg {
                canvas.fill(
                    Fill::rect(box_x, box_y, box_w, TAG_HEIGHT)
                        .radius(3.5)
                        .color(bg_color)
                        .blur_alpha(if blur { 1.0 } else { 0.0 })
                        .shadow(shadow_radius, shadow_color),
                );
            }

            const BADGE_HEIGHT: f32 = 8.5;

            let mut cursor_x = box_x + left_pad;
            let badge_y = box_y + (TAG_HEIGHT - BADGE_HEIGHT) * 0.5;
            let badge_text_y = badge_y + 1.75;
            let name_y = box_y + 3.0;

            const BADGE_RADIUS: f32 = 2.0;

            if let Some(dist) = &dist_str {
                if draw_bg {
                    canvas.fill(
                        Fill::rect(cursor_x, badge_y, dist_block_w, BADGE_HEIGHT)
                            .radius(BADGE_RADIUS)
                            .color(badge_bg),
                    );
                }

                let mut text = Text::new(
                    dist,
                    cursor_x + if draw_bg { BADGE_PAD_X } else { 0.0 },
                    if draw_bg { badge_text_y } else { name_y + 0.5 },
                    BADGE_FONT_SIZE,
                )
                .face(FontFace::Medium)
                .align(Align::Left)
                .color(distance_color);

                if !draw_bg {
                    text = text.shadow();
                }

                canvas.text(text);
                cursor_x += dist_block_w + ELEMENT_GAP;
            }

            let mut name_text = Text::new(&entry.name, cursor_x, name_y, FONT_SIZE)
                .face(FontFace::Semibold)
                .align(Align::Left)
                .color(name_color);

            if !draw_bg {
                name_text = name_text.shadow();
            }

            canvas.text(name_text);
            cursor_x += name_w;

            if let (Some(hp), Some((_, ratio))) = (&hp_str, entry.health) {
                cursor_x += ELEMENT_GAP;

                let color = health_color(ratio);

                if draw_bg {
                    canvas.fill(
                        Fill::rect(cursor_x, badge_y, hp_block_w, BADGE_HEIGHT)
                            .radius(BADGE_RADIUS)
                            .color(color.with_alpha(36)),
                    );
                }

                let mut text = Text::new(
                    hp,
                    cursor_x + if draw_bg { BADGE_PAD_X } else { 0.0 },
                    if draw_bg { badge_text_y } else { name_y + 0.5 },
                    BADGE_FONT_SIZE,
                )
                .face(FontFace::Semibold)
                .align(Align::Left)
                .color(color);

                if !draw_bg {
                    text = text.shadow();
                }

                canvas.text(text);
            }

            if let Some(equipment) = &entry.equipment
                && icon_size > 0.0
            {
                draw_equipment(
                    &mut canvas,
                    &mut hud_items,
                    equipment,
                    EquipmentStyle {
                        anchor_x,
                        bottom: box_y - 1.5,
                        icon_size,
                        draw_bg,
                        blur,
                        bg_color,
                        badge_bg,
                        shadow_radius,
                        shadow_color,
                        enchant_color,
                        curse_color,
                        count_color,
                    },
                );
            }
        }

        canvas.finish();
        hud_items::set(HudItemLayer::Tags, hud_items);
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        _scene: &mut Scene,
    ) -> Result<(), SdkError> {
        let show_invisibles = self.invisibles.get();
        let show_health = self.show_health.get();
        let show_distance = self.show_distance.get();
        let partial_tick = frame.camera.partial_tick;

        let local_pos = if show_distance {
            Some(frame.local.interpolated_position(env, partial_tick)?)
        } else {
            None
        };

        let mut tags = Vec::new();
        let mut hidden = HashSet::new();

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

            if !self.targets.contains(target) || !entity.is_alive(env)? {
                continue;
            }

            let invisible = entity.is_invisible(env)?;

            if !show_invisibles && invisible {
                continue;
            }

            let is_local = target == Target::LocalPlayer;

            let feet = entity.interpolated_position(env, partial_tick)?;
            let size = entity.size(env)?;
            let depth = feet.distance_squared(frame.camera.position);

            let (ndc_x, ndc_y, above_box) = if has_2d_box_or_health(target, invisible) {
                let Some(bounds) = project_player_2d_bounds(&frame.camera, feet, size) else {
                    continue;
                };

                ((bounds.min_x + bounds.max_x) * 0.5, bounds.max_y, true)
            } else {
                let head = [feet.x, feet.y + f64::from(size.height) + 0.15, feet.z];
                let clip = clip_point(&frame.camera, head);

                if clip[3] <= 0.001 {
                    continue;
                }

                let nx = clip[0] / clip[3];
                let ny = clip[1] / clip[3];

                if nx.abs() > 1.2 || ny.abs() > 1.2 {
                    continue;
                }

                (nx, ny, false)
            };

            let name = entity.display_name(env)?;

            let has_readable = {
                let mut chars = name.chars();
                let mut found = false;

                while let Some(c) = chars.next() {
                    if c == '§' {
                        chars.next();
                        continue;
                    }

                    if !c.is_whitespace() && !c.is_control() {
                        found = true;
                        break;
                    }
                }

                found
            };

            if !has_readable {
                continue;
            }

            let health = if show_health && target.is_living() {
                Some(entity.health_ratio(env)?)
            } else {
                None
            };

            let distance = if !is_local {
                local_pos.map(|origin| feet.distance(origin) as f32)
            } else {
                None
            };

            let equipment = if target.is_living() {
                let anchor = Vec3 {
                    x: feet.x,
                    y: feet.y + f64::from(size.height) + 0.15,
                    z: feet.z,
                };

                self.equipment(env, &entity, anchor, frame)?
            } else {
                None
            };

            hidden.insert(entity.id(env)?);
            tags.push(TagEntry {
                ndc_x,
                ndc_y,
                depth,
                above_box,
                name,
                health,
                distance,
                equipment,
            });
        }

        tags.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        set_hidden_nametags(hidden);
        self.entries = tags;
        self.gui_height = gui_size(env)?[1] as f32;

        Ok(())
    }
}

struct EquipmentStyle {
    anchor_x: f32,
    bottom: f32,
    icon_size: f32,
    draw_bg: bool,
    blur: bool,
    bg_color: Color,
    badge_bg: Color,
    shadow_radius: f32,
    shadow_color: Color,
    enchant_color: Color,
    curse_color: Color,
    count_color: Color,
}

fn draw_equipment(
    canvas: &mut Canvas,
    hud_items: &mut Vec<HudItem>,
    equipment: &TagEquipment,
    style: EquipmentStyle,
) {
    const PAD: f32 = 2.0;
    const SLOT_PAD: f32 = 1.0;
    const SLOT_GAP: f32 = 1.5;
    const INFO_FONT_SIZE: f32 = 5.0;
    const INFO_LINE: f32 = 5.5;
    const INFO_PAD_X: f32 = 1.75;
    const INFO_PAD_Y: f32 = 1.0;
    const INFO_GAP: f32 = 1.0;
    const BAR_GAP: f32 = 1.0;
    const BAR_HEIGHT: f32 = 2.0;

    let width = canvas.size[0];
    let height = canvas.size[1];
    let icon = style.icon_size;
    let slot = icon + SLOT_PAD * 2.0;
    let has_bar = equipment.items.iter().any(|item| item.durability.is_some());

    let slot_h = slot + if has_bar { BAR_GAP + BAR_HEIGHT } else { 0.0 };

    let columns: Vec<ItemInfo> = equipment
        .items
        .iter()
        .map(|item| {
            let count = (item.count > 1).then(|| (item.count.to_string(), style.count_color));
            let lines: Vec<(String, Color)> = count
                .into_iter()
                .chain(item.enchantments.iter().map(|text| {
                    let color = if text.starts_with("Cu") {
                        style.curse_color
                    } else {
                        style.enchant_color
                    };

                    (text.clone(), color)
                }))
                .collect();
            let width = lines
                .iter()
                .map(|(text, _)| canvas.text_width(text, FontFace::Semibold, INFO_FONT_SIZE))
                .fold(0.0, f32::max)
                + if style.draw_bg { INFO_PAD_X * 2.0 } else { 0.0 };
            let height = if lines.is_empty() {
                0.0
            } else {
                lines.len() as f32 * INFO_LINE - (INFO_LINE - INFO_FONT_SIZE)
                    + if style.draw_bg { INFO_PAD_Y * 2.0 } else { 0.0 }
            };

            ItemInfo {
                lines,
                width,
                height,
            }
        })
        .collect();

    let info_h = columns.iter().map(|info| info.height).fold(0.0, f32::max);
    let info_space = if info_h > 0.0 { info_h + INFO_GAP } else { 0.0 };
    let column_w = |info_w: f32| slot.max(info_w);
    let content_w = columns.iter().map(|info| column_w(info.width)).sum::<f32>()
        + SLOT_GAP * (columns.len().saturating_sub(1)) as f32;
    let box_w = content_w + PAD * 2.0;
    let box_h = info_space + slot_h + PAD * 2.0;
    let box_x = style.anchor_x - box_w * 0.5;
    let box_y = style.bottom - box_h;

    if style.draw_bg {
        canvas.fill(
            Fill::rect(box_x, box_y, box_w, box_h)
                .radius(3.5)
                .color(style.bg_color)
                .blur_alpha(if style.blur { 1.0 } else { 0.0 })
                .shadow(style.shadow_radius, style.shadow_color),
        );
    }

    let anchor_screen = [
        equipment.anchor_ndc[0] * 0.5 + 0.5,
        0.5 - equipment.anchor_ndc[1] * 0.5,
    ];
    let slot_y = box_y + PAD + info_space;
    let icon_y = slot_y + SLOT_PAD;
    let mut cursor_x = box_x + PAD;

    for (item, info) in equipment.items.iter().zip(&columns) {
        let center_x = cursor_x + column_w(info.width) * 0.5;
        let slot_x = center_x - slot * 0.5;
        let icon_x = slot_x + SLOT_PAD;

        if style.draw_bg {
            canvas.fill(
                Fill::rect(slot_x, slot_y, slot, slot_h)
                    .radius(2.0)
                    .color(style.badge_bg),
            );
        }

        hud_items.push(HudItem {
            position: equipment.anchor,
            ndc: Some(equipment.anchor_ndc),
            stack: item.stack.clone(),
            offset: [
                icon_x / width - anchor_screen[0],
                icon_y / height - anchor_screen[1],
            ],
        });

        if let Some(ratio) = item.durability {
            draw_bar(
                canvas,
                [icon_x, icon_y + icon + BAR_GAP],
                [icon, BAR_HEIGHT],
                rgba(66, 73, 92, 235),
                ratio,
                health_color(ratio),
            );
        }

        if !info.lines.is_empty() {
            let info_y = slot_y - INFO_GAP - info.height;
            let text_y = if style.draw_bg {
                canvas.fill(
                    Fill::rect(center_x - info.width * 0.5, info_y, info.width, info.height)
                        .radius(2.0)
                        .color(style.badge_bg),
                );

                info_y + INFO_PAD_Y + 0.4
            } else {
                info_y
            };

            for (index, (text, color)) in info.lines.iter().enumerate() {
                let mut label = Text::new(
                    text,
                    center_x,
                    text_y + index as f32 * INFO_LINE,
                    INFO_FONT_SIZE,
                )
                .face(FontFace::Semibold)
                .align(Align::Center)
                .color(*color);

                if !style.draw_bg {
                    label = label.shadow();
                }

                canvas.text(label);
            }
        }

        cursor_x += column_w(info.width) + SLOT_GAP;
    }
}

fn enchantment_abbreviation(id: &str) -> String {
    let short = match id {
        "protection" => "P",
        "fire_protection" => "FP",
        "blast_protection" => "BP",
        "projectile_protection" => "PP",
        "feather_falling" => "FF",
        "thorns" => "T",
        "respiration" => "R",
        "aqua_affinity" => "AA",
        "depth_strider" => "DS",
        "frost_walker" => "FW",
        "soul_speed" => "SS",
        "swift_sneak" => "SN",
        "unbreaking" => "U",
        "mending" => "M",
        "sharpness" => "S",
        "smite" => "Sm",
        "bane_of_arthropods" => "BA",
        "knockback" => "K",
        "fire_aspect" => "FA",
        "looting" => "L",
        "sweeping" | "sweeping_edge" => "SE",
        "efficiency" => "E",
        "silk_touch" => "ST",
        "fortune" => "F",
        "power" => "Pw",
        "punch" => "Pu",
        "flame" => "Fl",
        "infinity" => "I",
        "luck_of_the_sea" => "LS",
        "lure" => "Lu",
        "loyalty" => "Ly",
        "impaling" => "Im",
        "riptide" => "Rt",
        "channeling" => "Ch",
        "multishot" => "MS",
        "quick_charge" => "QC",
        "piercing" => "Pi",
        "density" => "De",
        "breach" => "Br",
        "wind_burst" => "WB",
        "lunge" => "Lg",
        "binding_curse" => "CuB",
        "vanishing_curse" => "CuV",

        other => {
            let mut chars = other.chars().filter(char::is_ascii_alphabetic);

            return match (chars.next(), chars.next()) {
                (Some(a), Some(b)) => format!("{}{b}", a.to_ascii_uppercase()),
                (Some(a), None) => a.to_ascii_uppercase().to_string(),
                _ => "?".to_string(),
            };
        }
    };

    short.to_string()
}

fn health_color(ratio: f32) -> Color {
    let ratio = ratio.clamp(0.0, 1.0);
    let (r, g, b) = if ratio >= 0.5 {
        let t = (ratio - 0.5) * 2.0;
        ((255.0 * (1.0 - t)).round() as i32, 255, 80)
    } else {
        let t = ratio * 2.0;
        (255, (255.0 * t).round() as i32, 80)
    };

    rgb(r, g, b)
}
