use std::{
    ffi::CStr,
    sync::atomic::{AtomicBool, Ordering},
};

use jni::{Env, objects::JObject};
use neon_jvm::{GameClasses, Member, Outcome, Value, call_method};
use neon_sdk::{backend, hook_member};
use sdl3_sys::events::{SDL_EVENT_DROP_FILE, SDL_Event, SDL_EventType};

use crate::{account, input::InputError, menu};

static SDL_DROP_INSTALLED: AtomicBool = AtomicBool::new(false);
static PENDING_OPEN_MENU: AtomicBool = AtomicBool::new(false);

pub(super) fn install_modern(env: &mut Env) -> Result<(), InputError> {
    let direct = hook_member(
        env,
        &Member::new(
            "com.mojang.blaze3d.platform.SDLEventHandler",
            "handleDropFileEvent",
            "(Lorg/lwjgl/sdl/SDL_Event;)V",
        ),
        |env, invocation| {
            let [Value::Object(event)] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            if handle_sdl_drop(env, event, false)? {
                Ok(Outcome::Cancel)
            } else {
                Ok(Outcome::Proceed)
            }
        },
    );

    if direct.is_ok() {
        SDL_DROP_INSTALLED.store(true, Ordering::SeqCst);

        return Ok(());
    }

    if let Err(error) = install_sdl_poll(env) {
        log::warn!("Account cookie drop hook not installed: {error}");
    }

    Ok(())
}

pub(super) fn install_legacy(env: &mut Env) -> Result<(), InputError> {
    if classes()?.exists(env, "org.lwjgl.sdl.SDLEvents")? {
        match install_sdl_poll(env) {
            Ok(()) => return Ok(()),
            Err(error) => log::warn!("Legacy SDL drop hook not installed: {error}"),
        }
    }

    #[cfg(target_os = "linux")]
    x11::install_hook(env)?;

    Ok(())
}

pub(super) fn poll_legacy(env: &mut Env) -> Result<(), InputError> {
    if !SDL_DROP_INSTALLED.load(Ordering::Acquire) {
        #[cfg(target_os = "windows")]
        win32::ensure_attached(env);

        #[cfg(target_os = "linux")]
        x11::ensure_attached(env);
    }

    if PENDING_OPEN_MENU.swap(false, Ordering::SeqCst) && !menu::is_open() {
        menu::toggle(env)?;
    }

    Ok(())
}

pub(super) fn uninstall() {
    SDL_DROP_INSTALLED.store(false, Ordering::SeqCst);
    PENDING_OPEN_MENU.store(false, Ordering::SeqCst);

    #[cfg(target_os = "windows")]
    win32::uninstall();

    #[cfg(target_os = "linux")]
    x11::uninstall();
}

fn install_sdl_poll(env: &mut Env) -> Result<(), InputError> {
    hook_member(
        env,
        &Member::new(
            "org.lwjgl.sdl.SDLEvents",
            "SDL_PollEvent",
            "(Lorg/lwjgl/sdl/SDL_Event;)Z",
        ),
        |env, invocation| {
            if !matches!(invocation.arguments(), [Value::Object(_)]) {
                return Ok(Outcome::Proceed);
            }

            loop {
                let Value::Boolean(has_event) = invocation.call_original(env)? else {
                    return Ok(Outcome::Proceed);
                };

                if !has_event {
                    return Ok(Outcome::Return(Value::Boolean(false)));
                }

                let [Value::Object(event)] = invocation.arguments() else {
                    return Ok(Outcome::Return(Value::Boolean(true)));
                };

                if !handle_sdl_drop(env, event, true)? {
                    return Ok(Outcome::Return(Value::Boolean(true)));
                }
            }
        },
    )?;

    SDL_DROP_INSTALLED.store(true, Ordering::SeqCst);

    Ok(())
}

