use std::ffi::{c_char, c_void};

use jni::{JavaVM, sys};

use crate::{ClassFileError, JvmError};

pub(crate) type RawEnv = *mut *const *const c_void;
pub(crate) type FileLoadHook = unsafe extern "system" fn(
    RawEnv,
    *mut c_void,
    sys::jclass,
    sys::jobject,
    *const c_char,
    sys::jobject,
    sys::jint,
    *const u8,
    *mut sys::jint,
    *mut *mut u8,
);

pub(crate) struct Jvmti {
    env: RawEnv,
    enabled: bool,
}

impl Jvmti {
    const SET_EVENT_NOTIFICATION_MODE: usize = 2;
    const ALLOCATE: usize = 46;
    const DISPOSE_ENVIRONMENT: usize = 127;
    const SET_EVENT_CALLBACKS: usize = 122;
    const ADD_CAPABILITIES: usize = 142;
    const RETRANSFORM_CLASSES: usize = 152;

    pub(crate) fn initialize(
        owned: &mut Option<Self>,
        create: impl FnOnce() -> Result<Self, JvmError>,
        hook: FileLoadHook,
    ) -> Result<&mut Self, JvmError> {
        if owned.is_none() {
            *owned = Some(create()?);
        }

        let jvmti = owned.as_mut().unwrap();

        jvmti.enable(hook)?;
        Ok(jvmti)
    }

    pub(crate) fn new(vm: &JavaVM) -> Result<Self, JvmError> {
        type GetEnv =
            unsafe extern "system" fn(*mut sys::JavaVM, *mut *mut c_void, sys::jint) -> sys::jint;

        let raw = vm.get_raw();
        let mut env = std::ptr::null_mut();

        let status = unsafe {
            let table = *raw.cast::<*const *const c_void>();
            let get_env = std::mem::transmute::<*const c_void, GetEnv>(*table.add(6));

            get_env(raw, &mut env, 0x3001_0200)
        };

        if status != sys::JNI_OK {
            return Err(JvmError::JvmtiUnavailable { status });
        }

        Ok(Self {
            env: env.cast(),
            enabled: false,
        })
    }

    pub(crate) fn enable(&mut self, hook: FileLoadHook) -> Result<(), JvmError> {
        if !self.enabled {
            self.enable_retransformation(hook)?;
            self.enable_file_load_hook()?;
            self.enabled = true;
        }

        Ok(())
    }

    unsafe fn function<F: Copy>(env: RawEnv, slot: usize) -> F {
        unsafe { std::mem::transmute_copy(&*(*env).add(slot - 1)) }
    }

    fn check(function: &'static str, code: u32) -> Result<(), JvmError> {
        match code {
            0 => Ok(()),
            code => Err(JvmError::Jvmti { function, code }),
        }
    }

    fn enable_retransformation(&self, hook: FileLoadHook) -> Result<(), JvmError> {
        type AddCapabilities = unsafe extern "system" fn(RawEnv, *const [u32; 4]) -> u32;
        type SetEventCallbacks =
            unsafe extern "system" fn(RawEnv, *const [Option<FileLoadHook>; 5], sys::jint) -> u32;

        let capabilities = [0, 1 << 5, 0, 0];
        let callbacks = [None, None, None, None, Some(hook)];

        unsafe {
            let add = Self::function::<AddCapabilities>(self.env, Self::ADD_CAPABILITIES);

            Self::check("AddCapabilities", add(self.env, &capabilities))?;

            let set = Self::function::<SetEventCallbacks>(self.env, Self::SET_EVENT_CALLBACKS);
            Self::check(
                "SetEventCallbacks",
                set(self.env, &callbacks, size_of_val(&callbacks) as sys::jint),
            )
        }
    }

    fn enable_file_load_hook(&self) -> Result<(), JvmError> {
        type SetMode = unsafe extern "C" fn(RawEnv, u32, u32, sys::jobject, ...) -> u32;

        let code = unsafe {
            let set = Self::function::<SetMode>(self.env, Self::SET_EVENT_NOTIFICATION_MODE);

            set(self.env, 1, 54, std::ptr::null_mut())
        };

        Self::check("SetEventNotificationMode", code)
    }

    pub(crate) fn dispose(&self) -> Result<(), JvmError> {
        type Dispose = unsafe extern "system" fn(RawEnv) -> u32;

        let code = unsafe {
            let dispose = Self::function::<Dispose>(self.env, Self::DISPOSE_ENVIRONMENT);

            dispose(self.env)
        };

        Self::check("DisposeEnvironment", code)
    }

    pub(crate) fn retransform(&self, class: sys::jclass) -> Result<(), JvmError> {
        self.retransform_many(&[class])
    }

    pub(crate) fn retransform_many(&self, classes: &[sys::jclass]) -> Result<(), JvmError> {
        type Retransform = unsafe extern "system" fn(RawEnv, sys::jint, *const sys::jclass) -> u32;

        if classes.is_empty() {
            return Ok(());
        }

        let code = unsafe {
            let retransform = Self::function::<Retransform>(self.env, Self::RETRANSFORM_CLASSES);

            retransform(self.env, classes.len() as sys::jint, classes.as_ptr())
        };

        Self::check("RetransformClasses", code)
    }

    pub(crate) unsafe fn hand_over(
        env: RawEnv,
        bytes: &[u8],
        new_length: *mut sys::jint,
        new_data: *mut *mut u8,
    ) -> Result<(), JvmError> {
        type Allocate = unsafe extern "system" fn(RawEnv, sys::jlong, *mut *mut u8) -> u32;

        let length =
            sys::jint::try_from(bytes.len()).map_err(|_| ClassFileError::CodeTooLarge {
                length: bytes.len(),
            })?;
        let mut buffer = std::ptr::null_mut();

        unsafe {
            let allocate = Self::function::<Allocate>(env, Self::ALLOCATE);

            Self::check("Allocate", allocate(env, length.into(), &mut buffer))?;

            std::ptr::copy_nonoverlapping(bytes.as_ptr(), buffer, bytes.len());
            *new_length = length;
            *new_data = buffer;
        }

        Ok(())
    }
}

unsafe impl Send for Jvmti {}
