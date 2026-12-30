use jni::{JavaVM, sys};
use libloading::Library;

use crate::JvmError;

type GetCreatedJavaVms =
    unsafe extern "system" fn(*mut *mut sys::JavaVM, sys::jsize, *mut sys::jsize) -> sys::jint;

pub fn get_running_vm() -> Result<JavaVM, JvmError> {
    let library = loaded_libjvm().map_err(JvmError::LibJvmNotLoaded)?;

    let get_created = unsafe { library.get::<GetCreatedJavaVms>(b"JNI_GetCreatedJavaVMs\0") }
        .map_err(|source| JvmError::SymbolMissing {
            symbol: "JNI_GetCreatedJavaVMs",
            source,
        })?;

    let mut vm = std::ptr::null_mut();
    let mut count = 0;

    let status = unsafe { get_created(&mut vm, 1, &mut count) };

    if status != sys::JNI_OK || count == 0 || vm.is_null() {
        return Err(JvmError::NoVmCreated { status });
    }

    Ok(unsafe { JavaVM::from_raw(vm) })
}

#[cfg(target_os = "linux")]
fn loaded_libjvm() -> Result<Library, libloading::Error> {
    const RTLD_NOLOAD: i32 = 0x4;
    const RTLD_LAZY: i32 = 1;

    unsafe { libloading::os::unix::Library::open(Some("libjvm.so"), RTLD_NOLOAD | RTLD_LAZY) }
        .map(Library::from)
}

#[cfg(target_os = "windows")]
fn loaded_libjvm() -> Result<Library, libloading::Error> {
    libloading::os::windows::Library::open_already_loaded("jvm.dll").map(Library::from)
}
