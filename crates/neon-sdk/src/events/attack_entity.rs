use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome, Value};

use super::{Event, Registry, sealed::Hooked};
use crate::{Entity, GameMethod};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttackPhase {
    Pre,
    Post,
}

pub struct AttackEntity {
    pub target: Entity,
    pub phase: AttackPhase,
    cancelled: bool,
}

impl AttackEntity {
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }
}

impl Event for AttackEntity {}

impl Hooked for AttackEntity {
    const METHOD: GameMethod = GameMethod::AttackEntity;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<AttackEntity> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        let Some(Value::Object(target)) = invocation.arguments().get(1) else {
            return Ok(Outcome::Proceed);
        };

        if target.is_null() {
            return Ok(Outcome::Proceed);
        }

        let mut event = Self {
            target: Entity::new(env.new_global_ref(target)?),
            phase: AttackPhase::Pre,
            cancelled: false,
        };

        Self::registry().dispatch(env, &mut event, |event| event.cancelled)?;

        if event.cancelled {
            return Ok(Outcome::Cancel);
        }

        let result = invocation.call_original(env)?;

        event.phase = AttackPhase::Post;
        event.cancelled = false;
        Self::registry().dispatch(env, &mut event, |_| false)?;

        Ok(Outcome::Return(result))
    }
}
