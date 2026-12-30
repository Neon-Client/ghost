use jni::Env;

use crate::{SdkError, backend};

pub struct Chat;

impl Chat {
    pub fn send(env: &mut Env, message: &str) -> Result<(), SdkError> {
        backend()?.send_chat(env, message)
    }

    pub fn display(env: &mut Env, message: &str) -> Result<(), SdkError> {
        backend()?.display_client_message(env, message)
    }
}
