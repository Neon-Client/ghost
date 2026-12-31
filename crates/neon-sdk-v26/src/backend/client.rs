use std::sync::atomic::{AtomicBool, Ordering};

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    DetourError, DetourResult, Invocation, Member, Outcome, Value, call_bool, call_method,
    call_object, elements, field_float, field_int, field_object, java_string, set_field_float,
    set_field_int, set_field_object,
};
use neon_sdk::{AppliedAccount, Camera, GameVersion, Handle, SdkError, SkinImage, TimerStep};

use super::{ModernBackend, non_null};
use crate::{camera, mappings::MOJANG};

const VIA_FABRIC_PLUS_API: Member = Member::new(
    "com.viaversion.viafabricplus.ViaFabricPlus",
    "api",
    "()Lcom/viaversion/viafabricplus/api/ViaFabricPlusAPI;",
);
const TARGET_VERSION: Member = Member::new(
    "com.viaversion.viafabricplus.api.ViaFabricPlusAPI",
    "targetVersion",
    "()Lcom/viaversion/viaversion/api/protocol/version/ProtocolVersion;",
);
const PROTOCOL_NUMBER: Member = Member::new(
    "com.viaversion.viaversion.api.protocol.version.ProtocolVersion",
    "getVersion",
    "()I",
);

const USER_FIELD: Member = Member::new(
    "net.minecraft.client.Minecraft",
    "user",
    "Lnet/minecraft/client/User;",
);
const USER_API_FIELD: Member = Member::new(
    "net.minecraft.client.Minecraft",
    "userApiService",
    "Lcom/mojang/authlib/minecraft/UserApiService;",
);
const PROFILE_FUTURE_FIELD: Member = Member::new(
    "net.minecraft.client.Minecraft",
    "profileFuture",
    "Ljava/util/concurrent/CompletableFuture;",
);
const CHAT_KEYS_FIELD: Member = Member::new(
    "net.minecraft.client.Minecraft",
    "profileKeyPairManager",
    "Lnet/minecraft/client/multiplayer/ProfileKeyPairManager;",
);
const PROXY_FIELD: Member = Member::new(
    "net.minecraft.client.Minecraft",
    "proxy",
    "Ljava/net/Proxy;",
);
const GAME_DIRECTORY_FIELD: Member = Member::new(
    "net.minecraft.client.Minecraft",
    "gameDirectory",
    "Ljava/io/File;",
);
const NEW_USER: Member = Member::new(
    "net.minecraft.client.User",
    "<init>",
    "(Ljava/lang/String;Ljava/util/UUID;Ljava/lang/String;Ljava/util/Optional;Ljava/util/Optional;)V",
);
const NEW_UUID: Member = Member::new("java.util.UUID", "<init>", "(JJ)V");
const EMPTY_OPTIONAL: Member = Member::new("java.util.Optional", "empty", "()Ljava/util/Optional;");
const COMPLETED_FUTURE: Member = Member::new(
    "java.util.concurrent.CompletableFuture",
    "completedFuture",
    "(Ljava/lang/Object;)Ljava/util/concurrent/CompletableFuture;",
);
const FILE_TO_PATH: Member = Member::new("java.io.File", "toPath", "()Ljava/nio/file/Path;");
const OFFLINE_USER_API: Member = Member::new(
    "com.mojang.authlib.minecraft.UserApiService",
    "OFFLINE",
    "Lcom/mojang/authlib/minecraft/UserApiService;",
);
const EMPTY_CHAT_KEYS: Member = Member::new(
    "net.minecraft.client.multiplayer.ProfileKeyPairManager",
    "EMPTY_KEY_MANAGER",
    "Lnet/minecraft/client/multiplayer/ProfileKeyPairManager;",
);
const CREATE_CHAT_KEYS: Member = Member::new(
    "net.minecraft.client.multiplayer.ProfileKeyPairManager",
    "create",
    "(Lcom/mojang/authlib/minecraft/UserApiService;Lnet/minecraft/client/User;Ljava/nio/file/Path;)Lnet/minecraft/client/multiplayer/ProfileKeyPairManager;",
);
const CREATE_SERVICES: Member = Member::new(
    "com.mojang.authlib.services.MinecraftServicesDiscoveryService",
    "create",
    "(Ljava/net/Proxy;Z)Lcom/mojang/authlib/services/MinecraftServicesDiscoveryService;",
);
const CREATE_VERSIONED_SERVICES: Member = Member::new(
    "com.mojang.authlib.services.MinecraftServicesDiscoveryService",
    "create",
    "(Ljava/net/Proxy;ZLjava/lang/String;)Lcom/mojang/authlib/services/MinecraftServicesDiscoveryService;",
);
const CREATE_USER_API: Member = Member::new(
    "com.mojang.authlib.services.MinecraftServicesDiscoveryService",
    "createUserApiService",
    "(Ljava/lang/String;)Lcom/mojang/authlib/minecraft/UserApiService;",
);
const CURRENT_VERSION: Member = Member::new(
    "net.minecraft.SharedConstants",
    "getCurrentVersion",
    "()Lnet/minecraft/WorldVersion;",
);
const VERSION_ID: Member = Member::new("net.minecraft.WorldVersion", "id", "()Ljava/lang/String;");

