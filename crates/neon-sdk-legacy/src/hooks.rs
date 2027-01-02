use std::{
    cell::Cell,
    sync::atomic::{AtomicBool, Ordering},
};

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    DetourError, GameClasses, Member, Outcome, Value, call_bool, call_method, field_bool,
    field_double, field_float, field_int, field_object, set_field_bool, set_field_float,
    set_field_object,
};
use neon_sdk::{
    BlockState, FreecamInput, Rotation, ScreenKind, SdkError, SilentRotation,
    correct_movement_input, disables_camera_clipping, dispatch_inventory_move, freecam_active,
    freecam_turn, has_block_animation, has_full_bright, has_hidden_nametags,
    has_ignore_horizontal_velocity, has_inventory_move, has_silent_rotation, has_visible_blocks,
    hides_hurt_effect, is_block_visible, is_nametag_hidden, item_use_movement,
    movement_input_override, set_freecam_input, silent_rotation, take_ignore_horizontal_velocity,
};
use parking_lot::Mutex;

use crate::mappings::Mappings;

static INSTALLED: AtomicBool = AtomicBool::new(false);
static NAMETAG_INSTALLED: AtomicBool = AtomicBool::new(false);
static VELOCITY_INSTALLED: AtomicBool = AtomicBool::new(false);
static CAMERA_INSTALLED: AtomicBool = AtomicBool::new(false);
static BLOCK_FILTER_INSTALLED: AtomicBool = AtomicBool::new(false);
static FULL_BRIGHT_INSTALLED: AtomicBool = AtomicBool::new(false);
static FREECAM_INSTALLED: AtomicBool = AtomicBool::new(false);
static SPRINT_SYNCED: AtomicBool = AtomicBool::new(false);
static ACTIVE_CAMERA_YAW: Mutex<Option<f32>> = Mutex::new(None);

neon_tls::local! {
    static ORIENTING_CAMERA: Cell<bool> = const { Cell::new(false) };
}

struct SavedRotation {
    current: Rotation,
    previous: Rotation,
}

pub(crate) fn install(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    crate::input::install(env, classes)?;
    install_on_update(env, classes, mappings)?;
    install_move_input(env, classes, mappings)?;
    install_block_animation(env, classes, mappings)?;
    install_render_living(env, classes, mappings)?;
    install_model_pitch(env, classes, mappings)?;

    Ok(())
}

