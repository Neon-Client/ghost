use jni::Env;
use neon_jvm::{DetourError, Invocation, Outcome, Value, java_string, read_string};

use super::{Event, Registry, sealed::Hooked};
use crate::GameMethod;

#[derive(Debug)]
pub struct SendChatMessage {
    pub message: String,
    cancelled: bool,
}

impl SendChatMessage {
    pub fn cancel(&mut self) {
        self.cancelled = true;
    }
}

impl Event for SendChatMessage {}

impl Hooked for SendChatMessage {
    const METHOD: GameMethod = GameMethod::SendChatMessage;

    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<SendChatMessage> = Registry::new();

        &REGISTRY
    }

    fn detour<'local>(
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
    ) -> Result<Outcome<'local>, DetourError> {
        let Some(Value::Object(original)) = invocation.arguments().first() else {
            return Ok(Outcome::Proceed);
        };

        if original.is_null() {
            return Ok(Outcome::Proceed);
        }

        let original = env.new_local_ref(original)?;
        let original = read_string(env, original)?;
        let mut event = Self {
            message: original.clone(),
            cancelled: false,
        };

        Self::registry().dispatch(env, &mut event, |event| event.cancelled)?;

        if event.cancelled {
            return Ok(Outcome::Cancel);
        }

        if event.message == original {
            return Ok(Outcome::Proceed);
        }

        let message = java_string(env, &event.message)?;
        let result = invocation.call_original_with(env, &[Value::Object(message.into())])?;

        Ok(Outcome::Return(result))
    }
}
