use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome, Value};

use super::{Event, Registry, sealed::Hooked};
use crate::GameMethod;

#[derive(Debug)]
pub struct BlockReach {
    pub distance: f64,
}

impl Event for BlockReach {}

impl Hooked for BlockReach {
    const METHOD: GameMethod = GameMethod::BlockReach;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<BlockReach> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        let original = invocation.call_original(env)?;

        let distance = match original {
            Value::Float(distance) => f64::from(distance),
            Value::Double(distance) => distance,
            _ => return Ok(Outcome::Return(original)),
        };
        let mut event = Self { distance };

        Self::registry().dispatch(env, &mut event, |_| false)?;

        Ok(Outcome::Return(match original {
            Value::Float(_) => Value::Float(event.distance as f32),
            _ => Value::Double(event.distance),
        }))
    }
}