pub(crate) fn install_nametag_filter(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if NAMETAG_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.render_living_label,
        has_hidden_nametags,
        move |env, invocation| {
            let Some(Value::Object(entity)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            if entity.is_null() {
                return Ok(Outcome::Proceed);
            }

            if !has_hidden_nametags() {
                return Ok(Outcome::Proceed);
            }

            let id = call_method(env, entity, &mappings.get_entity_id, &[])?.i()?;

            Ok(if is_nametag_hidden(id) {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        },
    )?;

    Ok(())
}

pub(crate) fn install_camera_hooks(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if CAMERA_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.hurt_camera_effect,
        hides_hurt_effect,
        |_, _| {
            Ok(if hides_hurt_effect() {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        },
    )?;
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.orient_camera,
        disables_camera_clipping,
        |env, invocation| {
            ORIENTING_CAMERA.set(disables_camera_clipping());

            let result = invocation.call_original(env);

            ORIENTING_CAMERA.set(false);

            Ok(Outcome::Return(result?))
        },
    )?;
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.ray_trace_blocks,
        disables_camera_clipping,
        |_, _| {
            Ok(if ORIENTING_CAMERA.get() {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        },
    )?;

    Ok(())
}

pub(crate) fn install_freecam_hooks(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if FREECAM_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    for member in [
        &mappings.click_mouse,
        &mappings.right_click_mouse,
        &mappings.send_click_block,
    ] {
        neon_jvm::hook_guarded(env, classes, member, freecam_active, |_, _| {
            Ok(if freecam_active() {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        })?;
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.set_angles,
        freecam_active,
        move |env, invocation| {
            if !freecam_active() || !is_local_player(env, mappings, invocation.receiver())? {
                return Ok(Outcome::Proceed);
            }

            if let [Value::Float(yaw), Value::Float(pitch), ..] = invocation.arguments() {
                freecam_turn(*yaw, -*pitch);
            }

            Ok(Outcome::Cancel)
        },
    )?;

    if let Some(member) = &mappings.is_current_view_entity {
        neon_jvm::hook_guarded(env, classes, member, freecam_active, |_, _| {
            Ok(if freecam_active() {
                Outcome::Return(Value::Boolean(true))
            } else {
                Outcome::Proceed
            })
        })?;
    }

    if let Some(member) = &mappings.update_fov_modifier {
        neon_jvm::hook_guarded(
            env,
            classes,
            member,
            freecam_active,
            move |env, invocation| {
                if !freecam_active() {
                    return Ok(Outcome::Proceed);
                }

                let backend = neon_sdk::backend()?;
                let classes = backend.classes();
                let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
                let player = field_object(env, &minecraft, &mappings.the_player)?;

                if player.is_null() {
                    return Ok(Outcome::Cancel);
                }

                let viewer = field_object(env, &minecraft, &mappings.view_entity_field)?;

                set_field_object(env, &minecraft, &mappings.view_entity_field, &player)?;

                let result = invocation.call_original(env);

                set_field_object(env, &minecraft, &mappings.view_entity_field, &viewer)?;
                result?;

                Ok(Outcome::Cancel)
            },
        )?;
    }

    Ok(())
}

fn is_local_player(
    env: &mut Env,
    mappings: &'static Mappings,
    entity: Option<&JObject>,
) -> Result<bool, DetourError> {
    let Some(entity) = entity else {
        return Ok(false);
    };

    let backend = neon_sdk::backend()?;
    let classes = backend.classes();

    env.with_local_frame(4, |env| {
        let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
        let player = field_object(env, &minecraft, &mappings.the_player)?;

        Ok(!player.is_null()
            && env
                .is_same_object(entity, &player)
                .map_err(neon_jvm::JvmError::from)?)
    })
}

pub(crate) fn install_velocity_hook(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if VELOCITY_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.set_velocity,
        has_ignore_horizontal_velocity,
        move |env, invocation| {
            if !has_ignore_horizontal_velocity() {
                return Ok(Outcome::Proceed);
            }

            let Some(entity) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let is_local = env.with_local_frame(4, |env| {
                let backend = neon_sdk::backend()?;
                let classes = backend.classes();
                let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
                let player = field_object(env, &minecraft, &mappings.the_player)?;

                if player.is_null() {
                    return Ok::<bool, DetourError>(false);
                }

                Ok(env
                    .is_same_object(entity, &player)
                    .map_err(neon_jvm::JvmError::from)?)
            })?;

            if !is_local || !take_ignore_horizontal_velocity() {
                return Ok(Outcome::Proceed);
            }

            let Some(&Value::Double(y)) = invocation.arguments().get(1) else {
                return Ok(Outcome::Proceed);
            };

            let motion_x = field_double(env, entity, &mappings.motion_x)?;
            let motion_z = field_double(env, entity, &mappings.motion_z)?;

            let result = invocation.call_original_with(
                env,
                &[
                    Value::Double(motion_x),
                    Value::Double(y),
                    Value::Double(motion_z),
                ],
            )?;

            Ok(Outcome::Return(result))
        },
    )?;

    Ok(())
}

pub(crate) fn install_block_filter(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if BLOCK_FILTER_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.should_side_be_rendered,
        has_visible_blocks,
        move |env, invocation| {
            if !has_visible_blocks() {
                return Ok(Outcome::Proceed);
            }

            let Some(block) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            Ok(if is_visible(env, mappings, block, false)? {
                Outcome::Return(Value::Boolean(true))
            } else {
                Outcome::Proceed
            })
        },
    )?;
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.block_render,
        has_visible_blocks,
        move |env, invocation| {
            if !has_visible_blocks() {
                return Ok(Outcome::Proceed);
            }

            let Some(Value::Object(block)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            Ok(
                if is_visible(env, mappings, block, mappings.get_state_id.is_some())? {
                    Outcome::Proceed
                } else {
                    Outcome::Return(Value::Boolean(false))
                },
            )
        },
    )?;

    crate::argentum::install_block_filter(env, classes, mappings)?;

    if let Some(opaque) = &mappings.vis_graph_opaque {
        neon_jvm::hook_guarded(env, classes, opaque, has_visible_blocks, |_, _| {
            Ok(if has_visible_blocks() {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        })?;
    }

    Ok(())
}

pub(crate) fn install_full_bright(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    if FULL_BRIGHT_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.update_lightmap,
        has_full_bright,
        move |env, invocation| {
            if !has_full_bright() {
                return Ok(Outcome::Proceed);
            }

            let settings = env.with_local_frame(4, |env| {
                let backend = neon_sdk::backend()?;
                let minecraft =
                    backend
                        .classes()
                        .call_static_object(env, &mappings.get_minecraft, &[])?;
                let settings = field_object(env, &minecraft, &mappings.game_settings)?;

                Ok::<_, DetourError>(
                    env.new_global_ref(settings)
                        .map_err(neon_jvm::JvmError::from)?,
                )
            })?;
            let gamma = field_float(env, &settings, &mappings.gamma_setting)?;

            set_field_float(env, &settings, &mappings.gamma_setting, 100.0)?;

            let result = invocation.call_original(env);

            set_field_float(env, &settings, &mappings.gamma_setting, gamma)?;

            Ok(Outcome::Return(result?))
        },
    )?;

    Ok(())
}

pub(crate) fn with_player_rotation<'local, T>(
    env: &mut Env<'local>,
    mappings: &Mappings,
    player: &JObject,
    silent: SilentRotation,
    action: impl FnOnce(&mut Env<'local>) -> Result<T, DetourError>,
) -> Result<T, DetourError> {
    let saved = save_rotation(env, mappings, player)?;

    apply_rotation(env, mappings, player, silent.current, silent.previous)?;

    let result = action(env);
    let restore = apply_rotation(env, mappings, player, saved.current, saved.previous);

    result.and_then(|value| restore.map(|()| value))
}

fn install_on_update(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.player_on_update,
        has_silent_rotation,
        move |env, invocation| {
            let Some(silent) = silent_rotation() else {
                return Ok(Outcome::Proceed);
            };

            let Some(player) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let player = env.new_local_ref(player)?;
            let saved = save_rotation(env, mappings, &player)?;
            let saved_arm_yaw = field_float(env, &player, &mappings.render_arm_yaw)?;
            let saved_arm_pitch = field_float(env, &player, &mappings.render_arm_pitch)?;

            *ACTIVE_CAMERA_YAW.lock() = Some(saved.current.yaw);

            let result: Result<Value<'_>, DetourError> = (|| {
                apply_rotation(env, mappings, &player, silent.current, silent.previous)?;
                Ok(invocation.call_original(env)?)
            })();

            *ACTIVE_CAMERA_YAW.lock() = None;

            let restore = apply_rotation(env, mappings, &player, saved.current, saved.previous);
            let arm_fix = (|| -> Result<(), DetourError> {
                set_field_float(env, &player, &mappings.prev_render_arm_yaw, saved_arm_yaw)?;
                set_field_float(
                    env,
                    &player,
                    &mappings.prev_render_arm_pitch,
                    saved_arm_pitch,
                )?;
                set_field_float(
                    env,
                    &player,
                    &mappings.render_arm_yaw,
                    saved_arm_yaw + (saved.current.yaw - saved_arm_yaw) * 0.5,
                )?;
                set_field_float(
                    env,
                    &player,
                    &mappings.render_arm_pitch,
                    saved_arm_pitch + (saved.current.pitch - saved_arm_pitch) * 0.5,
                )?;
                Ok(())
            })();

            result
                .and_then(|value| restore.map(|()| value))
                .and_then(|value| arm_fix.map(|()| Outcome::Return(value)))
        },
    )?;

    Ok(())
}

fn install_block_animation(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.item_in_use_count,
        has_block_animation,
        move |env, invocation| {
            Ok(if is_local_player(env, mappings, invocation.receiver())? {
                Outcome::Return(Value::Int(1))
            } else {
                Outcome::Proceed
            })
        },
    )?;

    Ok(())
}