impl ModernBackend {
    pub(super) fn apply_account(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        account: &AppliedAccount,
    ) -> Result<(), SdkError> {
        env.with_local_frame(32, |env| {
            let user = self.new_user(env, account)?;
            let user_api = self.user_api(env, minecraft, account)?;

            let chat_keys = self.chat_keys(env, minecraft, account, &user_api, &user)?;
            let profile = self.classes.call_static_object(
                env,
                &COMPLETED_FUTURE,
                &[JValue::Object(&JObject::null())],
            )?;

            set_field_object(env, minecraft, &USER_FIELD, &user)?;
            set_field_object(env, minecraft, &USER_API_FIELD, &user_api)?;
            set_field_object(env, minecraft, &CHAT_KEYS_FIELD, &chat_keys)?;
            set_field_object(env, minecraft, &PROFILE_FUTURE_FIELD, &profile)?;

            Ok(())
        })
    }

    fn new_user<'local>(
        &self,
        env: &mut Env<'local>,
        account: &AppliedAccount,
    ) -> Result<JObject<'local>, SdkError> {
        let bits = u128::from_str_radix(&account.uuid.replace('-', ""), 16).map_err(|_| {
            SdkError::InvalidUuid {
                uuid: account.uuid.clone(),
            }
        })?;
        let uuid = self.classes.new_object(
            env,
            &NEW_UUID,
            &[JValue::Long((bits >> 64) as i64), JValue::Long(bits as i64)],
        )?;
        let name = java_string(env, &account.name)?;
        let token = java_string(env, &account.access_token)?;
        let absent = self.classes.call_static_object(env, &EMPTY_OPTIONAL, &[])?;

        Ok(self.classes.new_object(
            env,
            &NEW_USER,
            &[
                JValue::Object(&name),
                JValue::Object(&uuid),
                JValue::Object(&token),
                JValue::Object(&absent),
                JValue::Object(&absent),
            ],
        )?)
    }

    fn user_api<'local>(
        &self,
        env: &mut Env<'local>,
        minecraft: &JObject,
        account: &AppliedAccount,
    ) -> Result<JObject<'local>, SdkError> {
        if !account.online {
            return Ok(self.classes.static_field(env, &OFFLINE_USER_API)?.l()?);
        }

        let proxy = field_object(env, minecraft, &PROXY_FIELD)?;
        let token = java_string(env, &account.access_token)?;

        let services = if self
            .classes
            .has_static_method(env, &CREATE_VERSIONED_SERVICES)?
        {
            let version = self
                .classes
                .call_static_object(env, &CURRENT_VERSION, &[])?;
            let version_id = call_object(env, &version, &VERSION_ID)?;

            self.classes.call_static_object(
                env,
                &CREATE_VERSIONED_SERVICES,
                &[
                    JValue::Object(&proxy),
                    JValue::Bool(true),
                    JValue::Object(&version_id),
                ],
            )?
        } else {
            self.classes.call_static_object(
                env,
                &CREATE_SERVICES,
                &[JValue::Object(&proxy), JValue::Bool(true)],
            )?
        };

        Ok(call_method(env, &services, &CREATE_USER_API, &[JValue::Object(&token)])?.l()?)
    }

    fn chat_keys<'local>(
        &self,
        env: &mut Env<'local>,
        minecraft: &JObject,
        account: &AppliedAccount,
        user_api: &JObject,
        user: &JObject,
    ) -> Result<JObject<'local>, SdkError> {
        if !account.online {
            return Ok(self.classes.static_field(env, &EMPTY_CHAT_KEYS)?.l()?);
        }

        let directory = field_object(env, minecraft, &GAME_DIRECTORY_FIELD)?;
        let path = call_object(env, &directory, &FILE_TO_PATH)?;

        Ok(self.classes.call_static_object(
            env,
            &CREATE_CHAT_KEYS,
            &[
                JValue::Object(user_api),
                JValue::Object(user),
                JValue::Object(&path),
            ],
        )?)
    }

    pub(super) fn translated_protocol(&self, env: &mut Env) -> Result<Option<i32>, SdkError> {
        if !self.classes.has_static_method(env, &VIA_FABRIC_PLUS_API)? {
            return Ok(None);
        }

        env.with_local_frame(4, |env| {
            let api = self
                .classes
                .call_static_object(env, &VIA_FABRIC_PLUS_API, &[])?;

            if api.is_null() {
                return Ok(None);
            }

            let version = call_object(env, &api, &TARGET_VERSION)?;

            if version.is_null() {
                return Ok(None);
            }

            Ok(Some(
                call_method(env, &version, &PROTOCOL_NUMBER, &[])?.i()?,
            ))
        })
    }

    pub(super) fn has_focus(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let mouse = field_object(env, minecraft, &MOJANG.client.mouse_handler)?;

            Ok(call_bool(env, &mouse, &MOJANG.client.is_mouse_grabbed)?)
        })
    }

    pub(super) fn run_queued_packets(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let processor = call_object(env, minecraft, &MOJANG.client.packet_processor)?;

            call_method(env, &processor, &MOJANG.network.process_queued_packets, &[])?;

            Ok(())
        })
    }

    pub(super) fn reset_attack_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<(), SdkError> {
        Ok(set_field_int(env, minecraft, &MOJANG.client.miss_time, 0)?)
    }

    pub(super) fn break_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<i32, SdkError> {
        env.with_local_frame(4, |env| {
            let game_mode = field_object(env, minecraft, &MOJANG.client.game_mode)?;

            if game_mode.is_null() {
                return Ok(0);
            }

            Ok(field_int(env, &game_mode, &MOJANG.client.destroy_delay)?)
        })
    }

    pub(super) fn set_break_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let game_mode = field_object(env, minecraft, &MOJANG.client.game_mode)?;

            if game_mode.is_null() {
                return Ok(());
            }

            Ok(set_field_int(
                env,
                &game_mode,
                &MOJANG.client.destroy_delay,
                ticks,
            )?)
        })
    }

    pub(super) fn entity_reach<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        reach: &dyn Fn(&mut Env, f64) -> Result<f64, DetourError>,
    ) -> DetourResult<'local> {
        let original = invocation.call_original(env)?;

        let Value::Double(distance) = original else {
            return Ok(Outcome::Return(original));
        };

        Ok(Outcome::Return(Value::Double(reach(env, distance)?)))
    }

    pub(super) fn release_mouse(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let mouse = field_object(env, minecraft, &MOJANG.client.mouse_handler)?;
            let grabbed = call_bool(env, &mouse, &MOJANG.client.is_mouse_grabbed)?;

            if grabbed {
                self.classes
                    .call_static(env, &MOJANG.client.release_all_keys, &[])?;
                call_method(env, &mouse, &MOJANG.client.release_mouse, &[])?;
            }

            Ok(grabbed)
        })
    }

    pub(super) fn has_screen(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let gui = field_object(env, minecraft, &MOJANG.client.gui)?;

            if gui.is_null() {
                return Ok(false);
            }

            Ok(!call_object(env, &gui, &MOJANG.client.screen)?.is_null())
        })
    }

    pub(super) fn is_chat_open(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let gui = field_object(env, minecraft, &MOJANG.client.gui)?;

            if gui.is_null() {
                return Ok(false);
            }

            let screen = call_object(env, &gui, &MOJANG.client.screen)?;

            if screen.is_null() {
                return Ok(false);
            }

            Ok(self.classes.is_instance(
                env,
                &screen,
                "net.minecraft.client.gui.screens.ChatScreen",
            )?)
        })
    }

    pub(super) fn grab_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let mouse = field_object(env, minecraft, &MOJANG.client.mouse_handler)?;

            call_method(env, &mouse, &MOJANG.client.grab_mouse, &[])?;

            Ok(())
        })
    }

    pub(super) fn minecraft(&self, env: &mut Env) -> Result<Handle, SdkError> {
        env.with_local_frame(4, |env| {
            let minecraft = self.minecraft_local(env)?;

            Ok(env.new_global_ref(minecraft)?)
        })
    }

    pub(super) fn is_local_server(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        Ok(call_bool(env, minecraft, &MOJANG.client.is_local_server)?)
    }

    pub(super) fn crosshair_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let hit = field_object(env, minecraft, &MOJANG.client.hit_result)?;

            if hit.is_null()
                || !self.classes.is_instance(
                    env,
                    &hit,
                    "net.minecraft.world.phys.EntityHitResult",
                )?
            {
                return Ok(None);
            }

            let entity = call_object(env, &hit, &MOJANG.world.hit_entity)?;

            if entity.is_null() {
                return Ok(None);
            }

            Ok(Some(env.new_global_ref(entity)?))
        })
    }

    pub(super) fn crosshair_on_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        const ORDINAL: Member = Member::new("java.lang.Enum", "ordinal", "()I");

        env.with_local_frame(4, |env| {
            let hit = field_object(env, minecraft, &MOJANG.client.hit_result)?;

            if hit.is_null() {
                return Ok(false);
            }

            let kind = call_object(env, &hit, &MOJANG.world.hit_type)?;

            Ok(!kind.is_null() && call_method(env, &kind, &ORDINAL, &[])?.i()? == 1)
        })
    }

    pub(super) fn attack_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
        target: &JObject,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let game_mode = field_object(env, minecraft, &MOJANG.client.game_mode)?;

            if game_mode.is_null() {
                return Ok(());
            }

            call_method(
                env,
                &game_mode,
                &MOJANG.client.attack,
                &[JValue::Object(player), JValue::Object(target)],
            )?;

            Ok(())
        })
    }

    pub(super) fn camera(&self, env: &mut Env, minecraft: &JObject) -> Result<Camera, SdkError> {
        camera::camera(env, &self.classes, minecraft)
    }

    pub(super) fn advance_timer<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        advance: &dyn Fn(&mut Env, TimerStep) -> Result<TimerStep, DetourError>,
    ) -> DetourResult<'local> {
        let original = invocation.call_original(env)?;

        let (Value::Int(ticks), Some(timer)) = (&original, invocation.receiver()) else {
            return Ok(Outcome::Return(original));
        };

        let step = TimerStep {
            ticks: *ticks,
            partial_tick: field_float(env, timer, &MOJANG.render.delta_tick_residual)?,
        };
        let adjusted = advance(env, step)?;

        if adjusted.partial_tick != step.partial_tick {
            set_field_float(
                env,
                timer,
                &MOJANG.render.delta_tick_residual,
                adjusted.partial_tick,
            )?;
        }

        Ok(Outcome::Return(Value::Int(adjusted.ticks)))
    }

    pub(super) fn install_legacy_raytrace(&self, env: &mut Env) -> Result<(), SdkError> {
        neon_jvm::hook(
            env,
            &self.classes,
            &MOJANG.client.pick,
            |env, invocation| {
                let result = invocation.call_original(env)?;

                neon_sdk::dispatch_legacy_raytrace(env)?;

                Ok(Outcome::Return(result))
            },
        )?;

        Ok(())
    }

    pub(super) fn gui_size(&self, env: &mut Env) -> Result<[i32; 2], SdkError> {
        env.with_local_frame(4, |env| {
            let minecraft = self.minecraft_local(env)?;
            let window = call_object(env, &minecraft, &MOJANG.client.get_window)?;

            Ok([
                call_method(env, &window, &MOJANG.client.gui_scaled_width, &[])?.i()?,
                call_method(env, &window, &MOJANG.client.gui_scaled_height, &[])?.i()?,
            ])
        })
    }

    pub(super) fn effect_icon_area(&self, env: &mut Env) -> Result<Option<[i32; 2]>, SdkError> {
        const COLUMN_WIDTH: i32 = 25;
        const BENEFICIAL_BOTTOM: i32 = 25;
        const HARMFUL_BOTTOM: i32 = 51;

        env.with_local_frame(8, |env| {
            let minecraft = self.minecraft_local(env)?;
            let player = field_object(env, &minecraft, &MOJANG.client.player)?;
            let gui = field_object(env, &minecraft, &MOJANG.client.gui)?;

            if player.is_null() || gui.is_null() {
                return Ok(None);
            }

            let hud = field_object(env, &gui, &MOJANG.chat.hud)?;
            let hud = non_null(hud, "Gui.hud")?;

            if call_bool(env, &hud, &MOJANG.entity.hud_is_hidden)? {
                return Ok(None);
            }

            if let Some(screen) = self.current_screen(env, &minecraft)?
                && call_bool(env, &screen, &MOJANG.entity.screen_shows_active_effects)?
            {
                return Ok(None);
            }

            let effects = call_object(env, &player, &MOJANG.entity.active_effects)?;
            let mut beneficial = 0;
            let mut harmful = 0;

            for effect in &elements(env, &effects)? {
                if !call_bool(env, effect, &MOJANG.entity.effect_instance_show_icon)? {
                    continue;
                }

                let is_beneficial = env.with_local_frame(4, |env| -> Result<bool, SdkError> {
                    let holder = call_object(env, effect, &MOJANG.entity.effect_instance_effect)?;
                    let kind = call_object(env, &holder, &MOJANG.entity.holder_value)?;

                    Ok(call_bool(
                        env,
                        &kind,
                        &MOJANG.entity.mob_effect_is_beneficial,
                    )?)
                })?;

                if is_beneficial {
                    beneficial += 1;
                } else {
                    harmful += 1;
                }
            }

            let width = COLUMN_WIDTH * beneficial.max(harmful);
            let height = if harmful > 0 {
                HARMFUL_BOTTOM
            } else {
                BENEFICIAL_BOTTOM
            };

            Ok((width > 0).then_some([width, height]))
        })
    }

    pub(super) fn player_skin(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<SkinImage>, SdkError> {
        env.with_local_frame(16, |env| {
            let minecraft = self.minecraft_local(env)?;
            let skin = call_object(env, player, &MOJANG.render.player_skin)?;

            if skin.is_null() {
                return Ok(None);
            }

            let body = call_object(env, &skin, &MOJANG.render.skin_body)?;
            let path = call_object(env, &body, &MOJANG.render.asset_texture_path)?;
            let textures = call_object(env, &minecraft, &MOJANG.render.texture_manager)?;

            let texture = call_method(
                env,
                &textures,
                &MOJANG.render.texture_by_path,
                &[JValue::Object(&path)],
            )?
            .l()?;

            if !texture.is_null()
                && self.classes.is_instance(
                    env,
                    &texture,
                    "net.minecraft.client.renderer.texture.DynamicTexture",
                )?
            {
                let image = call_object(env, &texture, &MOJANG.render.dynamic_texture_pixels)?;

                return native_image_pixels(env, &image);
            }

            let resources = call_object(env, &minecraft, &MOJANG.render.resource_manager)?;
            let stream = call_method(
                env,
                &resources,
                &MOJANG.render.resource_open,
                &[JValue::Object(&path)],
            )?
            .l()?;
            let image = self.classes.call_static_object(
                env,
                &MOJANG.render.image_read,
                &[JValue::Object(&stream)],
            );

            call_method(env, &stream, &MOJANG.render.stream_close, &[])?;

            let image = image?;
            let pixels = native_image_pixels(env, &image);

            call_method(env, &image, &MOJANG.render.image_close, &[])?;

            pixels
        })
    }

    pub(super) fn install_hud_item_renderer(&self, env: &mut Env) -> Result<(), SdkError> {
        static EXTRACTED: AtomicBool = AtomicBool::new(false);

        let extract_member = match self.version {
            GameVersion::V26_4 => &MOJANG.render.hud_extract_render_state_26_4,
            _ => &MOJANG.render.hud_extract_render_state,
        };

        neon_jvm::hook(env, &self.classes, extract_member, |env, invocation| {
            invocation.call_original(env)?;

            if let Some(Value::Object(graphics)) = invocation.arguments().first() {
                EXTRACTED.store(true, Ordering::SeqCst);
                extract_hud_items(env, graphics)?;
            }

            Ok(Outcome::Cancel)
        })?;

        neon_jvm::hook(
            env,
            &self.classes,
            &MOJANG.render.gui_apply_cursor,
            |env, invocation| {
                if !EXTRACTED.swap(false, Ordering::SeqCst)
                    && let Some(graphics) = invocation.receiver()
                {
                    extract_hud_items(env, graphics)?;
                }

                Ok(Outcome::Proceed)
            },
        )?;

        Ok(())
    }
}

