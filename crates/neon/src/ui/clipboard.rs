use std::sync::atomic::{AtomicBool, Ordering};

use arboard::Clipboard;
use parking_lot::Mutex;

static SYSTEM: Mutex<Option<Clipboard>> = Mutex::new(None);
static PASTE: AtomicBool = AtomicBool::new(false);

pub fn copy(text: String) {
    with_system(|clipboard| clipboard.set_text(text).ok());
}

pub fn request_paste() {
    PASTE.store(true, Ordering::SeqCst);
}

pub fn take_paste() -> Option<String> {
    if !PASTE.swap(false, Ordering::SeqCst) {
        return None;
    }

    with_system(|clipboard| clipboard.get_text().ok()).flatten()
}

fn with_system<T>(action: impl FnOnce(&mut Clipboard) -> T) -> Option<T> {
    let mut system = SYSTEM.lock();

    if system.is_none() {
        *system = Clipboard::new().ok();
    }

    system.as_mut().map(action)
}
