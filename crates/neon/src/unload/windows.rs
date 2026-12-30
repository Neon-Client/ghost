use std::{
    ffi::{CStr, c_void},
    io, mem, ptr,
};

use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        LibraryLoader::{
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            GetModuleHandleExW,
        },
        Threading::CreateThread,
    },
};

mod reaper;

pub(super) fn image_range() -> Option<(u64, u64)> {
    if let Some(image) = neon_mapping::runtime::mapped_image() {
        return Some((image.base as u64, image.size as u64));
    }

    let mut module = ptr::null_mut();

    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            image_range as *const () as *const u16,
            &mut module,
        )
    };

    if found == 0 {
        return None;
    }

    let base = module.cast::<u8>();
    let nt_offset = unsafe { base.add(0x3c).cast::<u32>().read_unaligned() } as usize; // e_lfanew

    let size = unsafe { base.add(nt_offset + 24 + 56).cast::<u32>().read_unaligned() }; // SizeOfImage
    Some((base as u64, size as u64))
}

#[derive(Debug, thiserror::Error)]
enum UnloadError {
    #[error("failed to locate the module containing neon")]
    Locate(#[source] io::Error),

    #[error("failed to open the worker thread")]
    OpenWorker(#[source] io::Error),

    #[error("failed to allocate the unload context")]
    ContextAllocation,

    #[error("failed to allocate the unload code")]
    CodeAllocation(#[source] io::Error),

    #[error("failed to protect the unload code")]
    CodeProtection(#[source] io::Error),

    #[error("failed to flush the unload code")]
    CodeFlush(#[source] io::Error),

    #[error("failed to spawn the unload thread")]
    Spawn(#[source] io::Error),

    #[error("failed to locate kernel32.dll")]
    SystemModule(#[source] io::Error),

    #[error(transparent)]
    Report(#[from] super::ReportError),

    #[error("failed to resolve {symbol:?} for unloading")]
    SystemAddress {
        symbol: &'static CStr,
        #[source]
        source: io::Error,
    },
}

pub fn spawn_worker(run: fn() -> bool) {
    let thread = unsafe {
        CreateThread(
            ptr::null(),
            0,
            Some(worker),
            run as *const () as *const c_void,
            0,
            ptr::null_mut(),
        )
    };

    if thread.is_null() {
        eprintln!(
            "neon: failed to spawn worker thread: {}",
            io::Error::last_os_error()
        );
    } else {
        unsafe { CloseHandle(thread) };
    }
}

unsafe extern "system" fn worker(argument: *mut c_void) -> u32 {
    let run = unsafe { mem::transmute::<*mut c_void, fn() -> bool>(argument) };
    let unloadable = std::panic::catch_unwind(run).unwrap_or(false);

    if unloadable && let Err(error) = schedule() {
        eprintln!("Neon cannot unload: {error}");
        super::status(neon_mapping::UnloadStatus::ReaperStartFailed, 0);
    }

    0
}

fn schedule() -> Result<(), UnloadError> {
    if let Some(image) = neon_mapping::runtime::mapped_image() {
        return reaper::schedule(image.base, Some(image));
    }

    let mut module = ptr::null_mut();

    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            schedule as *const () as *const u16,
            &mut module,
        )
    };

    if found == 0 {
        return Err(UnloadError::Locate(io::Error::last_os_error()));
    }

    reaper::schedule(module, None)
}