fn handle_sdl_drop(env: &mut Env, event: &JObject, check_type: bool) -> Result<bool, InputError> {
    let address = call_method(
        env,
        event,
        &Member::new("org.lwjgl.sdl.SDL_Event", "address", "()J"),
        &[],
    )?
    .j()?;
    let Some(event) = (unsafe { (address as usize as *const SDL_Event).as_ref() }) else {
        return Ok(false);
    };

    if check_type && SDL_EventType(unsafe { event.r#type }) != SDL_EVENT_DROP_FILE {
        return Ok(false);
    }

    let data = unsafe { event.drop.data };

    if data.is_null() {
        return Ok(false);
    }

    let Ok(path) = (unsafe { CStr::from_ptr(data) }).to_str() else {
        return Ok(false);
    };

    let found = account::deliver_drop(path);

    log::debug!(
        "Dropped file {path:?}: cookies={found}, menu_open={}",
        menu::is_open()
    );

    if found {
        if !menu::is_open() {
            menu::toggle(env)?;
        }

        return Ok(true);
    }

    if menu::is_open() {
        return Ok(true);
    }

    account::take_drop();

    Ok(false)
}

fn deliver_native_drop(paths: &[String]) -> bool {
    for path in paths {
        let found = account::deliver_drop(path);

        log::debug!(
            "Dropped file {path:?}: cookies={found}, menu_open={}",
            menu::is_open()
        );

        if found {
            PENDING_OPEN_MENU.store(true, Ordering::SeqCst);

            return true;
        }
    }

    if !menu::is_open() {
        account::take_drop();

        return false;
    }

    !paths.is_empty()
}

fn classes() -> Result<parking_lot::MappedRwLockReadGuard<'static, GameClasses>, InputError> {
    Ok(parking_lot::MappedRwLockReadGuard::map(
        backend()?,
        |backend| backend.classes(),
    ))
}

#[cfg(any(target_os = "linux", test))]
fn parse_uri_list(raw: &str) -> Vec<String> {
    raw.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(parse_file_uri)
        .collect()
}

#[cfg(any(target_os = "linux", test))]
fn parse_file_uri(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("file://")?;
    let path = if let Some(after) = rest.strip_prefix("localhost/") {
        format!("/{after}")
    } else if rest.starts_with('/') {
        rest.to_owned()
    } else {
        return None;
    };

    Some(percent_decode(&path))
}

#[cfg(any(target_os = "linux", test))]
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;

    while index < bytes.len() {
        if bytes[index] == b'%'
            && index + 2 < bytes.len()
            && let Ok(hex) = std::str::from_utf8(&bytes[index + 1..index + 3])
            && let Ok(byte) = u8::from_str_radix(hex, 16)
        {
            out.push(byte);
            index += 3;
        } else {
            out.push(bytes[index]);
            index += 1;
        }
    }

    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(target_os = "windows")]
mod win32 {
    use std::{
        ffi::c_void,
        ptr,
        sync::atomic::{AtomicPtr, Ordering},
    };

    use jni::Env;
    use neon_jvm::{Member, call_method};
    use parking_lot::Mutex;
    use windows_sys::Win32::{
        Foundation::FreeLibrary,
        System::{
            LibraryLoader::{GetProcAddress, LoadLibraryA},
            Threading::{GetCurrentProcessId, GetCurrentThreadId},
        },
    };

    use super::{classes, deliver_native_drop};

    const GWLP_WNDPROC: i32 = -4;
    const WM_NCDESTROY: u32 = 0x0082;
    const WM_DROPFILES: u32 = 0x0233;
    const WM_COPYDATA: u32 = 0x004A;
    const WM_COPYGLOBALDATA: u32 = 0x0049;
    const MSGFLT_ALLOW: u32 = 1;

    type Hwnd = *mut c_void;
    type Hdrop = *mut c_void;
    type Module = *mut c_void;
    type WndProc = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;
    type EnumWindowsProc = unsafe extern "system" fn(Hwnd, isize) -> i32;

