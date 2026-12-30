use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome};

use super::{Event, Registry, sealed::Hooked};
use crate::GameMethod;

#[derive(Debug, Default)]
pub struct GameTick {
    cancelled: bool,
}

impl GameTick {
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled
    }
}

impl Event for GameTick {}

impl Hooked for GameTick {
    const METHOD: GameMethod = GameMethod::GameTick;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<GameTick> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        _invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        let mut event = Self::default();

        Self::registry().dispatch(env, &mut event, |event| event.cancelled)?;

        Ok(if event.cancelled {
            Outcome::Cancel
        } else {
            Outcome::Proceed
        })
    }
}
