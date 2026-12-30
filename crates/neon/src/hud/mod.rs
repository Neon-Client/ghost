use std::sync::atomic::{AtomicBool, Ordering};

use parking_lot::Mutex;
use serde_json::{Map, Value, json};

use crate::{
    feature::{
        self,
        visual::{InterfaceFeature, TargetDisplayFeature, interface::HudComponent},
    },
    ui::animation,
};

pub const MIN_SCALE: f32 = 0.6;
pub const MAX_SCALE: f32 = 2.0;
pub const SCREEN_MARGIN: f32 = 8.0;

static EDITING: AtomicBool = AtomicBool::new(false);
static LAYOUT: Mutex<Layout> = Mutex::new(Layout::new());

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudElement {
    EnabledList,
    TargetDisplay,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Start,
    Center,
    End,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placement {
    pub horizontal: Edge,
    pub vertical: Edge,
    pub offset: [f32; 2],
    pub scale: f32,
}

#[derive(Clone, Copy)]
struct Report {
    size: [f32; 2],
    at: u64,
}

struct Layout {
    placements: [Placement; HudElement::COUNT],
    reports: [Option<Report>; HudElement::COUNT],
}

impl Edge {
    const ALL: [Self; 3] = [Self::Start, Self::Center, Self::End];

    pub fn fraction(self) -> f32 {
        match self {
            Self::Start => 0.0,
            Self::Center => 0.5,
            Self::End => 1.0,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|edge| edge.id() == id)
    }

    fn nearest(position: f32, extent: f32) -> Self {
        if position < extent / 3.0 {
            Self::Start
        } else if position > extent * 2.0 / 3.0 {
            Self::End
        } else {
            Self::Center
        }
    }
}

impl Placement {
    pub fn origin(&self, viewport: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        let resolve = |edge: Edge, offset: f32, extent: f32, size: f32| {
            let position = extent * edge.fraction() + offset - size * edge.fraction();

            position.clamp(0.0, (extent - size).max(0.0))
        };

        [
            resolve(self.horizontal, self.offset[0], viewport[0], size[0]),
            resolve(self.vertical, self.offset[1], viewport[1], size[1]),
        ]
    }

    pub fn anchored_at(origin: [f32; 2], size: [f32; 2], viewport: [f32; 2], scale: f32) -> Self {
        let horizontal = Edge::nearest(origin[0] + size[0] * 0.5, viewport[0]);
        let vertical = Edge::nearest(origin[1] + size[1] * 0.5, viewport[1]);
        let pivot = |edge: Edge, origin: f32, extent: f32, size: f32| {
            origin + size * edge.fraction() - extent * edge.fraction()
        };

        Self {
            horizontal,
            vertical,
            offset: [
                pivot(horizontal, origin[0], viewport[0], size[0]),
                pivot(vertical, origin[1], viewport[1], size[1]),
            ],
            scale: scale.clamp(MIN_SCALE, MAX_SCALE),
        }
    }
}

impl Layout {
    const fn new() -> Self {
        Self {
            placements: HudElement::DEFAULTS,
            reports: [None; HudElement::COUNT],
        }
    }
}

impl HudElement {
    const COUNT: usize = 2;
    pub const ALL: [Self; Self::COUNT] = [Self::EnabledList, Self::TargetDisplay];
    const DEFAULTS: [Placement; Self::COUNT] = [
        Placement {
            horizontal: Edge::End,
            vertical: Edge::Start,
            offset: [-SCREEN_MARGIN, SCREEN_MARGIN],
            scale: 1.0,
        },
        Placement {
            horizontal: Edge::Center,
            vertical: Edge::Center,
            offset: [0.0, 48.0],
            scale: 1.0,
        },
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::EnabledList => "enabled_list",
            Self::TargetDisplay => "target_display",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::EnabledList => "Enabled List",
            Self::TargetDisplay => "Target Display",
        }
    }

    fn index(self) -> usize {
        match self {
            Self::EnabledList => 0,
            Self::TargetDisplay => 1,
        }
    }

    fn base_size(self) -> [f32; 2] {
        match self {
            Self::EnabledList => [72.0, 40.0],
            Self::TargetDisplay => [128.0, 37.0],
        }
    }

    pub fn default_placement(self) -> Placement {
        Self::DEFAULTS[self.index()]
    }

    pub fn placement(self) -> Placement {
        LAYOUT.lock().placements[self.index()]
    }

    pub fn set_placement(self, placement: Placement) {
        LAYOUT.lock().placements[self.index()] = placement;
    }

    pub fn reset(self) {
        self.set_placement(self.default_placement());
    }

    pub fn scale(self) -> f32 {
        self.placement().scale
    }

    pub fn report(self, size: [f32; 2]) {
        LAYOUT.lock().reports[self.index()] = Some(Report {
            size,
            at: animation::millis(),
        });
    }

    pub fn size(self) -> [f32; 2] {
        let layout = LAYOUT.lock();
        let fresh = layout.reports[self.index()]
            .filter(|report| animation::millis().saturating_sub(report.at) <= 250);

        match fresh {
            Some(report) => report.size,

            None => {
                let scale = layout.placements[self.index()].scale;
                let base = self.base_size();

                [base[0] * scale, base[1] * scale]
            }
        }
    }

    pub fn origin(self, viewport: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        self.placement().origin(viewport, size)
    }

    pub fn is_active(self) -> bool {
        match self {
            Self::EnabledList => feature::with_enabled::<InterfaceFeature, _>(|interface| {
                interface.components.contains(HudComponent::EnabledList)
            })
            .unwrap_or(false),
            Self::TargetDisplay => feature::is_enabled::<TargetDisplayFeature>(),
        }
    }
}

pub fn set_editing(editing: bool) {
    EDITING.store(editing, Ordering::Relaxed);
}

pub fn is_editing() -> bool {
    EDITING.load(Ordering::Relaxed)
}

pub fn save() -> Value {
    let elements: Map<String, Value> = HudElement::ALL
        .iter()
        .map(|element| {
            let placement = element.placement();

            (
                element.id().to_owned(),
                json!({
                    "horizontal": placement.horizontal.id(),
                    "vertical": placement.vertical.id(),
                    "offset": placement.offset,
                    "scale": placement.scale,
                }),
            )
        })
        .collect();

    Value::Object(elements)
}

pub fn load(saved: &Value) {
    for element in HudElement::ALL {
        let entry = &saved[element.id()];
        let default = element.default_placement();

        let (Some(horizontal), Some(vertical)) = (
            entry["horizontal"].as_str().and_then(Edge::from_id),
            entry["vertical"].as_str().and_then(Edge::from_id),
        ) else {
            continue;
        };

        let (Some(x), Some(y)) = (entry["offset"][0].as_f64(), entry["offset"][1].as_f64()) else {
            continue;
        };

        let scale = entry["scale"]
            .as_f64()
            .map_or(default.scale, |scale| scale as f32);

        element.set_placement(Placement {
            horizontal,
            vertical,
            offset: [x as f32, y as f32],
            scale: scale.clamp(MIN_SCALE, MAX_SCALE),
        });
    }
}
