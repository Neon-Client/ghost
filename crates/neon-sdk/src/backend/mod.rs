use jni::{objects::JObject, refs::Global};
use parking_lot::{MappedRwLockReadGuard, RwLock, RwLockReadGuard};

use crate::SdkError;

mod api;

pub use api::Backend;

pub type Handle = Global<JObject<'static>>;

static BACKEND: RwLock<Option<Box<dyn Backend>>> = RwLock::new(None);

pub fn install(backend: Box<dyn Backend>) -> Result<(), SdkError> {
    let mut installed = BACKEND.write();

    if installed.is_some() {
        return Err(SdkError::BackendAlreadyInstalled);
    }

    *installed = Some(backend);
    Ok(())
}

pub fn backend() -> Result<MappedRwLockReadGuard<'static, dyn Backend>, SdkError> {
    RwLockReadGuard::try_map(BACKEND.read(), |backend| backend.as_deref())
        .map_err(|_| SdkError::BackendNotInstalled)
}

pub fn release_backend() {
    let backend = BACKEND.write().take();

    drop(backend);
}
