use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    DetourError, DetourResult, Invocation, JvmError, Member, Outcome, Value, call_bool,
    call_method, call_object, field_bool, field_float, field_int, field_object, java_string,
    set_field_double, set_field_float, set_field_int, set_field_object,
};
use neon_sdk::{AppliedAccount, Camera, Handle, Rotation, SdkError, SkinImage, TimerStep, Vec3};

use super::LegacyBackend;
use crate::{camera, reach};

pub(super) struct GuiItemRenderer<'local> {
    render_item: JObject<'local>,
    font_and_textures: Option<(JObject<'local>, JObject<'local>)>,
}

impl LegacyBackend {
    pub(super) fn has_focus(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        Ok(field_bool(
            env,
            minecraft,
            &self.mappings.in_game_has_focus,
        )?)
    }

    pub(super) fn run_queued_packets(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<(), SdkError> {
        let Some(scheduled_tasks) = &self.mappings.scheduled_tasks else {
            return Ok(());
        };

        env.with_local_frame(4, |env| {
            let tasks = field_object(env, minecraft, scheduled_tasks)?;
            let _monitor = env.lock_obj(&tasks)?;

            while env.with_local_frame(4, |env| {
                let task = call_object(
                    env,
                    &tasks,
                    &Member::new("java.util.Queue", "poll", "()Ljava/lang/Object;"),
                )?;

                if task.is_null() {
                    return Ok::<_, SdkError>(false);
                }

                call_method(
                    env,
                    &task,
                    &Member::new("java.lang.Runnable", "run", "()V"),
                    &[],
                )?;

                Ok(true)
            })? {}

            Ok(())
        })
    }

    pub(super) fn reset_attack_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<(), SdkError> {
        Ok(set_field_int(
            env,
            minecraft,
            &self.mappings.left_click_counter,
            0,
        )?)
    }

    pub(super) fn break_delay(&self, env: &mut Env, minecraft: &JObject) -> Result<i32, SdkError> {
        env.with_local_frame(4, |env| {
            let controller = field_object(env, minecraft, &self.mappings.player_controller)?;

            if controller.is_null() {
                return Ok(0);
            }

            Ok(field_int(env, &controller, &self.mappings.block_hit_delay)?)
        })
    }

    pub(super) fn set_break_delay(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        ticks: i32,
    ) -> Result<(), SdkError> {
        env.with_local_frame(4, |env| {
            let controller = field_object(env, minecraft, &self.mappings.player_controller)?;

            if controller.is_null() {
                return Ok(());
            }

            Ok(set_field_int(
                env,
                &controller,
                &self.mappings.block_hit_delay,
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
        let Some(&Value::Float(partial_tick)) = invocation.arguments().first() else {
            return Ok(Outcome::Proceed);
        };

        let mut run = |env: &mut Env<'local>| -> Result<Value<'local>, DetourError> {
            let result = invocation.call_original(env)?;

            if let Some(renderer) = invocation.receiver() {
                reach::pick(
                    env,
                    &self.classes,
                    self.mappings,
                    renderer,
                    partial_tick,
                    reach,
                )?;
            }

            Ok(result)
        };

        let result =
            if let Some(silent) = neon_sdk::silent_rotation().filter(|silent| silent.raytrace) {
                let minecraft =
                    self.classes
                        .call_static_object(env, &self.mappings.get_minecraft, &[])?;
                let player = field_object(env, &minecraft, &self.mappings.the_player)?;

                if player.is_null() {
                    run(env)?
                } else {
                    crate::hooks::with_player_rotation(env, self.mappings, &player, silent, run)?
                }
            } else {
                run(env)?
            };

        neon_sdk::dispatch_legacy_raytrace(env)?;

        Ok(Outcome::Return(result))
    }

    pub(super) fn release_mouse(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        let grabbed = field_bool(env, minecraft, &self.mappings.in_game_has_focus)?;

        if grabbed {
            call_method(env, minecraft, &self.mappings.set_ingame_not_in_focus, &[])?;
        }

        Ok(grabbed)
    }

    pub(super) fn has_screen(&self, env: &mut Env, minecraft: &JObject) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            Ok(!field_object(env, minecraft, &self.mappings.current_screen)?.is_null())
        })
    }

    pub(super) fn is_chat_open(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        env.with_local_frame(4, |env| {
            let screen = field_object(env, minecraft, &self.mappings.current_screen)?;

            if screen.is_null() {
                return Ok(false);
            }

            Ok(self
                .classes
                .is_instance(env, &screen, self.mappings.chat_screen_class)?)
        })
    }

    pub(super) fn grab_mouse(&self, env: &mut Env, minecraft: &JObject) -> Result<(), SdkError> {
        call_method(env, minecraft, &self.mappings.set_ingame_focus, &[])?;

        Ok(())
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
        Ok(call_bool(env, minecraft, &self.mappings.is_singleplayer)?)
    }

    pub(super) fn crosshair_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<Option<Handle>, SdkError> {
        env.with_local_frame(4, |env| {
            let hit = field_object(env, minecraft, &self.mappings.object_mouse_over)?;

            if hit.is_null() {
                return Ok(None);
            }

            self.optional_field(env, &hit, &self.mappings.entity_hit)
        })
    }

    pub(super) fn crosshair_on_block(
        &self,
        env: &mut Env,
        minecraft: &JObject,
    ) -> Result<bool, SdkError> {
        const ORDINAL: Member = Member::new("java.lang.Enum", "ordinal", "()I");

        env.with_local_frame(4, |env| {
            let hit = field_object(env, minecraft, &self.mappings.object_mouse_over)?;

            if hit.is_null() {
                return Ok(false);
            }

            let kind = field_object(env, &hit, &self.mappings.type_of_hit)?;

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
            let controller = field_object(env, minecraft, &self.mappings.player_controller)?;

            if controller.is_null() {
                return Ok(());
            }

            call_method(
                env,
                &controller,
                &self.mappings.attack_entity,
                &[JValue::Object(player), JValue::Object(target)],
            )?;

            Ok(())
        })
    }

    pub(super) fn camera(&self, env: &mut Env, minecraft: &JObject) -> Result<Camera, SdkError> {
        camera::camera(env, &self.classes, self.mappings, minecraft)
    }

    pub(super) fn advance_timer<'local>(
        &self,
        env: &mut Env<'local>,
        invocation: &mut Invocation<'local>,
        advance: &dyn Fn(&mut Env, TimerStep) -> Result<TimerStep, DetourError>,
    ) -> DetourResult<'local> {
        let result = invocation.call_original(env)?;

        let Some(timer) = invocation.receiver() else {
            return Ok(Outcome::Return(result));
        };

        let step = TimerStep {
            ticks: field_int(env, timer, &self.mappings.elapsed_ticks)?,
            partial_tick: field_float(env, timer, &self.mappings.render_partial_ticks)?,
        };
        let adjusted = advance(env, step)?;

        if adjusted != step {
            set_field_int(env, timer, &self.mappings.elapsed_ticks, adjusted.ticks)?;

            for member in [
                &self.mappings.elapsed_partial_ticks,
                &self.mappings.render_partial_ticks,
            ] {
                set_field_float(env, timer, member, adjusted.partial_tick)?;
            }
        }

        Ok(Outcome::Return(result))
    }

