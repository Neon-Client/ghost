use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome};

use super::{Event, Registry, sealed::Hooked};
use crate::{GameMethod, backend};

#[derive(Debug)]
pub struct EntityReach {
    pub distance: f64,
}

impl Event for EntityReach {}

impl Hooked for EntityReach {
    const METHOD: GameMethod = GameMethod::EntityReach;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<EntityReach> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        backend()?.entity_reach(env, invocation, &|env, distance| {
            let mut event = Self { distance };

            Self::registry().dispatch(env, &mut event, |_| false)?;

            Ok(event.distance)
        })
    }
}
