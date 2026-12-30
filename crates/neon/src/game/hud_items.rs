use neon_sdk::HudItem;
use parking_lot::Mutex;

static LAYERS: Mutex<[Vec<HudItem>; 3]> = Mutex::new([Vec::new(), Vec::new(), Vec::new()]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HudItemLayer {
    Trajectories,
    BedPlates,
    Tags,
}

pub fn set(layer: HudItemLayer, items: Vec<HudItem>) {
    let mut layers = LAYERS.lock();

    layers[layer as usize] = items;
    neon_sdk::set_hud_items(layers.iter().flatten().cloned().collect());
}

pub fn clear() {
    LAYERS.lock().iter_mut().for_each(Vec::clear);
    neon_sdk::clear_hud_items();
}
