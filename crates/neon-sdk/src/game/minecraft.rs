use jni::Env;

use super::{Entity, Level, LocalPlayer};
use crate::{
    AmbientOcclusion, AppliedAccount, BlockPos, BlockState, Camera, Handle, ItemIcon, ItemInfo,
    MouseButton, Perspective, SdkError, TabEntry, backend,
};

pub struct Minecraft(Handle);

impl Minecraft {
    pub fn get(env: &mut Env) -> Result<Self, SdkError> {
        backend()?.minecraft(env).map(Self)
    }

    pub fn player(&self, env: &mut Env) -> Result<Option<LocalPlayer>, SdkError> {
        let player = backend()?.local_player(env, &self.0)?;

        Ok(player.map(|handle| LocalPlayer::new(Entity::new(handle))))
    }

    pub fn camera(&self, env: &mut Env) -> Result<Camera, SdkError> {
        backend()?.camera(env, &self.0)
    }

    pub fn has_focus(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.has_focus(env, &self.0)
    }

    pub fn perspective(&self, env: &mut Env) -> Result<Perspective, SdkError> {
        backend()?.perspective(env, &self.0)
    }

    pub fn set_perspective(&self, env: &mut Env, perspective: Perspective) -> Result<(), SdkError> {
        backend()?.set_perspective(env, &self.0, perspective)
    }

    pub fn mouse_sensitivity(&self, env: &mut Env) -> Result<f32, SdkError> {
        backend()?.mouse_sensitivity(env, &self.0)
    }

    pub fn is_button_held(&self, env: &mut Env, button: MouseButton) -> Result<bool, SdkError> {
        backend()?.is_button_held(env, button)
    }

    pub fn press(&self, env: &mut Env, button: MouseButton, down: bool) -> Result<(), SdkError> {
        backend()?.press(env, &self.0, button, down)
    }

    pub fn set_sprint_key(&self, env: &mut Env, down: bool) -> Result<(), SdkError> {
        backend()?.set_sprint_key(env, &self.0, down)
    }

    pub fn press_jump_key(&self, env: &mut Env, down: bool) -> Result<(), SdkError> {
        backend()?.press_jump_key(env, &self.0, down)
    }

