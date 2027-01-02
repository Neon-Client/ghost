mod argentum;
mod astatine;
mod backend;
mod badlion;
mod camera;
mod entity_type;
mod highlight;
mod hooks;
mod input;
mod labymod;
mod mappings;
mod movement;
mod packet;
mod polydium;
mod probe;
mod reach;

pub use astatine::{AstatinePresentation, astatine_presentation, uses_astatine};
pub use backend::LegacyBackend;
pub use polydium::uses_vulkan;
pub use probe::probe;

pub fn release_libraries() {
    input::release_libraries();
}

pub fn release_render_resources() {
    highlight::release_render_resources();
}