    struct Win32Api {
        user32: Module,
        shell32: Module,
        get_active_window: unsafe extern "system" fn() -> Hwnd,
        get_foreground_window: unsafe extern "system" fn() -> Hwnd,
        get_window_thread_process_id: unsafe extern "system" fn(Hwnd, *mut u32) -> u32,
        enum_thread_windows: unsafe extern "system" fn(u32, EnumWindowsProc, isize) -> i32,
        is_window: unsafe extern "system" fn(Hwnd) -> i32,
        is_window_visible: unsafe extern "system" fn(Hwnd) -> i32,
        set_window_long_ptr_w: unsafe extern "system" fn(Hwnd, i32, isize) -> isize,
        call_window_proc_w: unsafe extern "system" fn(WndProc, Hwnd, u32, usize, isize) -> isize,
        change_window_message_filter_ex:
            Option<unsafe extern "system" fn(Hwnd, u32, u32, *mut c_void) -> i32>,
        drag_accept_files: unsafe extern "system" fn(Hwnd, i32),
        drag_query_file_w: unsafe extern "system" fn(Hdrop, u32, *mut u16, u32) -> u32,
        drag_finish: unsafe extern "system" fn(Hdrop),
    }

    struct Attached {
        hwnd: Hwnd,
        api: Win32Api,
    }

    unsafe impl Send for Attached {}

    static ATTACHED: Mutex<Option<Attached>> = Mutex::new(None);
    static PREV_WNDPROC: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static CALL_WNDPROC: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static SET_WNDPROC: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static DRAG_QUERY_FILE: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
    static DRAG_FINISH: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

    impl Win32Api {
        fn load() -> Option<Self> {
            let user32 = unsafe { LoadLibraryA(c"user32.dll".as_ptr().cast()) };

            if user32.is_null() {
                return None;
            }

            let shell32 = unsafe { LoadLibraryA(c"shell32.dll".as_ptr().cast()) };

            if shell32.is_null() {
                unsafe { FreeLibrary(user32) };

                return None;
            }

            let loaded = unsafe {
                (|| -> Option<Self> {
                    Some(Self {
                        user32,
                        shell32,
                        get_active_window: symbol(user32, c"GetActiveWindow")?,
                        get_foreground_window: symbol(user32, c"GetForegroundWindow")?,
                        get_window_thread_process_id: symbol(user32, c"GetWindowThreadProcessId")?,
                        enum_thread_windows: symbol(user32, c"EnumThreadWindows")?,
                        is_window: symbol(user32, c"IsWindow")?,
                        is_window_visible: symbol(user32, c"IsWindowVisible")?,
                        set_window_long_ptr_w: symbol(user32, c"SetWindowLongPtrW")?,
                        call_window_proc_w: symbol(user32, c"CallWindowProcW")?,
                        change_window_message_filter_ex: symbol(
                            user32,
                            c"ChangeWindowMessageFilterEx",
                        ),
                        drag_accept_files: symbol(shell32, c"DragAcceptFiles")?,
                        drag_query_file_w: symbol(shell32, c"DragQueryFileW")?,
                        drag_finish: symbol(shell32, c"DragFinish")?,
                    })
                })()
            };

            if loaded.is_none() {
                unsafe {
                    FreeLibrary(shell32);
                    FreeLibrary(user32);
                }
            }

            loaded
        }
    }

    impl Drop for Win32Api {
        fn drop(&mut self) {
            unsafe {
                FreeLibrary(self.shell32);
                FreeLibrary(self.user32);
            }
        }
    }

    pub(super) fn ensure_attached(env: &mut Env) {
        let mut slot = ATTACHED.lock();

        if let Some(attached) = slot.as_ref() {
            if unsafe { (attached.api.is_window)(attached.hwnd) } != 0 {
                return;
            }

            PREV_WNDPROC.store(ptr::null_mut(), Ordering::Release);
            *slot = None;
        }

        let Some(api) = Win32Api::load() else {
            return;
        };
        let Some(hwnd) = find_window(env, &api) else {
            return;
        };

        unsafe {
            (api.drag_accept_files)(hwnd, 1);

            if let Some(filter) = api.change_window_message_filter_ex {
                for message in [WM_DROPFILES, WM_COPYDATA, WM_COPYGLOBALDATA] {
                    filter(hwnd, message, MSGFLT_ALLOW, ptr::null_mut());
                }
            }
        }

        CALL_WNDPROC.store(api.call_window_proc_w as *mut c_void, Ordering::Release);
        SET_WNDPROC.store(api.set_window_long_ptr_w as *mut c_void, Ordering::Release);
        DRAG_QUERY_FILE.store(api.drag_query_file_w as *mut c_void, Ordering::Release);
        DRAG_FINISH.store(api.drag_finish as *mut c_void, Ordering::Release);

        let previous = unsafe {
            (api.set_window_long_ptr_w)(hwnd, GWLP_WNDPROC, drop_wnd_proc as *const () as isize)
        };

        if previous == 0 {
            return;
        }

        PREV_WNDPROC.store(previous as *mut c_void, Ordering::Release);
        *slot = Some(Attached { hwnd, api });
        log::info!("Installed legacy Win32 drag-and-drop hook");
    }