fn install_move_input(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.update_player_move_state,
        || {
            has_silent_rotation()
                || freecam_active()
                || movement_input_override().is_active()
                || item_use_movement().is_some()
                || has_inventory_move()
        },
        move |env, invocation| {
            if has_inventory_move() {
                press_held_movement_keys(env, mappings)?;
            }

            let silent = silent_rotation();
            let input_override = movement_input_override();
            let item_use = item_use_movement();

            if silent.is_none()
                && !input_override.is_active()
                && item_use.is_none()
                && !freecam_active()
            {
                return Ok(Outcome::Proceed);
            }

            let result = invocation.call_original(env)?;

            let Some(input) = invocation.receiver() else {
                return Ok(Outcome::Return(result));
            };

            if freecam_active() {
                set_freecam_input(FreecamInput {
                    forward: field_float(env, input, &mappings.move_forward)?,
                    strafe: field_float(env, input, &mappings.move_strafe)?,
                    up: field_bool(env, input, &mappings.input_jump)?,
                    down: field_bool(env, input, &mappings.input_sneak)?,
                });
                set_field_float(env, input, &mappings.move_forward, 0.0)?;
                set_field_float(env, input, &mappings.move_strafe, 0.0)?;
                set_field_bool(env, input, &mappings.input_jump, false)?;
                set_field_bool(env, input, &mappings.input_sneak, false)?;

                return Ok(Outcome::Return(result));
            }

            if input_override.force_forward {
                let current_forward = field_float(env, input, &mappings.move_forward)?;

                if current_forward < 1.0 {
                    set_field_float(
                        env,
                        input,
                        &mappings.move_forward,
                        (current_forward + 1.0).clamp(0.0, 1.0),
                    )?;
                }
            }

            if input_override.force_jump {
                set_field_bool(env, input, &mappings.input_jump, true)?;
            }

            if let Some(silent) = silent
                && silent.correct_movement
                && let Some(camera_yaw) = *ACTIVE_CAMERA_YAW.lock()
            {
                let forward = field_float(env, input, &mappings.move_forward)?;
                let strafe = field_float(env, input, &mappings.move_strafe)?;

                if forward != 0.0 || strafe != 0.0 {
                    let (fixed_forward, fixed_strafe) =
                        correct_movement_input(forward, strafe, camera_yaw, silent.current.yaw);

                    set_field_float(env, input, &mappings.move_forward, fixed_forward)?;
                    set_field_float(env, input, &mappings.move_strafe, fixed_strafe)?;
                }
            }

            if let Some(item_use) = item_use {
                let forward = field_float(env, input, &mappings.move_forward)?;
                let strafe = field_float(env, input, &mappings.move_strafe)?;

                if forward != 0.0 || strafe != 0.0 {
                    env.with_local_frame(8, |env| {
                        let backend = neon_sdk::backend()?;
                        let classes = backend.classes();
                        let minecraft =
                            classes.call_static_object(env, &mappings.get_minecraft, &[])?;
                        let player = field_object(env, &minecraft, &mappings.the_player)?;

                        if player.is_null() {
                            return Ok::<(), DetourError>(());
                        }

                        let riding = field_object(env, &player, &mappings.riding_entity)?;

                        if !riding.is_null() || !call_bool(env, &player, &mappings.is_using_item)? {
                            return Ok(());
                        }

                        let scale = item_use.input_scale;
                        let scaled_forward = forward * scale;

                        set_field_float(env, input, &mappings.move_forward, scaled_forward)?;
                        set_field_float(env, input, &mappings.move_strafe, strafe * scale)?;

                        if scaled_forward * 0.2 >= 0.8
                            && !call_bool(env, &player, &mappings.is_sprinting)?
                            && !call_bool(env, &player, &mappings.is_sneaking)?
                        {
                            let settings = field_object(env, &minecraft, &mappings.game_settings)?;
                            let sprint_key =
                                field_object(env, &settings, &mappings.key_bind_sprint)?;

                            if field_bool(env, &sprint_key, &mappings.key_pressed)? {
                                call_method(
                                    env,
                                    &player,
                                    &mappings.set_sprinting,
                                    &[JValue::Bool(true)],
                                )?;
                            }
                        }

                        Ok(())
                    })?;
                }
            }

            Ok(Outcome::Return(result))
        },
    )?;

    Ok(())
}

