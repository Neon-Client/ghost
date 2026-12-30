use std::{
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    sync::atomic::{AtomicBool, Ordering},
};

use jni::Env;
use parking_lot::{Mutex, RwLock};

use crate::{SdkError, backend};

pub type EntityHighlights = HashMap<i32, u32, BuildHasherDefault<EntityIdHasher>>;

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityIdHasher(u64);

static HAS_HIGHLIGHTS: AtomicBool = AtomicBool::new(false);
static HIGHLIGHTS: RwLock<Option<EntityHighlights>> = RwLock::new(None);
static LEGACY_MASK: Mutex<Option<(u32, [u32; 2])>> = Mutex::new(None);

impl Hasher for EntityIdHasher {
    fn finish(&self) -> u64 {
        self.0 ^ (self.0 >> 32)
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.write_u64(u64::from(byte));
        }
    }

    fn write_u64(&mut self, value: u64) {
        const MULTIPLIER: u64 = 0x9E37_79B9_7F4A_7C15;

        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(MULTIPLIER);
    }

    fn write_i32(&mut self, value: i32) {
        self.write_u64(value as u32 as u64);
    }
}

pub fn set_entity_highlights(highlights: EntityHighlights) {
    let active = !highlights.is_empty();

    *HIGHLIGHTS.write() = active.then_some(highlights);
    HAS_HIGHLIGHTS.store(active, Ordering::Release);
}

pub fn clear_entity_highlights() {
    HAS_HIGHLIGHTS.store(false, Ordering::Release);
    *HIGHLIGHTS.write() = None;
    *LEGACY_MASK.lock() = None;
}

pub fn has_entity_highlights() -> bool {
    HAS_HIGHLIGHTS.load(Ordering::Relaxed)
}

pub fn entity_highlight(id: i32) -> Option<u32> {
    if !has_entity_highlights() {
        return None;
    }

    HIGHLIGHTS
        .read()
        .as_ref()
        .and_then(|map| map.get(&id).copied())
}

pub fn mark_legacy_mask_texture(texture: u32, extent: [u32; 2]) -> bool {
    LEGACY_MASK.lock().replace((texture, extent)).is_none()
}

pub fn take_legacy_mask_texture() -> Option<(u32, [u32; 2])> {
    LEGACY_MASK.lock().take()
}

pub fn install_entity_highlight(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_entity_highlight(env)
}
