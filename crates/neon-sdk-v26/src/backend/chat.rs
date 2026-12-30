use jni::{Env, JValue};
use neon_jvm::{call_object, call_void, field_object, java_string};
use neon_sdk::SdkError;

use super::{ModernBackend, non_null};
use crate::mappings::MOJANG;

impl ModernBackend {
    pub(super) fn send_chat(&self, env: &mut Env, message: &str) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let minecraft = self.minecraft_local(env)?;
            let player = field_object(env, &minecraft, &MOJANG.client.player)?;
            let player = non_null(player, "Minecraft.player")?;
            let connection = field_object(env, &player, &MOJANG.entity.connection)?;
            let connection = non_null(connection, "LocalPlayer.connection")?;
            let message = java_string(env, message)?;

            Ok(call_void(
                env,
                &connection,
                &MOJANG.network.send_chat,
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
            let gui = field_object(env, &minecraft, &MOJANG.client.gui)?;
            let gui = non_null(gui, "Minecraft.gui")?;
            let hud = field_object(env, &gui, &MOJANG.chat.hud)?;
            let hud = non_null(hud, "Gui.hud")?;
            let chat = call_object(env, &hud, &MOJANG.chat.get_chat)?;
            let chat = non_null(chat, "Hud.getChat")?;
            let message = java_string(env, message)?;
            let component = self.classes.call_static_object(
                env,
                &MOJANG.chat.literal,
                &[JValue::Object(&message)],
            )?;

            Ok(call_void(
                env,
                &chat,
                &MOJANG.chat.add_client_system_message,
                &component,
            )?)
        })
    }
}