fn extract_hud_items(env: &mut Env, graphics: &JObject) -> Result<(), DetourError> {
    if !neon_sdk::has_hud_items() {
        return Ok(());
    }

    let Ok(backend) = neon_sdk::backend() else {
        return Ok(());
    };
    let classes = backend.classes();

    env.with_local_frame(24, |env| {
        let minecraft = classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
        let camera = crate::camera::camera(env, classes, &minecraft).ok();
        let width = call_method(env, graphics, &MOJANG.render.gui_width, &[])?.i()?;
        let height = call_method(env, graphics, &MOJANG.render.gui_height, &[])?.i()?;
        let pose = call_object(env, graphics, &MOJANG.render.gui_pose)?;

        neon_sdk::with_hud_items(|items| -> Result<(), neon_jvm::JvmError> {
            for item in items {
                let Some(ndc) = camera
                    .as_ref()
                    .and_then(|camera| camera.project(item.position))
                else {
                    continue;
                };
                let [x, y] = item.placement(ndc, width as f32, height as f32);

                call_method(env, &pose, &MOJANG.render.pose2d_push, &[])?;
                call_method(
                    env,
                    &pose,
                    &MOJANG.render.pose2d_translate,
                    &[JValue::Float(x), JValue::Float(y)],
                )?;
                call_method(
                    env,
                    graphics,
                    &MOJANG.render.gui_item,
                    &[
                        JValue::Object(&item.stack),
                        JValue::Int(0),
                        JValue::Int(0),
                        JValue::Int(0),
                    ],
                )?;
                call_method(env, &pose, &MOJANG.render.pose2d_pop, &[])?;
            }

            Ok(())
        })?;

        Ok::<_, DetourError>(())
    })
}

fn native_image_pixels(env: &mut Env, image: &JObject) -> Result<Option<SkinImage>, SdkError> {
    if image.is_null() || call_bool(env, image, &MOJANG.render.image_closed)? {
        return Ok(None);
    }

    let width = call_method(env, image, &MOJANG.render.image_width, &[])?.i()?;
    let height = call_method(env, image, &MOJANG.render.image_height, &[])?.i()?;
    let pixels = call_object(env, image, &MOJANG.render.image_pixels)?;
    let pixels = neon_jvm::ints(env, pixels)?;

    if width <= 0 || height <= 0 || pixels.len() != (width * height) as usize {
        return Ok(None);
    }

    Ok(Some(SkinImage {
        width: width as u32,
        height: height as u32,
        pixels: pixels.into_iter().map(|pixel| pixel as u32).collect(),
    }))
}
