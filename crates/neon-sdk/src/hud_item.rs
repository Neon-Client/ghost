use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use jni::Env;
use parking_lot::RwLock;

use crate::{Handle, SdkError, Vec3, backend};

static HAS_HUD_ITEMS: AtomicBool = AtomicBool::new(false);
static HUD_ITEMS: RwLock<Vec<HudItem>> = RwLock::new(Vec::new());

#[derive(Clone)]
pub struct HudItem {
    pub position: Vec3,
    pub ndc: Option<[f32; 2]>,
    pub stack: Arc<Handle>,
    pub offset: [f32; 2],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SkinImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

impl HudItem {
    pub fn placement(&self, ndc: [f32; 2], width: f32, height: f32) -> [f32; 2] {
        [
            (ndc[0] * 0.5 + 0.5 + self.offset[0]) * width,
            (0.5 - ndc[1] * 0.5 + self.offset[1]) * height,
        ]
    }
}

pub fn set_hud_items(items: Vec<HudItem>) {
    let mut current = HUD_ITEMS.write();

    HAS_HUD_ITEMS.store(!items.is_empty(), Ordering::Release);
    *current = items;
}

pub fn clear_hud_items() {
    HAS_HUD_ITEMS.store(false, Ordering::Release);
    HUD_ITEMS.write().clear();
}

pub fn has_hud_items() -> bool {
    HAS_HUD_ITEMS.load(Ordering::Relaxed)
}

pub fn with_hud_items<R>(f: impl FnOnce(&mut dyn Iterator<Item = &HudItem>) -> R) -> R {
    let items = HUD_ITEMS.read();

    f(&mut items.iter())
}

pub fn install_hud_item_renderer(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_hud_item_renderer(env)
}

pub fn gui_size(env: &mut Env) -> Result<[i32; 2], SdkError> {
    backend()?.gui_size(env)
}

pub fn effect_icon_area(env: &mut Env) -> Result<Option<[i32; 2]>, SdkError> {
    backend()?.effect_icon_area(env)
}

pub fn render_hud_items(env: &mut Env) -> Result<(), SdkError> {
    if !has_hud_items() {
        return Ok(());
    }

    backend()?.render_hud_items(env)
}
