use std::{
    ffi::{c_int, c_long, c_uint, c_ulong, c_void},
    ptr,
    sync::Arc,
};

use jni::Env;
use libloading::Library;
use neon_jvm::{GameClasses, Member};
use neon_sdk::{MouseButton, SdkError};
use parking_lot::RwLock;

const LIBRARY: &str = "libX11.so.6";

type Display = c_void;
type Window = c_ulong;

#[repr(C)]
#[derive(Clone, Copy)]
struct ButtonEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    root: Window,
    subwindow: Window,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    button: c_uint,
    same_screen: c_int,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct KeyEvent {
    kind: c_int,
    serial: c_ulong,
    send_event: c_int,
    display: *mut Display,
    window: Window,
    root: Window,
    subwindow: Window,
    time: c_ulong,
    x: c_int,
    y: c_int,
    x_root: c_int,
    y_root: c_int,
    state: c_uint,
    keycode: c_uint,
    same_screen: c_int,
}

#[repr(C)]
union Event {
    button: ButtonEvent,
    key: KeyEvent,
    size: [c_long; 24],
}

struct X11 {
    send_event: unsafe extern "C" fn(*mut Display, Window, c_int, c_long, *mut Event) -> c_int,
    flush: unsafe extern "C" fn(*mut Display) -> c_int,
    query_pointer: unsafe extern "C" fn(
        *mut Display,
        Window,
        *mut Window,
        *mut Window,
        *mut c_int,
        *mut c_int,
        *mut c_int,
        *mut c_int,
        *mut c_uint,
    ) -> c_int,
    default_root_window: unsafe extern "C" fn(*mut Display) -> Window,
    query_keymap: unsafe extern "C" fn(*mut Display, *mut [u8; 32]) -> c_int,
    _library: Library,
}

struct Target {
    display: *mut Display,
    window: Window,
}

static X11: RwLock<Option<Arc<X11>>> = RwLock::new(None);

pub(super) fn release() {
    let loaded = X11.write().take();

    drop(loaded);
}

impl X11 {
    fn get() -> Result<Arc<Self>, SdkError> {
        if let Some(loaded) = X11.read().clone() {
            return Ok(loaded);
        }

        let loaded = Arc::new(Self::load()?);

        Ok(X11.write().get_or_insert(loaded).clone())
    }

    fn load() -> Result<Self, SdkError> {
        let library = unsafe { Library::new(LIBRARY) }
            .map_err(|_| SdkError::LibraryMissing { library: LIBRARY })?;

        unsafe {
            Ok(Self {
                send_event: symbol(&library, "XSendEvent\0")?,
                flush: symbol(&library, "XFlush\0")?,
                query_pointer: symbol(&library, "XQueryPointer\0")?,
                default_root_window: symbol(&library, "XDefaultRootWindow\0")?,
                query_keymap: symbol(&library, "XQueryKeymap\0")?,
                _library: library,
            })
        }
    }
}

pub(crate) fn is_held(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
) -> Result<bool, SdkError> {
    let x11 = X11::get()?;
    let target = target(env, classes)?;

    let mut root = 0;
    let mut child = 0;
    let mut coordinates = [0; 4];
    let mut state = 0;

    let [root_x, root_y, window_x, window_y] = &mut coordinates;

    unsafe {
        (x11.query_pointer)(
            target.display,
            target.window,
            &mut root,
            &mut child,
            root_x,
            root_y,
            window_x,
            window_y,
            &mut state,
        );
    }

    Ok(state & button_mask(button) != 0)
}

