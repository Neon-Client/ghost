use jni::Env;

use super::{Event, HookResult, Registry, sealed::Subscribable};
use crate::{SdkError, backend};

#[derive(Debug, Default)]
pub struct LegacyRaytrace;

impl Event for LegacyRaytrace {}

impl Subscribable for LegacyRaytrace {
    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<LegacyRaytrace> = Registry::new();

        &REGISTRY
    }

    fn install(env: &mut Env) -> Result<(), SdkError> {
        backend()?.install_legacy_raytrace(env)
    }
}

pub fn dispatch_legacy_raytrace(env: &mut Env) -> HookResult {
    let mut event = LegacyRaytrace;

    LegacyRaytrace::registry().dispatch(env, &mut event, |_| false)
}
