use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome};

use super::{Event, Registry, sealed::Hooked};
use crate::{GameMethod, TimerStep, backend};

#[derive(Debug)]
pub struct AdvanceTimer {
    pub step: TimerStep,
}

impl Event for AdvanceTimer {}

impl Hooked for AdvanceTimer {
    const METHOD: GameMethod = GameMethod::AdvanceTimer;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<AdvanceTimer> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        backend()?.advance_timer(env, invocation, &|env, step| {
            let mut event = Self { step };

            Self::registry().dispatch(env, &mut event, |_| false)?;

            Ok(event.step)
        })
    }
}