fn press_held_movement_keys(env: &mut Env, mappings: &Mappings) -> Result<(), DetourError> {
    env.with_local_frame(16, |env| {
        let backend = neon_sdk::backend()?;
        let classes = backend.classes();
        let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
        let screen = field_object(env, &minecraft, &mappings.current_screen)?;

        let kind = if screen.is_null() {
            ScreenKind::None
        } else if classes.is_instance(env, &screen, mappings.gui_chat_class)? {
            ScreenKind::Chat
        } else if classes.is_instance(env, &screen, mappings.gui_container_class)? {
            ScreenKind::Container
        } else {
            ScreenKind::Other
        };
        let allowed = dispatch_inventory_move(env, kind)?;

        if !allowed {
            return Ok(());
        }

        let settings = field_object(env, &minecraft, &mappings.game_settings)?;

        for (binding, releases) in [
            (&mappings.key_bind_forward, true),
            (&mappings.key_bind_back, true),
            (&mappings.key_bind_left, true),
            (&mappings.key_bind_right, true),
            (&mappings.key_bind_jump, true),
            (&mappings.key_bind_sprint, false),
        ] {
            let key = field_object(env, &settings, binding)?;
            let code = field_int(env, &key, &mappings.key_code)?;

            if code <= 0 {
                continue;
            }

            let held = classes
                .call_static(
                    env,
                    &Member::new("org.lwjgl.input.Keyboard", "isKeyDown", "(I)Z"),
                    &[JValue::Int(code)],
                )?
                .z()?;

            let releases = releases || SPRINT_SYNCED.swap(held, Ordering::Relaxed);

            if held || releases {
                set_field_bool(env, &key, &mappings.key_pressed, held)?;
            }
        }

        Ok(())
    })
}