    pub(super) fn gui_size(&self, env: &mut Env) -> Result<[i32; 2], SdkError> {
        env.with_local_frame(4, |env| {
            let minecraft = self.minecraft_local(env)?;

            self.scaled_size(env, &minecraft)
        })
    }

    fn scaled_size(&self, env: &mut Env, minecraft: &JObject) -> Result<[i32; 2], SdkError> {
        let scaled = if let (Some(display_width), Some(display_height)) =
            (&self.mappings.display_width, &self.mappings.display_height)
        {
            let width = field_int(env, minecraft, display_width)?;
            let height = field_int(env, minecraft, display_height)?;

            self.classes.new_object(
                env,
                &self.mappings.new_scaled_resolution,
                &[
                    JValue::Object(minecraft),
                    JValue::Int(width),
                    JValue::Int(height),
                ],
            )?
        } else {
            self.classes.new_object(
                env,
                &self.mappings.new_scaled_resolution,
                &[JValue::Object(minecraft)],
            )?
        };

        Ok([
            call_method(env, &scaled, &self.mappings.get_scaled_width, &[])?.i()?,
            call_method(env, &scaled, &self.mappings.get_scaled_height, &[])?.i()?,
        ])
    }

    pub(super) fn render_hud_items(&self, env: &mut Env) -> Result<(), SdkError> {
        const GL_MODELVIEW: i32 = 0x1700;
        const GL_PROJECTION: i32 = 0x1701;
        const GL_MATRIX_MODE: Member = Member::new("org.lwjgl.opengl.GL11", "glMatrixMode", "(I)V");
        const GL_PUSH_MATRIX: Member = Member::new("org.lwjgl.opengl.GL11", "glPushMatrix", "()V");
        const GL_POP_MATRIX: Member = Member::new("org.lwjgl.opengl.GL11", "glPopMatrix", "()V");
        const GL_TRANSLATE: Member = Member::new("org.lwjgl.opengl.GL11", "glTranslatef", "(FFF)V");

        env.with_local_frame(16, |env| {
            let minecraft = self.minecraft_local(env)?;
            let entity_renderer = field_object(env, &minecraft, &self.mappings.entity_renderer)?;
            let renderer = self.gui_item_renderer(env, &minecraft)?;
            let [width, height] = self.scaled_size(env, &minecraft)?;

            self.classes
                .call_static(env, &GL_MATRIX_MODE, &[JValue::Int(GL_PROJECTION)])?;
            self.classes.call_static(env, &GL_PUSH_MATRIX, &[])?;
            self.classes
                .call_static(env, &GL_MATRIX_MODE, &[JValue::Int(GL_MODELVIEW)])?;
            self.classes.call_static(env, &GL_PUSH_MATRIX, &[])?;

            call_method(
                env,
                &entity_renderer,
                &self.mappings.setup_overlay_rendering,
                &[],
            )?;
            self.classes
                .call_static(env, &self.mappings.enable_gui_item_lighting, &[])?;

            let draw_result: Result<(), neon_jvm::JvmError> = neon_sdk::with_hud_items(|items| {
                for item in items {
                    let Some(ndc) = item.ndc else {
                        continue;
                    };
                    let [x, y] = item.placement(ndc, width as f32, height as f32);

                    self.classes.call_static(env, &GL_PUSH_MATRIX, &[])?;
                    self.classes.call_static(
                        env,
                        &GL_TRANSLATE,
                        &[JValue::Float(x), JValue::Float(y), JValue::Float(0.0)],
                    )?;

                    self.render_gui_item(env, &renderer, &item.stack)?;

                    self.classes.call_static(env, &GL_POP_MATRIX, &[])?;
                }

                Ok(())
            });

            let _ = self
                .classes
                .call_static(env, &self.mappings.disable_item_lighting, &[]);

            let _ = self
                .classes
                .call_static(env, &self.mappings.disable_item_lighting, &[]);
            let _ = self
                .classes
                .call_static(env, &GL_MATRIX_MODE, &[JValue::Int(GL_PROJECTION)]);
            let _ = self.classes.call_static(env, &GL_POP_MATRIX, &[]);
            let _ = self
                .classes
                .call_static(env, &GL_MATRIX_MODE, &[JValue::Int(GL_MODELVIEW)]);
            let _ = self.classes.call_static(env, &GL_POP_MATRIX, &[]);

            draw_result?;

            Ok(())
        })
    }

