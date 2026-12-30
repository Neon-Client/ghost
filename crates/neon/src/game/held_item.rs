use jni::Env;
use neon_sdk::{Hand, ItemKind, LocalPlayer, SdkError};

pub fn is_holding(env: &mut Env, player: &LocalPlayer, kind: ItemKind) -> Result<bool, SdkError> {
    match player.held_item(env, Hand::Main)? {
        Some(stack) => Ok(stack.kind(env)? == kind),
        None => Ok(false),
    }
}