fn install_render_living(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.do_render_entity,
        has_silent_rotation,
        move |env, invocation| {
            let Some(silent) = silent_rotation() else {
                return Ok(Outcome::Proceed);
            };

            let Some(Value::Object(entity)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            if entity.is_null() {
                return Ok(Outcome::Proceed);
            }

            let is_local = env.with_local_frame(4, |env| {
                let backend = neon_sdk::backend()?;
                let classes = backend.classes();
                let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
                let player = field_object(env, &minecraft, &mappings.the_player)?;

                if player.is_null() {
                    return Ok::<bool, DetourError>(false);
                }

                Ok(env
                    .is_same_object(entity, &player)
                    .map_err(neon_jvm::JvmError::from)?)
            })?;

            if !is_local {
                return Ok(Outcome::Proceed);
            }

            let entity = env.new_local_ref(entity)?;
            let saved_pitch = field_float(env, &entity, &mappings.rotation_pitch)?;
            let saved_prev_pitch = field_float(env, &entity, &mappings.prev_rotation_pitch)?;

            let result: Result<Value<'_>, DetourError> = (|| {
                set_field_float(env, &entity, &mappings.rotation_pitch, silent.current.pitch)?;
                set_field_float(
                    env,
                    &entity,
                    &mappings.prev_rotation_pitch,
                    silent.previous.pitch,
                )?;
                Ok(invocation.call_original(env)?)
            })();

            let restore_pitch =
                set_field_float(env, &entity, &mappings.rotation_pitch, saved_pitch);
            let restore_prev = set_field_float(
                env,
                &entity,
                &mappings.prev_rotation_pitch,
                saved_prev_pitch,
            );

            result
                .and_then(|value| restore_pitch.map(|()| value).map_err(DetourError::from))
                .and_then(|value| {
                    restore_prev
                        .map(|()| Outcome::Return(value))
                        .map_err(DetourError::from)
                })
        },
    )?;

    Ok(())
}

