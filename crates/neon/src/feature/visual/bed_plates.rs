use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

use jni::Env;
use neon_sdk::{
    Bed, BlockKind, BlockPos, BlockState, Chunk, Handle, HudItem, Level, SdkError, Vec3, gui_size,
};
use neon_ui::Ui;

use crate::{
    feature::{Category, Feature, Listed, Metadata, Toggle, WorldFrame},
    game::hud_items::{self, HudItemLayer},
    menu::gui_scale,
    render::Scene,
    settings,
    ui::{
        canvas::{Canvas, Fill},
        color::rgba,
        theme,
    },
};

struct Defense {
    name: String,
    stack: Arc<Handle>,
}

struct Plate {
    position: Vec3,
    stacks: Vec<Arc<Handle>>,
}

struct Panel {
    plate: usize,
    ndc: [f32; 2],
    depth: f64,
}

#[derive(Default)]
struct Scan {
    chunks: Vec<Chunk>,
    beds: Vec<Bed>,
    plates: Vec<Plate>,
    started: Option<Instant>,
    running: bool,
}

pub struct BedPlatesFeature {
    background: Toggle,
    level: Option<Level>,
    scan: Scan,
    defenses: HashMap<BlockState, Option<Arc<Defense>>>,
    plates: Vec<Plate>,
    panels: Vec<Panel>,
    gui_height: f32,
}

impl BedPlatesFeature {
    pub fn new() -> Self {
        Self {
            background: Toggle::new("background", "Background", true),
            level: None,
            scan: Scan::default(),
            defenses: HashMap::new(),
            plates: Vec::new(),
            panels: Vec::new(),
            gui_height: 0.0,
        }
    }

    fn reset(&mut self) {
        self.level = None;
        self.scan = Scan::default();
        self.plates.clear();
        self.panels.clear();
    }

    fn advance_scan(&mut self, env: &mut Env, level: &Level) -> Result<(), SdkError> {
        let deadline = Instant::now() + Duration::from_micros(300);

        if !self.scan.running {
            if self
                .scan
                .started
                .is_some_and(|started| started.elapsed() < Duration::from_millis(500))
            {
                return Ok(());
            }

            self.scan = Scan {
                chunks: level.chunks(env)?,
                started: Some(Instant::now()),
                running: true,
                ..Scan::default()
            };
        }

        loop {
            if let Some(chunk) = self.scan.chunks.pop() {
                self.scan.beds.extend(chunk.beds(env)?);
            } else if let Some(bed) = self.scan.beds.pop() {
                let stacks = self.protection(env, level, bed)?;

                if !stacks.is_empty() {
                    self.scan.plates.push(Plate {
                        position: Vec3 {
                            x: f64::from(bed.head.x + bed.foot.x) / 2.0 + 0.5,
                            y: f64::from(bed.head.y) + 1.25,
                            z: f64::from(bed.head.z + bed.foot.z) / 2.0 + 0.5,
                        },
                        stacks,
                    });
                }
            } else {
                self.plates = std::mem::take(&mut self.scan.plates);
                self.scan.running = false;

                return Ok(());
            }

            if Instant::now() >= deadline {
                return Ok(());
            }
        }
    }

    fn protection(
        &mut self,
        env: &mut Env,
        level: &Level,
        bed: Bed,
    ) -> Result<Vec<Arc<Handle>>, SdkError> {
        let mut pending: VecDeque<BlockPos> = bed
            .head
            .neighbors()
            .into_iter()
            .chain(bed.foot.neighbors())
            .collect();
        let mut visited = HashSet::new();
        let mut layers: HashMap<String, (i32, Arc<Handle>)> = HashMap::new();

        while let Some(position) = pending.pop_front() {
            if !visited.insert(position) {
                continue;
            }

            let distance = position
                .chebyshev_distance(bed.head)
                .min(position.chebyshev_distance(bed.foot));

            if position.y < bed.head.y || distance == 0 || distance > 4 {
                continue;
            }

            let Some(defense) = self.defense(env, level, position)? else {
                continue;
            };

            match layers.get_mut(&defense.name) {
                Some((nearest, _)) => *nearest = distance.min(*nearest),

                None => {
                    layers.insert(defense.name.clone(), (distance, defense.stack.clone()));
                }
            }

            pending.extend(position.neighbors());
        }

        let mut layers: Vec<_> = layers.into_iter().collect();

        layers.sort_by(|(a_name, (a_distance, _)), (b_name, (b_distance, _))| {
            a_distance.cmp(b_distance).then_with(|| a_name.cmp(b_name))
        });

        Ok(layers.into_iter().map(|(_, (_, stack))| stack).collect())
    }

