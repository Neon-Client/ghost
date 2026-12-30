use std::{
    ffi::{CStr, c_void},
    io,
    mem::MaybeUninit,
    ptr,
    sync::atomic::{AtomicU32, Ordering},
};

mod reaper;

pub(super) fn image_range() -> Option<(u64, u64)> {
    struct Range {
        address: usize,
        found: Option<(u64, u64)>,
    }

    unsafe extern "C" fn locate(
        info: *mut libc::dl_phdr_info,
        _size: usize,
        data: *mut c_void,
    ) -> i32 {
        let info = unsafe { &*info };
        let range = unsafe { &mut *data.cast::<Range>() };
        let headers =
            unsafe { std::slice::from_raw_parts(info.dlpi_phdr, info.dlpi_phnum as usize) };
        let mut start = usize::MAX;
        let mut end = 0;

        for header in headers
            .iter()
            .filter(|header| header.p_type == libc::PT_LOAD)
        {
            let base = info.dlpi_addr as usize + header.p_vaddr as usize;

            start = start.min(base);
            end = end.max(base + header.p_memsz as usize);
        }

        if (start..end).contains(&range.address) {
            range.found = Some((start as u64, (end - start) as u64));
            return 1;
        }

        0
    }

    let mut range = Range {
        address: image_range as *const () as usize,
        found: None,
    };

    unsafe { libc::dl_iterate_phdr(Some(locate), (&mut range as *mut Range).cast()) };
    range.found
}

const EMPTY_KEY: u32 = u32::MAX;
static OWNED_KEYS: [AtomicU32; 64] = [const { AtomicU32::new(EMPTY_KEY) }; 64];

unsafe extern "C" {
    fn __real_pthread_key_create(
        key: *mut libc::pthread_key_t,
        dtor: Option<extern "C" fn(*mut c_void)>,
    ) -> libc::c_int;
    fn __real_pthread_key_delete(key: libc::pthread_key_t) -> libc::c_int;
}

// The linker sends our pthread_key_create calls here, so every key can be deleted before unloading
#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap_pthread_key_create(
    key: *mut libc::pthread_key_t,
    dtor: Option<extern "C" fn(*mut c_void)>,
) -> libc::c_int {
    let result = unsafe { __real_pthread_key_create(key, dtor) };

    if result == 0 && dtor.is_some() && !key.is_null() {
        record_key(unsafe { *key });
    }

    result
}

#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap_pthread_key_delete(key: libc::pthread_key_t) -> libc::c_int {
    remove_key(key);
    unsafe { __real_pthread_key_delete(key) }
}

// Do nothing, because glibc keeps a library loaded while its thread destructors are registered
#[unsafe(no_mangle)]
unsafe extern "C" fn __wrap___cxa_thread_atexit_impl(
    _dtor: Option<unsafe extern "C" fn(*mut c_void)>,
    _obj: *mut c_void,
    _dso_symbol: *mut c_void,
) -> libc::c_int {
    0
}

fn record_key(key: libc::pthread_key_t) {
    for slot in &OWNED_KEYS {
        if slot
            .compare_exchange(EMPTY_KEY, key, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
        {
            return;
        }
    }
}

fn remove_key(key: libc::pthread_key_t) {
    for slot in &OWNED_KEYS {
        if slot
            .compare_exchange(key, EMPTY_KEY, Ordering::SeqCst, Ordering::Relaxed)
            .is_ok()
        {
            return;
        }
    }
}

extern "C" fn delete_owned_keys() -> i32 {
    for slot in &OWNED_KEYS {
        let key = slot.load(Ordering::SeqCst);

        if key != EMPTY_KEY {
            let result = unsafe { __real_pthread_key_delete(key) };

            if result != 0 {
                return result;
            }

            slot.store(EMPTY_KEY, Ordering::SeqCst);
        }
    }

    0
}

#[derive(Debug, thiserror::Error)]
enum UnloadError {
    #[error("failed to locate the image containing neon")]
    Locate,

    #[error("failed to open a handle to {path:?}: {reason:?}")]
    Handle {
        path: String,
        reason: Option<String>,
    },

    #[error("failed to spawn the unload thread")]
    Spawn(#[source] io::Error),

    #[error("failed to detach the unload thread")]
    Detach(#[source] io::Error),

    #[error("failed to initialize unload thread attributes")]
    ThreadAttributes(#[source] io::Error),

    #[error("failed to allocate the unload context")]
    ContextAllocation,

    #[error("failed to allocate the unload code")]
    CodeAllocation(#[source] io::Error),

    #[error("failed to protect the unload code")]
    CodeProtection(#[source] io::Error),

    #[error(transparent)]
    Report(#[from] super::ReportError),
}

pub fn spawn_worker(run: fn() -> bool) {
    if let Err(error) = spawn(worker, run as *const () as *mut c_void) {
        eprintln!("neon: failed to spawn worker thread: {error}");
    }
}

fn schedule() -> Result<(), UnloadError> {
    let mut info = MaybeUninit::<libc::Dl_info>::zeroed();

    if unsafe { libc::dladdr(schedule as *const c_void, info.as_mut_ptr()) } == 0 {
        return Err(UnloadError::Locate);
    }

    let info = unsafe { info.assume_init() };

    if info.dli_fname.is_null() {
        return Err(UnloadError::Locate);
    }

    // RTLD_NOLOAD only returns a handle to the library that is already loaded
    let handle = unsafe { libc::dlopen(info.dli_fname, libc::RTLD_NOW | libc::RTLD_NOLOAD) };

    if handle.is_null() {
        let reason = unsafe { libc::dlerror() };

        return Err(UnloadError::Handle {
            path: unsafe { CStr::from_ptr(info.dli_fname) }
                .to_string_lossy()
                .into_owned(),
            reason: (!reason.is_null()).then(|| {
                unsafe { CStr::from_ptr(reason) }
                    .to_string_lossy()
                    .into_owned()
            }),
        });
    }

    let result = reaper::schedule(handle);

    if result.is_err() {
        unsafe { libc::dlclose(handle) };
    }

    result
}

fn spawn(
    entry: extern "C" fn(*mut c_void) -> *mut c_void,
    argument: *mut c_void,
) -> io::Result<libc::pthread_t> {
    let mut thread = MaybeUninit::uninit();

    check(unsafe { libc::pthread_create(thread.as_mut_ptr(), ptr::null(), entry, argument) })?;
    Ok(unsafe { thread.assume_init() })
}

fn check(code: i32) -> io::Result<()> {
    match code {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code)),
    }
}

extern "C" fn worker(argument: *mut c_void) -> *mut c_void {
    unsafe { libc::pthread_setname_np(libc::pthread_self(), c"neon".as_ptr()) };

    let run = unsafe { std::mem::transmute::<*mut c_void, fn() -> bool>(argument) };
    let unloadable = std::panic::catch_unwind(run).unwrap_or(false);

    let scheduled = unloadable
        && schedule()
            .inspect_err(|error| eprintln!("Neon cannot unload: {error}"))
            .is_ok();

    if unloadable && !scheduled {
        super::status(neon_mapping::UnloadStatus::ReaperStartFailed, 0);
    }

    if !scheduled {
        unsafe { libc::pthread_detach(libc::pthread_self()) };
    }

    ptr::null_mut()
}
