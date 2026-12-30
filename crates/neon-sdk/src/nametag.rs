use std::{
    collections::HashSet,
    sync::atomic::{AtomicBool, Ordering},
};

use jni::Env;
use parking_lot::RwLock;

use crate::{SdkError, backend};

static HAS_HIDDEN_NAMETAGS: AtomicBool = AtomicBool::new(false);
static HIDDEN_NAMETAGS: RwLock<Option<HashSet<i32>>> = RwLock::new(None);

pub fn set_hidden_nametags(ids: HashSet<i32>) {
    let active = !ids.is_empty();

    *HIDDEN_NAMETAGS.write() = active.then_some(ids);
    HAS_HIDDEN_NAMETAGS.store(active, Ordering::Release);
}

pub fn clear_hidden_nametags() {
    HAS_HIDDEN_NAMETAGS.store(false, Ordering::Release);
    *HIDDEN_NAMETAGS.write() = None;
}

pub fn has_hidden_nametags() -> bool {
    HAS_HIDDEN_NAMETAGS.load(Ordering::Relaxed)
}

pub fn is_nametag_hidden(id: i32) -> bool {
    if !has_hidden_nametags() {
        return false;
    }

    HIDDEN_NAMETAGS
        .read()
        .as_ref()
        .is_some_and(|ids| ids.contains(&id))
}

pub fn install_nametag_filter(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_nametag_filter(env)
}