    fn defense(
        &mut self,
        env: &mut Env,
        level: &Level,
        position: BlockPos,
    ) -> Result<Option<Arc<Defense>>, SdkError> {
        let state = level.block_state(env, position)?;

        if let Some(defense) = self.defenses.get(&state) {
            return Ok(defense.clone());
        }

        let block = level.block(env, state)?;
        let is_defense = matches!(
            block.kind,
            BlockKind::Wool
                | BlockKind::Planks
                | BlockKind::Terracotta
                | BlockKind::StainedGlass
                | BlockKind::Glass
                | BlockKind::Clay
                | BlockKind::EndStone
                | BlockKind::Ladder
                | BlockKind::Obsidian
                | BlockKind::Ice
                | BlockKind::PackedIce
        );

        let defense = if is_defense {
            Some(Arc::new(Defense {
                name: block.name,
                stack: Arc::new(level.block_item(env, state)?.into_handle()),
            }))
        } else {
            None
        };

        self.defenses.insert(state, defense.clone());

        Ok(defense)
    }
}

impl Feature for BedPlatesFeature {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "bed_plates",
            name: "Bed Plates",
            category: Category::Visual,
            description: "Shows the unique blocks protecting nearby beds",
        }
    }

    fn settings(&self) -> Vec<Listed<'_>> {
        settings![self.background]
    }

    fn on_disable(&mut self, _env: &mut Env) -> Result<(), SdkError> {
        self.reset();
        self.defenses.clear();
        hud_items::set(HudItemLayer::BedPlates, Vec::new());

        Ok(())
    }

    fn on_hud(&mut self, ui: &mut Ui) {
        let panels = std::mem::take(&mut self.panels);

        if panels.is_empty() || self.gui_height <= 0.0 {
            hud_items::set(HudItemLayer::BedPlates, Vec::new());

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
        let shadow_color = rgba(0, 0, 0, 140);
        let shadow_radius = theme::shadow_radius();

        let icon_size = 16.0 * height / self.gui_height;

        let mut items = Vec::new();

        for panel in &panels {
            let Some(plate) = self.plates.get(panel.plate) else {
                continue;
            };

            const ICON_GAP: f32 = 1.0;
            const PAD_X: f32 = 3.0;
            const PAD_Y: f32 = 2.0;

            let count = plate.stacks.len() as f32;
            let box_w = count * icon_size + (count - 1.0) * ICON_GAP + PAD_X * 2.0;
            let box_h = icon_size + PAD_Y * 2.0;
            let box_x = (panel.ndc[0] * 0.5 + 0.5) * width - box_w * 0.5;
            let box_y = (0.5 - panel.ndc[1] * 0.5) * height - box_h * 0.5;

            if draw_bg {
                canvas.fill(
                    Fill::rect(box_x, box_y, box_w, box_h)
                        .radius(3.5)
                        .color(bg_color)
                        .blur_alpha(if blur { 1.0 } else { 0.0 })
                        .shadow(shadow_radius, shadow_color),
                );
            }

            for (index, stack) in plate.stacks.iter().enumerate() {
                let icon_x = PAD_X + index as f32 * (icon_size + ICON_GAP) - box_w * 0.5;
                let icon_y = PAD_Y - box_h * 0.5;

                items.push(HudItem {
                    position: plate.position,
                    ndc: Some(panel.ndc),
                    stack: stack.clone(),
                    offset: [icon_x / width, icon_y / height],
                });
            }
        }

        canvas.finish();
        hud_items::set(HudItemLayer::BedPlates, items);
    }

    fn on_render_world(
        &mut self,
        env: &mut Env,
        frame: &WorldFrame,
        _scene: &mut Scene,
    ) -> Result<(), SdkError> {
        let same_level = match &self.level {
            Some(level) => level.is_same(env, &frame.level)?,
            None => false,
        };

        if !same_level {
            self.reset();
            self.level = Some(frame.level.duplicate(env)?);
        }

        self.advance_scan(env, &frame.level)?;

        let mut panels = Vec::new();

        for (index, plate) in self.plates.iter().enumerate() {
            let Some(ndc) = frame.camera.project(plate.position) else {
                continue;
            };

            panels.push(Panel {
                plate: index,
                ndc,
                depth: plate.position.distance_squared(frame.camera.position),
            });
        }

        panels.sort_by(|a, b| b.depth.total_cmp(&a.depth));
        self.panels = panels;
        self.gui_height = gui_size(env)?[1] as f32;

        Ok(())
    }
}