fn install_model_pitch(
    env: &mut Env,
    classes: &GameClasses,
    mappings: &'static Mappings,
) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &mappings.set_rotation_angles,
        has_silent_rotation,
        move |env, invocation| {
            let Some(silent) = silent_rotation() else {
                return Ok(Outcome::Proceed);
            };

            let Some(Value::Object(entity)) = invocation.arguments().get(6) else {
                return Ok(Outcome::Proceed);
            };

            if entity.is_null() {
                return Ok(Outcome::Proceed);
            }

            let partial_tick = env.with_local_frame(8, |env| {
                let backend = neon_sdk::backend()?;
                let classes = backend.classes();
                let minecraft = classes.call_static_object(env, &mappings.get_minecraft, &[])?;
                let player = field_object(env, &minecraft, &mappings.the_player)?;

                if player.is_null()
                    || !env
                        .is_same_object(entity, &player)
                        .map_err(neon_jvm::JvmError::from)?
                {
                    return Ok::<Option<f32>, DetourError>(None);
                }

                let timer = field_object(env, &minecraft, &mappings.timer)?;
                let partial = field_float(env, &timer, &mappings.render_partial_ticks)?;

                Ok(Some(partial))
            })?;

            let Some(partial_tick) = partial_tick else {
                return Ok(Outcome::Proceed);
            };

            let pitch = silent.previous.pitch
                + (silent.current.pitch - silent.previous.pitch) * partial_tick;

            let args = match invocation.arguments() {
                [
                    Value::Float(a0),
                    Value::Float(a1),
                    Value::Float(a2),
                    Value::Float(a3),
                    Value::Float(_),
                    Value::Float(a5),
                    Value::Object(entity),
                ] => [
                    Value::Float(*a0),
                    Value::Float(*a1),
                    Value::Float(*a2),
                    Value::Float(*a3),
                    Value::Float(pitch),
                    Value::Float(*a5),
                    Value::Object(env.new_local_ref(entity)?),
                ],
                _ => return Ok(Outcome::Proceed),
            };

            let result = invocation.call_original_with(env, &args)?;

            Ok(Outcome::Return(result))
        },
    )?;

    Ok(())
}

fn save_rotation(
    env: &mut Env,
    mappings: &Mappings,
    entity: &JObject,
) -> Result<SavedRotation, DetourError> {
    Ok(SavedRotation {
        current: Rotation {
            yaw: field_float(env, entity, &mappings.rotation_yaw)?,
            pitch: field_float(env, entity, &mappings.rotation_pitch)?,
        },
        previous: Rotation {
            yaw: field_float(env, entity, &mappings.prev_rotation_yaw)?,
            pitch: field_float(env, entity, &mappings.prev_rotation_pitch)?,
        },
    })
}

fn apply_rotation(
    env: &mut Env,
    mappings: &Mappings,
    entity: &JObject,
    current: Rotation,
    previous: Rotation,
) -> Result<(), DetourError> {
    set_field_float(env, entity, &mappings.rotation_yaw, current.yaw)?;
    set_field_float(env, entity, &mappings.rotation_pitch, current.pitch)?;
    set_field_float(env, entity, &mappings.prev_rotation_yaw, previous.yaw)?;
    set_field_float(env, entity, &mappings.prev_rotation_pitch, previous.pitch)?;

    Ok(())
}

pub(crate) fn is_visible(
    env: &mut Env,
    mappings: &Mappings,
    value: &JObject,
    is_state: bool,
) -> Result<bool, DetourError> {
    if value.is_null() {
        return Ok(false);
    }

    let backend = neon_sdk::backend()?;
    let classes = backend.classes();

    let state = match (&mappings.get_state_id, is_state) {
        (Some(state_id), true) => {
            let raw = classes
                .call_static(env, state_id, &[JValue::Object(value)])?
                .i()?;

            BlockState((raw & 0xFFF) << 4 | (raw >> 12 & 0xF))
        }

        _ => {
            let id = classes
                .call_static(env, &mappings.get_id_from_block, &[JValue::Object(value)])?
                .i()?;

            BlockState(id << 4)
        }
    };

    Ok(is_block_visible(state))
}