    pub fn is_jump_key_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_jump_key_held(env, &self.0)
    }

    pub fn set_sneak_key(&self, env: &mut Env, down: bool) -> Result<(), SdkError> {
        backend()?.set_sneak_key(env, &self.0, down)
    }

    pub fn is_sneak_key_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_sneak_key_held(env, &self.0)
    }

    pub fn run_queued_packets(&self, env: &mut Env) -> Result<(), SdkError> {
        backend()?.run_queued_packets(env, &self.0)
    }

    pub fn reset_attack_delay(&self, env: &mut Env) -> Result<(), SdkError> {
        backend()?.reset_attack_delay(env, &self.0)
    }

    pub fn break_delay(&self, env: &mut Env) -> Result<i32, SdkError> {
        backend()?.break_delay(env, &self.0)
    }

    pub fn set_break_delay(&self, env: &mut Env, ticks: i32) -> Result<(), SdkError> {
        backend()?.set_break_delay(env, &self.0, ticks)
    }

    pub fn click(&self, env: &mut Env, button: MouseButton) -> Result<(), SdkError> {
        backend()?.click(env, &self.0, button)
    }

    pub fn release_mouse(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.release_mouse(env, &self.0)
    }

    pub fn is_shift_held(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_shift_held(env)
    }

    pub fn is_inventory_open(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_inventory_open(env, &self.0)
    }

    pub fn is_container_open(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_container_open(env, &self.0)
    }

    pub fn open_inventory(&self, env: &mut Env, player: &LocalPlayer) -> Result<(), SdkError> {
        backend()?.open_inventory(env, &self.0, player.handle())
    }

    pub fn close_container(&self, env: &mut Env, player: &LocalPlayer) -> Result<(), SdkError> {
        backend()?.close_container(env, player.handle())
    }

    pub fn hovered_slot(&self, env: &mut Env) -> Result<Option<i32>, SdkError> {
        backend()?.hovered_slot(env, &self.0)
    }

    pub fn click_slot(
        &self,
        env: &mut Env,
        player: &LocalPlayer,
        slot: i32,
        button: i32,
        quick_move: bool,
    ) -> Result<(), SdkError> {
        backend()?.click_slot(env, &self.0, player.handle(), slot, button, quick_move)
    }

    pub fn create_camera_entity(
        &self,
        env: &mut Env,
        player: &LocalPlayer,
    ) -> Result<Entity, SdkError> {
        Ok(Entity::new(backend()?.create_camera_entity(
            env,
            &self.0,
            player.handle(),
        )?))
    }

    pub fn set_view_entity(&self, env: &mut Env, entity: &Entity) -> Result<(), SdkError> {
        backend()?.set_view_entity(env, &self.0, entity.handle())
    }

    pub fn has_screen(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.has_screen(env, &self.0)
    }

    pub fn is_chat_open(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_chat_open(env, &self.0)
    }

    pub fn grab_mouse(&self, env: &mut Env) -> Result<(), SdkError> {
        backend()?.grab_mouse(env, &self.0)
    }

    pub fn level(&self, env: &mut Env) -> Result<Option<Level>, SdkError> {
        Ok(backend()?.level(env, &self.0)?.map(Level::new))
    }

    pub fn is_in_game(&self, env: &mut Env) -> Result<bool, SdkError> {
        Ok(self.has_focus(env)? && !self.has_screen(env)?)
    }

    pub fn world(&self, env: &mut Env) -> Result<Option<(Level, LocalPlayer)>, SdkError> {
        let Some(level) = self.level(env)? else {
            return Ok(None);
        };
        let Some(player) = self.player(env)? else {
            return Ok(None);
        };

        Ok(Some((level, player)))
    }

    pub fn translated_protocol(&self, env: &mut Env) -> Result<Option<i32>, SdkError> {
        backend()?.translated_protocol(env)
    }

    pub fn is_local_server(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.is_local_server(env, &self.0)
    }

    pub fn tab_list(&self, env: &mut Env) -> Result<Vec<TabEntry>, SdkError> {
        backend()?.tab_list(env, &self.0)
    }

    pub fn crosshair_entity(&self, env: &mut Env) -> Result<Option<Entity>, SdkError> {
        Ok(backend()?.crosshair_entity(env, &self.0)?.map(Entity::new))
    }

    pub fn is_crosshair_on_block(&self, env: &mut Env) -> Result<bool, SdkError> {
        backend()?.crosshair_on_block(env, &self.0)
    }

    pub fn crosshair_block(&self, env: &mut Env) -> Result<Option<BlockPos>, SdkError> {
        backend()?.crosshair_block(env, &self.0)
    }

    pub fn attack_entity(
        &self,
        env: &mut Env,
        player: &LocalPlayer,
        target: &Entity,
    ) -> Result<(), SdkError> {
        backend()?.attack_entity(env, &self.0, player.handle(), target.handle())
    }

    pub fn items(&self, env: &mut Env) -> Result<Vec<ItemInfo>, SdkError> {
        backend()?.items(env)
    }

    pub fn item_block_states(&self, env: &mut Env, id: &str) -> Result<Vec<BlockState>, SdkError> {
        backend()?.item_block_states(env, id)
    }

    pub fn item_icons(
        &self,
        env: &mut Env,
        ids: &[String],
    ) -> Result<Vec<Option<ItemIcon>>, SdkError> {
        backend()?.item_icons(env, ids)
    }

    pub fn ambient_occlusion(&self, env: &mut Env) -> Result<AmbientOcclusion, SdkError> {
        backend()?.ambient_occlusion(env, &self.0)
    }

    pub fn set_ambient_occlusion(
        &self,
        env: &mut Env,
        mode: AmbientOcclusion,
    ) -> Result<(), SdkError> {
        backend()?.set_ambient_occlusion(env, &self.0, mode)
    }

    pub fn reload_chunks(&self, env: &mut Env) -> Result<(), SdkError> {
        backend()?.reload_chunks(env, &self.0)
    }

    pub fn apply_account(&self, env: &mut Env, account: &AppliedAccount) -> Result<(), SdkError> {
        backend()?.apply_account(env, &self.0, account)
    }
}
