use std::sync::atomic::{AtomicBool, Ordering};

use jni::Env;
use neon_sdk::Minecraft;
use neon_ui::UiInput;
use parking_lot::Mutex;

use crate::{
    config, feature,
    input::{self, InputError, Key},
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    MenuKey,
    Bind(&'static str),
}

pub static INPUT: UiInput = UiInput::new();
static KEY: Mutex<Key> = Mutex::new(Key::RightShift);
static OPEN: AtomicBool = AtomicBool::new(false);
static TARGET: Mutex<CaptureTarget> = Mutex::new(CaptureTarget::MenuKey);
static CAPTURING: AtomicBool = AtomicBool::new(false);
static REGRAB_MOUSE: AtomicBool = AtomicBool::new(false);

pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

pub fn key() -> Key {
    *KEY.lock()
}

pub fn is_capturing() -> bool {
    CAPTURING.load(Ordering::SeqCst)
}

pub fn capture_target() -> Option<CaptureTarget> {
    is_capturing().then(|| *TARGET.lock())
}

pub fn start_capture(target: CaptureTarget) {
    *TARGET.lock() = target;
    CAPTURING.store(true, Ordering::SeqCst);
}

pub fn finish_capture(key: Option<Key>) {
    match *TARGET.lock() {
        CaptureTarget::MenuKey => {
            if let Some(key) = key {
                *KEY.lock() = key;
            }
        }

        CaptureTarget::Bind(name) => {
            if let Some(entry) = feature::entries()
                .iter()
                .find(|entry| entry.metadata().name == name)
            {
                entry.set_bind(key);
            }
        }
    }

    CAPTURING.store(false, Ordering::SeqCst);
}

pub fn select_key(key: Key) {
    *KEY.lock() = key;
}

pub fn note_regrab() {
    REGRAB_MOUSE.store(true, Ordering::SeqCst);
}

pub fn keep_ungrabbed(env: &mut Env) -> Result<(), InputError> {
    if !is_open() {
        return Ok(());
    }

    if Minecraft::get(env)?.release_mouse(env)? {
        REGRAB_MOUSE.store(true, Ordering::SeqCst);
    }

    Ok(())
}

pub fn toggle(env: &mut Env) -> Result<(), InputError> {
    if is_open() {
        return close(env);
    }

    let grabbed = Minecraft::get(env)?.release_mouse(env)?;

    REGRAB_MOUSE.store(grabbed, Ordering::SeqCst);

    INPUT.drain();
    OPEN.store(true, Ordering::SeqCst);

    input::start_text_input(env)
}

pub fn close(env: &mut Env) -> Result<(), InputError> {
    let was_open = OPEN.swap(false, Ordering::SeqCst);

    CAPTURING.store(false, Ordering::SeqCst);

    if was_open {
        config::save();
    }

    if REGRAB_MOUSE.swap(false, Ordering::SeqCst) {
        Minecraft::get(env)?.grab_mouse(env)?;
    }

    if was_open {
        input::stop_text_input(env)?;
    }

    Ok(())
}