    pub(super) fn player_skin(
        &self,
        env: &mut Env,
        player: &JObject,
    ) -> Result<Option<SkinImage>, SdkError> {
        const GL_TEXTURE_2D: i32 = 0x0DE1;
        const GL_TEXTURE_BINDING_2D: i32 = 0x8069;
        const GL_TEXTURE_WIDTH: i32 = 0x1000;
        const GL_TEXTURE_HEIGHT: i32 = 0x1001;
        const GL_BGRA: i32 = 0x80E1;
        const GL_UNSIGNED_INT_8_8_8_8_REV: i32 = 0x8367;
        const MAX_SKIN_SIZE: i32 = 1024;
        const GL_GET_INTEGER: Member = Member::new("org.lwjgl.opengl.GL11", "glGetInteger", "(I)I");
        const GL_BIND_TEXTURE: Member =
            Member::new("org.lwjgl.opengl.GL11", "glBindTexture", "(II)V");
        const GL_TEX_PARAMETER: Member =
            Member::new("org.lwjgl.opengl.GL11", "glGetTexLevelParameteri", "(III)I");
        const GL_GET_TEX_IMAGE: Member = Member::new(
            "org.lwjgl.opengl.GL11",
            "glGetTexImage",
            "(IIIILjava/nio/ByteBuffer;)V",
        );
        const CREATE_BUFFER: Member = Member::new(
            "org.lwjgl.BufferUtils",
            "createByteBuffer",
            "(I)Ljava/nio/ByteBuffer;",
        );
        const AS_INT_BUFFER: Member = Member::new(
            "java.nio.ByteBuffer",
            "asIntBuffer",
            "()Ljava/nio/IntBuffer;",
        );
        const INT_BUFFER_GET: Member =
            Member::new("java.nio.IntBuffer", "get", "([I)Ljava/nio/IntBuffer;");

        env.with_local_frame(16, |env| {
            let minecraft = self.minecraft_local(env)?;
            let textures = call_object(env, &minecraft, &self.mappings.minecraft_texture_manager)?;
            let location = call_object(env, player, &self.mappings.get_location_skin)?;

            if location.is_null() {
                return Ok(None);
            }

            call_method(
                env,
                &textures,
                &self.mappings.bind_texture,
                &[JValue::Object(&location)],
            )?;

            let texture = call_method(
                env,
                &textures,
                &self.mappings.get_texture,
                &[JValue::Object(&location)],
            )?
            .l()?;

            if texture.is_null() {
                return Ok(None);
            }

            let texture_id = call_method(env, &texture, &self.mappings.gl_texture_id, &[])?.i()?;
            let previous = self
                .classes
                .call_static(env, &GL_GET_INTEGER, &[JValue::Int(GL_TEXTURE_BINDING_2D)])?
                .i()?;

            self.classes.call_static(
                env,
                &GL_BIND_TEXTURE,
                &[JValue::Int(GL_TEXTURE_2D), JValue::Int(texture_id)],
            )?;

            let level_size = |env: &mut Env, parameter: i32| -> Result<i32, JvmError> {
                self.classes
                    .call_static(
                        env,
                        &GL_TEX_PARAMETER,
                        &[
                            JValue::Int(GL_TEXTURE_2D),
                            JValue::Int(0),
                            JValue::Int(parameter),
                        ],
                    )?
                    .i()
                    .map_err(JvmError::from)
            };

            let width = level_size(env, GL_TEXTURE_WIDTH)?;
            let height = level_size(env, GL_TEXTURE_HEIGHT)?;

            let pixels =
                if (1..=MAX_SKIN_SIZE).contains(&width) && (1..=MAX_SKIN_SIZE).contains(&height) {
                    let count = width * height;
                    let buffer = self
                        .classes
                        .call_static(env, &CREATE_BUFFER, &[JValue::Int(count * 4)])?
                        .l()?;

                    self.classes.call_static(
                        env,
                        &GL_GET_TEX_IMAGE,
                        &[
                            JValue::Int(GL_TEXTURE_2D),
                            JValue::Int(0),
                            JValue::Int(GL_BGRA),
                            JValue::Int(GL_UNSIGNED_INT_8_8_8_8_REV),
                            JValue::Object(&buffer),
                        ],
                    )?;

                    let ints = call_object(env, &buffer, &AS_INT_BUFFER)?;
                    let array = env.new_int_array(count as usize).map_err(JvmError::from)?;

                    call_method(env, &ints, &INT_BUFFER_GET, &[JValue::Object(&array)])?;

                    Some(neon_jvm::ints(env, array.into())?)
                } else {
                    None
                };

            self.classes.call_static(
                env,
                &GL_BIND_TEXTURE,
                &[JValue::Int(GL_TEXTURE_2D), JValue::Int(previous)],
            )?;

            Ok(pixels.map(|pixels| SkinImage {
                width: width as u32,
                height: height as u32,
                pixels: pixels.into_iter().map(|pixel| pixel as u32).collect(),
            }))
        })
    }

