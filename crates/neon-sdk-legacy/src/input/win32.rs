use std::{ffi::c_void, sync::Arc};

use jni::Env;
use libloading::Library;
use neon_jvm::GameClasses;
use neon_sdk::{MouseButton, SdkError};
use parking_lot::RwLock;

const LIBRARY: &str = "user32.dll";
const VK_LBUTTON: i32 = 0x01;
const VK_RBUTTON: i32 = 0x02;
const WM_LBUTTONDOWN: u32 = 0x0201;
const WM_LBUTTONUP: u32 = 0x0202;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONUP: u32 = 0x0205;
const MK_LBUTTON: usize = 0x0001;
const MK_RBUTTON: usize = 0x0002;
const WM_KEYDOWN: u32 = 0x0100;
const WM_KEYUP: u32 = 0x0101;

type Hwnd = *mut c_void;

struct User32 {
    get_async_key_state: unsafe extern "system" fn(i32) -> i16,
    get_active_window: unsafe extern "system" fn() -> Hwnd,
    get_foreground_window: unsafe extern "system" fn() -> Hwnd,
    post_message_w: unsafe extern "system" fn(Hwnd, u32, usize, isize) -> i32,
    map_virtual_key_w: unsafe extern "system" fn(u32, u32) -> u32,
    _library: Library,
}

static USER32: RwLock<Option<Arc<User32>>> = RwLock::new(None);

pub(super) fn release() {
    let loaded = USER32.write().take();

    drop(loaded);
}

impl User32 {
    fn get() -> Result<Arc<Self>, SdkError> {
        if let Some(loaded) = USER32.read().clone() {
            return Ok(loaded);
        }

        let loaded = Arc::new(Self::load()?);

        Ok(USER32.write().get_or_insert(loaded).clone())
    }

    fn load() -> Result<Self, SdkError> {
        let library = unsafe { Library::new(LIBRARY) }
            .map_err(|_| SdkError::LibraryMissing { library: LIBRARY })?;

        unsafe {
            Ok(Self {
                get_async_key_state: symbol(&library, "GetAsyncKeyState\0")?,
                get_active_window: symbol(&library, "GetActiveWindow\0")?,
                get_foreground_window: symbol(&library, "GetForegroundWindow\0")?,
                post_message_w: symbol(&library, "PostMessageW\0")?,
                map_virtual_key_w: symbol(&library, "MapVirtualKeyW\0")?,
                _library: library,
            })
        }
    }
}

pub(crate) fn is_held(
    _env: &mut Env,
    _classes: &GameClasses,
    button: MouseButton,
) -> Result<bool, SdkError> {
    let user32 = User32::get()?;
    let key = match button {
        MouseButton::Left => VK_LBUTTON,
        MouseButton::Right => VK_RBUTTON,
    };

    let state = unsafe { (user32.get_async_key_state)(key) };

    Ok((state as u16 & 0x8000) != 0)
}

pub(crate) fn press(
    _env: &mut Env,
    _classes: &GameClasses,
    button: MouseButton,
    down: bool,
) -> Result<(), SdkError> {
    let user32 = User32::get()?;
    let hwnd = target(&user32)?;
    let (message, wparam) = match (button, down) {
        (MouseButton::Left, true) => (WM_LBUTTONDOWN, MK_LBUTTON),
        (MouseButton::Left, false) => (WM_LBUTTONUP, 0),
        (MouseButton::Right, true) => (WM_RBUTTONDOWN, MK_RBUTTON),
        (MouseButton::Right, false) => (WM_RBUTTONUP, 0),
    };

    let posted = unsafe { (user32.post_message_w)(hwnd, message, wparam, 0) };

    if posted == 0 {
        return Err(SdkError::InputRejected);
    }

    Ok(())
}

pub(crate) fn is_key_held(
    _env: &mut Env,
    _classes: &GameClasses,
    key: i32,
) -> Result<bool, SdkError> {
    let user32 = User32::get()?;
    let virtual_key = virtual_key(&user32, key)?;

    let state = unsafe { (user32.get_async_key_state)(virtual_key as i32) };

    Ok((state as u16 & 0x8000) != 0)
}

pub(crate) fn press_key(
    _env: &mut Env,
    _classes: &GameClasses,
    key: i32,
    down: bool,
) -> Result<(), SdkError> {
    let user32 = User32::get()?;
    let hwnd = target(&user32)?;
    let virtual_key = virtual_key(&user32, key)?;
    let scancode = (key & 0x7F) as isize;
    let extended = isize::from(key & 0x80 != 0);
    let (message, transition) = if down {
        (WM_KEYDOWN, 0)
    } else {
        (WM_KEYUP, 0b11)
    };

    let lparam = 1 | (scancode << 16) | (extended << 24) | (transition << 30);

    let posted = unsafe { (user32.post_message_w)(hwnd, message, virtual_key as usize, lparam) };

    if posted == 0 {
        return Err(SdkError::InputRejected);
    }

    Ok(())
}

fn virtual_key(user32: &User32, key: i32) -> Result<u32, SdkError> {
    let scancode = if key & 0x80 != 0 {
        0xE000 | (key & 0x7F)
    } else {
        key
    };
    let virtual_key = unsafe { (user32.map_virtual_key_w)(scancode as u32, 3) };

    if virtual_key == 0 {
        return Err(SdkError::UnmappedKey { key });
    }

    Ok(virtual_key)
}

fn target(user32: &User32) -> Result<Hwnd, SdkError> {
    let active = unsafe { (user32.get_active_window)() };

    if !active.is_null() {
        return Ok(active);
    }

    let foreground = unsafe { (user32.get_foreground_window)() };

    if !foreground.is_null() {
        return Ok(foreground);
    }

    Err(SdkError::InputRejected)
}

unsafe fn symbol<T: Copy>(library: &Library, name: &'static str) -> Result<T, SdkError> {
    unsafe { library.get::<T>(name.as_bytes()) }
        .map(|symbol| *symbol)
        .map_err(|_| SdkError::SymbolMissing {
            library: LIBRARY,
            symbol: name.trim_end_matches('\0'),
        })
}