    pub(super) fn uninstall() {
        let attached = ATTACHED.lock().take();
        let previous = PREV_WNDPROC.swap(ptr::null_mut(), Ordering::AcqRel);

        if let Some(attached) = attached
            && unsafe { (attached.api.is_window)(attached.hwnd) } != 0
        {
            if !previous.is_null() {
                unsafe {
                    (attached.api.set_window_long_ptr_w)(
                        attached.hwnd,
                        GWLP_WNDPROC,
                        previous as isize,
                    );
                }
            }

            unsafe { (attached.api.drag_accept_files)(attached.hwnd, 0) };
        }
    }

    fn find_window(env: &mut Env, api: &Win32Api) -> Option<Hwnd> {
        if let Some(hwnd) = lwjgl_hwnd(env)
            && unsafe { (api.is_window)(hwnd) } != 0
        {
            return Some(hwnd);
        }

        let active = unsafe { (api.get_active_window)() };

        if !active.is_null() && unsafe { (api.is_window)(active) } != 0 {
            return Some(active);
        }

        struct Search<'a> {
            api: &'a Win32Api,
            found: Hwnd,
        }

        unsafe extern "system" fn callback(hwnd: Hwnd, lparam: isize) -> i32 {
            let search = unsafe { &mut *(lparam as *mut Search<'_>) };

            if unsafe { (search.api.is_window_visible)(hwnd) } != 0 {
                search.found = hwnd;

                return 0;
            }

            1
        }

        let mut search = Search {
            api,
            found: ptr::null_mut(),
        };

        unsafe {
            (api.enum_thread_windows)(GetCurrentThreadId(), callback, (&raw mut search) as isize);
        }

        if !search.found.is_null() {
            return Some(search.found);
        }

        let foreground = unsafe { (api.get_foreground_window)() };

        if !foreground.is_null() {
            let mut pid = 0u32;

            unsafe { (api.get_window_thread_process_id)(foreground, &mut pid) };

            if pid == unsafe { GetCurrentProcessId() } {
                return Some(foreground);
            }
        }

        None
    }

    fn lwjgl_hwnd(env: &mut Env) -> Option<Hwnd> {
        env.with_local_frame(4, |env| -> Result<Option<Hwnd>, crate::input::InputError> {
            let classes = classes()?;

            if !classes.exists(env, "org.lwjgl.opengl.WindowsDisplay")? {
                return Ok(None);
            }

            let display = classes
                .static_field(
                    env,
                    &Member::new(
                        "org.lwjgl.opengl.Display",
                        "display_impl",
                        "Lorg/lwjgl/opengl/DisplayImplementation;",
                    ),
                )?
                .l()?;

            if display.is_null() {
                return Ok(None);
            }

            let hwnd = call_method(
                env,
                &display,
                &Member::new("org.lwjgl.opengl.WindowsDisplay", "getHwnd", "()J"),
                &[],
            )?
            .j()?;

            Ok((hwnd != 0).then_some(hwnd as usize as Hwnd))
        })
        .ok()
        .flatten()
    }

    unsafe extern "system" fn drop_wnd_proc(
        hwnd: Hwnd,
        msg: u32,
        wparam: usize,
        lparam: isize,
    ) -> isize {
        if msg == WM_DROPFILES {
            let paths = read_dropped_files(wparam as Hdrop);

            deliver_native_drop(&paths);

            return 0;
        }

        let prev_ptr = if msg == WM_NCDESTROY {
            let previous = PREV_WNDPROC.swap(ptr::null_mut(), Ordering::AcqRel);
            let set_ptr = SET_WNDPROC.load(Ordering::Acquire);

            if !previous.is_null() && !set_ptr.is_null() {
                let set_wndproc: unsafe extern "system" fn(Hwnd, i32, isize) -> isize =
                    unsafe { std::mem::transmute(set_ptr) };

                unsafe { set_wndproc(hwnd, GWLP_WNDPROC, previous as isize) };
            }

            previous
        } else {
            PREV_WNDPROC.load(Ordering::Acquire)
        };

        let call_ptr = CALL_WNDPROC.load(Ordering::Acquire);

        if prev_ptr.is_null() || call_ptr.is_null() {
            return 0;
        }

        let prev: WndProc = unsafe { std::mem::transmute(prev_ptr) };
        let call_wndproc: unsafe extern "system" fn(WndProc, Hwnd, u32, usize, isize) -> isize =
            unsafe { std::mem::transmute(call_ptr) };

        unsafe { call_wndproc(prev, hwnd, msg, wparam, lparam) }
    }

    fn read_dropped_files(hdrop: Hdrop) -> Vec<String> {
        let query_ptr = DRAG_QUERY_FILE.load(Ordering::Acquire);
        let finish_ptr = DRAG_FINISH.load(Ordering::Acquire);

        if query_ptr.is_null() || finish_ptr.is_null() {
            return Vec::new();
        }

        let query: unsafe extern "system" fn(Hdrop, u32, *mut u16, u32) -> u32 =
            unsafe { std::mem::transmute(query_ptr) };
        let finish: unsafe extern "system" fn(Hdrop) = unsafe { std::mem::transmute(finish_ptr) };
        let count = unsafe { query(hdrop, u32::MAX, ptr::null_mut(), 0) };
        let mut paths = Vec::with_capacity(count as usize);

        for index in 0..count {
            let len = unsafe { query(hdrop, index, ptr::null_mut(), 0) };

            if len == 0 {
                continue;
            }

            let mut buffer = vec![0u16; len as usize + 1];

            let written = unsafe { query(hdrop, index, buffer.as_mut_ptr(), buffer.len() as u32) };

            if written > 0 {
                paths.push(String::from_utf16_lossy(&buffer[..written as usize]));
            }
        }

        unsafe { finish(hdrop) };

        paths
    }

    unsafe fn symbol<T: Copy>(module: Module, name: &std::ffi::CStr) -> Option<T> {
        let proc = unsafe { GetProcAddress(module, name.as_ptr().cast()) }?;

        Some(unsafe { std::mem::transmute_copy::<_, T>(&proc) })
    }
}

#[cfg(target_os = "linux")]
mod x11 {
    use std::{
        ffi::{CStr, c_char, c_int, c_long, c_uchar, c_ulong, c_void},
        ptr,
        sync::atomic::{AtomicBool, Ordering},
    };