    pub(super) fn gui_item_renderer<'local>(
        &self,
        env: &mut Env<'local>,
        minecraft: &JObject,
    ) -> Result<GuiItemRenderer<'local>, SdkError> {
        if let Some(get_render_item) = &self.mappings.get_render_item {
            return Ok(GuiItemRenderer {
                render_item: call_object(env, minecraft, get_render_item)?,
                font_and_textures: None,
            });
        }

        let render_item = self
            .classes
            .static_field(env, self.mappings.item_renderer.as_ref().unwrap())?
            .l()?;
        let font_renderer = field_object(
            env,
            minecraft,
            self.mappings.font_renderer.as_ref().unwrap(),
        )?;
        let texture_manager = call_object(
            env,
            minecraft,
            self.mappings.get_texture_manager.as_ref().unwrap(),
        )?;

        Ok(GuiItemRenderer {
            render_item,
            font_and_textures: Some((font_renderer, texture_manager)),
        })
    }

    pub(super) fn render_gui_item(
        &self,
        env: &mut Env,
        renderer: &GuiItemRenderer,
        stack: &JObject,
    ) -> Result<(), JvmError> {
        match &renderer.font_and_textures {
            Some((font_renderer, texture_manager)) => call_method(
                env,
                &renderer.render_item,
                &self.mappings.render_item_into_gui,
                &[
                    JValue::Object(font_renderer),
                    JValue::Object(texture_manager),
                    JValue::Object(stack),
                    JValue::Int(0),
                    JValue::Int(0),
                ],
            )?,
            None => call_method(
                env,
                &renderer.render_item,
                &self.mappings.render_item_into_gui,
                &[JValue::Object(stack), JValue::Int(0), JValue::Int(0)],
            )?,
        };

        crate::argentum::flush_gui_items(env, &self.classes)
    }

    pub(super) fn create_camera_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        player: &JObject,
    ) -> Result<Handle, SdkError> {
        env.with_local_frame(8, |env| {
            let world = field_object(env, minecraft, &self.mappings.the_world)?;
            let profile = call_object(env, player, &self.mappings.player_game_profile)?;

            let camera = self.classes.new_object(
                env,
                &self.mappings.new_other_player,
                &[JValue::Object(&world), JValue::Object(&profile)],
            )?;

            Ok(env.new_global_ref(camera)?)
        })
    }

    pub(super) fn set_view_entity(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        entity: &JObject,
    ) -> Result<(), SdkError> {
        set_field_object(env, minecraft, &self.mappings.view_entity_field, entity)?;

        Ok(())
    }

    pub(super) fn apply_account(
        &self,
        env: &mut Env,
        minecraft: &JObject,
        account: &AppliedAccount,
    ) -> Result<(), SdkError> {
        env.with_local_frame(8, |env| {
            let name = java_string(env, &account.name)?;
            let uuid = java_string(env, &account.uuid)?;
            let token = java_string(env, &account.access_token)?;
            let kind = java_string(env, if account.online { "mojang" } else { "legacy" })?;

            let session = self.classes.new_object(
                env,
                &self.mappings.session_ctor,
                &[
                    JValue::Object(&name),
                    JValue::Object(&uuid),
                    JValue::Object(&token),
                    JValue::Object(&kind),
                ],
            )?;

            set_field_object(env, minecraft, &self.mappings.minecraft_session, &session)?;

            Ok(())
        })
    }

    pub(super) fn entity_set_view_state(
        &self,
        env: &mut Env,
        entity: &JObject,
        previous: Vec3,
        current: Vec3,
        previous_rotation: Rotation,
        rotation: Rotation,
    ) -> Result<(), SdkError> {
        let m = self.mappings;

        for (field, value) in [
            (&m.prev_pos_x, previous.x),
            (&m.prev_pos_y, previous.y),
            (&m.prev_pos_z, previous.z),
            (&m.last_tick_pos_x, previous.x),
            (&m.last_tick_pos_y, previous.y),
            (&m.last_tick_pos_z, previous.z),
            (&m.pos_x, current.x),
            (&m.pos_y, current.y),
            (&m.pos_z, current.z),
        ] {
            set_field_double(env, entity, field, value)?;
        }

        for (field, value) in [
            (&m.prev_rotation_yaw, previous_rotation.yaw),
            (&m.prev_rotation_pitch, previous_rotation.pitch),
            (&m.prev_rotation_yaw_head, previous_rotation.yaw),
            (&m.rotation_yaw, rotation.yaw),
            (&m.rotation_pitch, rotation.pitch),
            (&m.rotation_yaw_head, rotation.yaw),
        ] {
            set_field_float(env, entity, field, value)?;
        }

        Ok(())
    }
}
