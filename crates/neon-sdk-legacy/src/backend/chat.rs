use jni::Env;
use neon_jvm::{call_object, call_void, field_object, java_string};
use neon_sdk::SdkError;

use super::{LegacyBackend, non_null};

impl LegacyBackend {
    pub(super) fn send_chat(&self, env: &mut Env, message: &str) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let player = self.player_local(env)?;
            let message = java_string(env, message)?;

            Ok(call_void(
                env,
                &player,
                &self.mappings.send_chat_message,
                &message,
            )?)
        })
    }

    pub(super) fn display_client_message(
        &self,
        env: &mut Env,
        message: &str,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let minecraft = self.minecraft_local(env)?;
            let gui = field_object(env, &minecraft, &self.mappings.ingame_gui)?;
            let gui = non_null(gui, "ingameGUI")?;
            let chat = call_object(env, &gui, &self.mappings.get_chat_gui)?;
            let chat = non_null(chat, "getChatGUI")?;
            let message = java_string(env, message)?;
            let component =
                self.classes
                    .new_object_from_string(env, &self.mappings.new_chat_text, &message)?;

            Ok(call_void(
                env,
                &chat,
                &self.mappings.print_chat_message,
                &component,
            )?)
        })
    }
}