    use jni::{Env, objects::JByteBuffer};
    use neon_jvm::{Member, Outcome, field_object};
    use neon_sdk::hook_member;
    use parking_lot::Mutex;

    use super::{classes, deliver_native_drop, parse_uri_list};
    use crate::input::InputError;

    const SELECTION_NOTIFY: c_int = 31;
    const CLIENT_MESSAGE: c_int = 33;
    const XA_ATOM: c_ulong = 4;
    const PROP_MODE_REPLACE: c_int = 0;
    const XDND_VERSION: c_ulong = 5;

    type Display = c_void;
    type Window = c_ulong;
    type Atom = c_ulong;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct ClientMessageEvent {
        kind: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut Display,
        window: Window,
        message_type: Atom,
        format: c_int,
        data: [c_long; 5],
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct SelectionEvent {
        kind: c_int,
        serial: c_ulong,
        send_event: c_int,
        display: *mut Display,
        requestor: Window,
        selection: Atom,
        target: Atom,
        property: Atom,
        time: c_ulong,
    }

    #[repr(C)]
    union RawEvent {
        kind: c_int,
        client_message: ClientMessageEvent,
        selection: SelectionEvent,
        pad: [c_long; 24],
    }

    struct Atoms {
        xdnd_aware: Atom,
        xdnd_enter: Atom,
        xdnd_position: Atom,
        xdnd_status: Atom,
        xdnd_drop: Atom,
        xdnd_selection: Atom,
        xdnd_finished: Atom,
        xdnd_action_copy: Atom,
        xdnd_type_list: Atom,
        uri_list: Atom,
    }

    struct X11Api {
        handle: *mut c_void,
        intern_atom: unsafe extern "C" fn(*mut Display, *const c_char, c_int) -> Atom,
        change_property: unsafe extern "C" fn(
            *mut Display,
            Window,
            Atom,
            Atom,
            c_int,
            c_int,
            *const c_uchar,
            c_int,
        ) -> c_int,
        delete_property: unsafe extern "C" fn(*mut Display, Window, Atom) -> c_int,
        get_window_property: unsafe extern "C" fn(
            *mut Display,
            Window,
            Atom,
            c_long,
            c_long,
            c_int,
            Atom,
            *mut Atom,
            *mut c_int,
            *mut c_ulong,
            *mut c_ulong,
            *mut *mut c_uchar,
        ) -> c_int,
        convert_selection:
            unsafe extern "C" fn(*mut Display, Atom, Atom, Atom, Window, c_ulong) -> c_int,
        send_event:
            unsafe extern "C" fn(*mut Display, Window, c_int, c_long, *mut RawEvent) -> c_int,
        flush: unsafe extern "C" fn(*mut Display) -> c_int,
        free: unsafe extern "C" fn(*mut c_void) -> c_int,
    }

    struct X11Drop {
        display: *mut Display,
        window: Window,
        atoms: Atoms,
        api: X11Api,
        source: Window,
        offers_uri_list: bool,
    }

    unsafe impl Send for X11Drop {}

    static ACTIVE: AtomicBool = AtomicBool::new(false);
    static STATE: Mutex<Option<X11Drop>> = Mutex::new(None);

    impl X11Api {
        fn load() -> Option<Self> {
            let handle = unsafe {
                libc::dlopen(c"libX11.so.6".as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL)
            };

            if handle.is_null() {
                return None;
            }

            let loaded = unsafe {
                (|| -> Option<Self> {
                    Some(Self {
                        handle,
                        intern_atom: symbol(handle, c"XInternAtom")?,
                        change_property: symbol(handle, c"XChangeProperty")?,
                        delete_property: symbol(handle, c"XDeleteProperty")?,
                        get_window_property: symbol(handle, c"XGetWindowProperty")?,
                        convert_selection: symbol(handle, c"XConvertSelection")?,
                        send_event: symbol(handle, c"XSendEvent")?,
                        flush: symbol(handle, c"XFlush")?,
                        free: symbol(handle, c"XFree")?,
                    })
                })()
            };

            if loaded.is_none() {
                unsafe { libc::dlclose(handle) };
            }

            loaded
        }

        fn atom(&self, display: *mut Display, name: &CStr) -> Atom {
            unsafe { (self.intern_atom)(display, name.as_ptr(), 0) }
        }
    }

    impl Drop for X11Api {
        fn drop(&mut self) {
            unsafe { libc::dlclose(self.handle) };
        }
    }

    pub(super) fn install_hook(env: &mut Env) -> Result<(), InputError> {
        if !classes()?.exists(env, "org.lwjgl.opengl.LinuxEvent")? {
            return Ok(());
        }

        if let Err(error) = hook_member(
            env,
            &Member::new("org.lwjgl.opengl.LinuxEvent", "nextEvent", "(J)V"),
            |env, invocation| {
                invocation.call_original(env)?;

                if ACTIVE.load(Ordering::Relaxed)
                    && let Some(receiver) = invocation.receiver()
                {
                    let _ = inspect_event(env, receiver);
                }

                Ok(Outcome::Cancel)
            },
        ) {
            log::warn!("Legacy X11 drop hook not installed: {error}");
        }

        Ok(())
    }

    pub(super) fn ensure_attached(env: &mut Env) {
        if ACTIVE.load(Ordering::Relaxed) {
            return;
        }

        let mut slot = STATE.lock();

        if slot.is_some() {
            return;
        }

        let Some((display, window)) = linux_window(env) else {
            return;
        };
        let Some(api) = X11Api::load() else {
            return;
        };

        let atoms = Atoms {
            xdnd_aware: api.atom(display, c"XdndAware"),
            xdnd_enter: api.atom(display, c"XdndEnter"),
            xdnd_position: api.atom(display, c"XdndPosition"),
            xdnd_status: api.atom(display, c"XdndStatus"),
            xdnd_drop: api.atom(display, c"XdndDrop"),
            xdnd_selection: api.atom(display, c"XdndSelection"),
            xdnd_finished: api.atom(display, c"XdndFinished"),
            xdnd_action_copy: api.atom(display, c"XdndActionCopy"),
            xdnd_type_list: api.atom(display, c"XdndTypeList"),
            uri_list: api.atom(display, c"text/uri-list"),
        };

        let version = XDND_VERSION;

        unsafe {
            (api.change_property)(
                display,
                window,
                atoms.xdnd_aware,
                XA_ATOM,
                32,
                PROP_MODE_REPLACE,
                (&raw const version).cast(),
                1,
            );
            (api.flush)(display);
        }

        *slot = Some(X11Drop {
            display,
            window,
            atoms,
            api,
            source: 0,
            offers_uri_list: false,
        });
        ACTIVE.store(true, Ordering::Release);
        log::info!("Installed legacy X11 drag-and-drop hook");
    }

    pub(super) fn uninstall() {
        ACTIVE.store(false, Ordering::SeqCst);

        if let Some(state) = STATE.lock().take() {
            unsafe {
                (state.api.delete_property)(state.display, state.window, state.atoms.xdnd_aware);
                (state.api.flush)(state.display);
            }
        }
    }

    fn inspect_event(env: &mut Env, event: &jni::objects::JObject) -> Result<(), InputError> {
        let buffer = field_object(
            env,
            event,
            &Member::new(
                "org.lwjgl.opengl.LinuxEvent",
                "event_buffer",
                "Ljava/nio/ByteBuffer;",
            ),
        )?;

        if buffer.is_null() {
            return Ok(());
        }

        let buffer = env.cast_local::<JByteBuffer>(buffer)?;
        let address = env.get_direct_buffer_address(&buffer)?;

        if address.is_null() {
            return Ok(());
        }

        let raw = unsafe { &*(address as *const RawEvent) };
        let kind = unsafe { raw.kind };

        if kind != CLIENT_MESSAGE && kind != SELECTION_NOTIFY {
            return Ok(());
        }

        let mut guard = STATE.lock();

        let Some(state) = guard.as_mut() else {
            return Ok(());
        };

        match kind {
            CLIENT_MESSAGE => {
                let message = unsafe { raw.client_message };

                if message.window == state.window {
                    handle_client_message(state, message);
                }
            }

            SELECTION_NOTIFY => {
                let selection = unsafe { raw.selection };

                if selection.requestor == state.window
                    && selection.selection == state.atoms.xdnd_selection
                {
                    handle_selection_notify(state, selection);
                }
            }

            _ => {}
        }

        Ok(())
    }

    fn handle_client_message(state: &mut X11Drop, message: ClientMessageEvent) {
        if message.message_type == state.atoms.xdnd_enter {
            state.source = message.data[0] as Window;

            let has_type_list = (message.data[1] & 1) != 0;

            state.offers_uri_list = if has_type_list {
                source_offers_uri_list(state, state.source)
            } else {
                message.data[2..5]
                    .iter()
                    .any(|&atom| atom as Atom == state.atoms.uri_list)
            };
        } else if message.message_type == state.atoms.xdnd_position {
            let source = message.data[0] as Window;

            state.source = source;

            let accepted = c_long::from(state.offers_uri_list);
            let action = if state.offers_uri_list {
                state.atoms.xdnd_action_copy as c_long
            } else {
                0
            };

            send_client_message(
                state,
                source,
                state.atoms.xdnd_status,
                [state.window as c_long, accepted, 0, 0, action],
            );
        } else if message.message_type == state.atoms.xdnd_drop {
            let source = message.data[0] as Window;

            state.source = source;

            if state.offers_uri_list {
                let time = message.data[2] as c_ulong;

                unsafe {
                    (state.api.convert_selection)(
                        state.display,
                        state.atoms.xdnd_selection,
                        state.atoms.uri_list,
                        state.atoms.xdnd_selection,
                        state.window,
                        time,
                    );
                    (state.api.flush)(state.display);
                }
            } else {
                send_client_message(
                    state,
                    source,
                    state.atoms.xdnd_finished,
                    [state.window as c_long, 0, 0, 0, 0],
                );
            }
        }
    }

    fn handle_selection_notify(state: &mut X11Drop, selection: SelectionEvent) {
        let mut accepted = false;

        if selection.property != 0 {
            let mut actual_type = 0;
            let mut actual_format = 0;
            let mut item_count = 0;
            let mut bytes_after = 0;
            let mut data: *mut c_uchar = ptr::null_mut();

            let status = unsafe {
                (state.api.get_window_property)(
                    state.display,
                    state.window,
                    selection.property,
                    0,
                    65536,
                    1,
                    0,
                    &mut actual_type,
                    &mut actual_format,
                    &mut item_count,
                    &mut bytes_after,
                    &mut data,
                )
            };

            if status == 0 && !data.is_null() && actual_format == 8 && item_count > 0 {
                let bytes = unsafe { std::slice::from_raw_parts(data, item_count as usize) };
                let text = String::from_utf8_lossy(bytes);
                let paths = parse_uri_list(&text);

                accepted = deliver_native_drop(&paths);
            }

            if !data.is_null() {
                unsafe { (state.api.free)(data.cast()) };
            }
        }

        if state.source != 0 {
            let flags = c_long::from(accepted);
            let action = if accepted {
                state.atoms.xdnd_action_copy as c_long
            } else {
                0
            };

            send_client_message(
                state,
                state.source,
                state.atoms.xdnd_finished,
                [state.window as c_long, flags, action, 0, 0],
            );
        }
    }

    fn source_offers_uri_list(state: &X11Drop, source: Window) -> bool {
        let mut actual_type = 0;
        let mut actual_format = 0;
        let mut item_count = 0;
        let mut bytes_after = 0;
        let mut data: *mut c_uchar = ptr::null_mut();

        let status = unsafe {
            (state.api.get_window_property)(
                state.display,
                source,
                state.atoms.xdnd_type_list,
                0,
                1024,
                0,
                XA_ATOM,
                &mut actual_type,
                &mut actual_format,
                &mut item_count,
                &mut bytes_after,
                &mut data,
            )
        };

        let mut offers = false;

        if status == 0 && !data.is_null() && actual_format == 32 && item_count > 0 {
            let atoms =
                unsafe { std::slice::from_raw_parts(data.cast::<Atom>(), item_count as usize) };

            offers = atoms.contains(&state.atoms.uri_list);
        }

        if !data.is_null() {
            unsafe { (state.api.free)(data.cast()) };
        }

        offers
    }

    fn send_client_message(state: &X11Drop, target: Window, message_type: Atom, data: [c_long; 5]) {
        let mut event = RawEvent {
            client_message: ClientMessageEvent {
                kind: CLIENT_MESSAGE,
                serial: 0,
                send_event: 1,
                display: state.display,
                window: target,
                message_type,
                format: 32,
                data,
            },
        };

        unsafe {
            (state.api.send_event)(state.display, target, 0, 0, &mut event);
            (state.api.flush)(state.display);
        }
    }

    fn linux_window(env: &mut Env) -> Option<(*mut Display, Window)> {
        let classes = classes().ok()?;

        if !classes.exists(env, "org.lwjgl.opengl.LinuxDisplay").ok()? {
            return None;
        }

        let display = classes
            .call_static(
                env,
                &Member::new("org.lwjgl.opengl.LinuxDisplay", "getDisplay", "()J"),
                &[],
            )
            .ok()?
            .j()
            .ok()?;
        let window = classes
            .call_static(
                env,
                &Member::new("org.lwjgl.opengl.LinuxDisplay", "getWindow", "()J"),
                &[],
            )
            .ok()?
            .j()
            .ok()?;

        (display != 0 && window != 0).then(|| {
            (
                ptr::with_exposed_provenance_mut(display as usize),
                window as Window,
            )
        })
    }

    unsafe fn symbol<T: Copy>(handle: *mut c_void, name: &CStr) -> Option<T> {
        let ptr = unsafe { libc::dlsym(handle, name.as_ptr()) };

        (!ptr.is_null()).then(|| unsafe { std::mem::transmute_copy::<_, T>(&ptr) })
    }
}