pub(crate) fn press(
    env: &mut Env,
    classes: &GameClasses,
    button: MouseButton,
    down: bool,
) -> Result<(), SdkError> {
    let x11 = X11::get()?;
    let target = target(env, classes)?;

    let mut event = Event {
        button: ButtonEvent {
            kind: if down { 4 } else { 5 },
            serial: 0,
            send_event: 1,
            display: target.display,
            window: target.window,
            root: unsafe { (x11.default_root_window)(target.display) },
            subwindow: 0,
            time: 0,
            x: 0,
            y: 0,
            x_root: 0,
            y_root: 0,
            state: 0,
            button: match button {
                MouseButton::Left => 1,
                MouseButton::Right => 3,
            },
            same_screen: 1,
        },
    };
    let mask = if down { 1 << 2 } else { 1 << 3 };

    let sent = unsafe { (x11.send_event)(target.display, target.window, 0, mask, &mut event) };

    if sent == 0 {
        return Err(SdkError::InputRejected);
    }

    unsafe { (x11.flush)(target.display) };

    Ok(())
}

pub(crate) fn is_key_held(
    env: &mut Env,
    classes: &GameClasses,
    key: i32,
) -> Result<bool, SdkError> {
    let x11 = X11::get()?;
    let target = target(env, classes)?;
    let keycode = keycode(key)?;

    let mut keys = [0; 32];

    unsafe { (x11.query_keymap)(target.display, &mut keys) };

    Ok(keys[keycode as usize / 8] & (1 << (keycode % 8)) != 0)
}

pub(crate) fn press_key(
    env: &mut Env,
    classes: &GameClasses,
    key: i32,
    down: bool,
) -> Result<(), SdkError> {
    let x11 = X11::get()?;
    let target = target(env, classes)?;

    let mut event = Event {
        key: KeyEvent {
            kind: if down { 2 } else { 3 },
            serial: 0,
            send_event: 1,
            display: target.display,
            window: target.window,
            root: unsafe { (x11.default_root_window)(target.display) },
            subwindow: 0,
            time: 0,
            x: 0,
            y: 0,
            x_root: 0,
            y_root: 0,
            state: 0,
            keycode: keycode(key)?,
            same_screen: 1,
        },
    };
    let mask = if down { 1 << 0 } else { 1 << 1 };

    let sent = unsafe { (x11.send_event)(target.display, target.window, 0, mask, &mut event) };

    if sent == 0 {
        return Err(SdkError::InputRejected);
    }

    unsafe { (x11.flush)(target.display) };

    Ok(())
}

fn keycode(key: i32) -> Result<c_uint, SdkError> {
    let evdev = match key {
        0x01..=0x58 => key,
        0x9C => 96,
        0x9D => 97,
        0xB5 => 98,
        0xB8 => 100,
        0xC7 => 102,
        0xC8 => 103,
        0xC9 => 104,
        0xCB => 105,
        0xCD => 106,
        0xCF => 107,
        0xD0 => 108,
        0xD1 => 109,
        0xD2 => 110,
        0xD3 => 111,
        0xDB => 125,
        0xDC => 126,
        _ => return Err(SdkError::UnmappedKey { key }),
    };

    Ok(evdev as c_uint + 8)
}

fn target(env: &mut Env, classes: &GameClasses) -> Result<Target, SdkError> {
    let display = classes
        .call_static(
            env,
            &Member::new("org.lwjgl.opengl.LinuxDisplay", "getDisplay", "()J"),
            &[],
        )?
        .j()?;
    let window = classes
        .call_static(
            env,
            &Member::new("org.lwjgl.opengl.LinuxDisplay", "getWindow", "()J"),
            &[],
        )?
        .j()?;

    if display == 0 || window == 0 {
        return Err(SdkError::InputRejected);
    }

    Ok(Target {
        display: ptr::with_exposed_provenance_mut(display as usize),
        window: window as Window,
    })
}

fn button_mask(button: MouseButton) -> c_uint {
    match button {
        MouseButton::Left => 1 << 8,
        MouseButton::Right => 1 << 10,
    }
}

unsafe fn symbol<T: Copy>(library: &Library, name: &'static str) -> Result<T, SdkError> {
    unsafe { library.get::<T>(name.as_bytes()) }
        .map(|symbol| *symbol)
        .map_err(|_| SdkError::SymbolMissing {
            library: LIBRARY,
            symbol: name.trim_end_matches('\0'),
        })
}
