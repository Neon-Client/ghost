use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

use jni::Env;
use parking_lot::RwLock;

use crate::{BlockState, SdkError, backend};

static HAS_VISIBLE_BLOCKS: AtomicBool = AtomicBool::new(false);
static VISIBLE_BLOCKS: RwLock<Option<HashSet<BlockState>>> = RwLock::new(None);
static FULL_BRIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_visible_blocks(states: HashSet<BlockState>) {
    *VISIBLE_BLOCKS.write() = Some(states);
    HAS_VISIBLE_BLOCKS.store(true, Ordering::Release);
}

pub fn clear_visible_blocks() {
    HAS_VISIBLE_BLOCKS.store(false, Ordering::Release);
    *VISIBLE_BLOCKS.write() = None;
}

pub fn has_visible_blocks() -> bool {
    HAS_VISIBLE_BLOCKS.load(Ordering::Relaxed)
}

pub fn is_block_visible(state: BlockState) -> bool {
    VISIBLE_BLOCKS
        .read()
        .as_ref()
        .is_none_or(|states| states.contains(&state))
}

pub fn set_full_bright(enabled: bool) {
    FULL_BRIGHT.store(enabled, Ordering::Release);
}

pub fn has_full_bright() -> bool {
    FULL_BRIGHT.load(Ordering::Relaxed)
}

pub fn install_block_filter(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_block_filter(env)
}

pub fn install_full_bright(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_full_bright(env)
}
