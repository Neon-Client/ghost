use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

use jni::{Env, JValue, objects::JObject};
use neon_jvm::{
    DetourError, GameClasses, Outcome, Value, call_bool, call_float, call_method, call_object,
    field_double, field_float, field_object, set_field_float, set_field_object,
};
use neon_sdk::{
    BlockState, FreecamInput, GameVersion, Rotation, ScreenKind, SdkError, correct_movement_keys,
    disables_camera_clipping, dispatch_inventory_move, freecam_active, freecam_turn,
    has_full_bright, has_hidden_nametags, has_ignore_horizontal_velocity, has_inventory_move,
    has_silent_rotation, has_visible_blocks, hides_hurt_effect, is_block_visible,
    is_nametag_hidden, item_use_movement, movement_input_override, set_freecam_input,
    silent_rotation, take_ignore_horizontal_velocity,
};

use crate::{keyboard, mappings::MOJANG};

static INSTALLED: AtomicBool = AtomicBool::new(false);
static NAMETAG_INSTALLED: AtomicBool = AtomicBool::new(false);
static VELOCITY_INSTALLED: AtomicBool = AtomicBool::new(false);
static CAMERA_INSTALLED: AtomicBool = AtomicBool::new(false);
static BLOCK_FILTER_INSTALLED: AtomicBool = AtomicBool::new(false);
static FULL_BRIGHT_INSTALLED: AtomicBool = AtomicBool::new(false);
static FREECAM_INSTALLED: AtomicBool = AtomicBool::new(false);
static SPRINT_SYNCED: AtomicBool = AtomicBool::new(false);
static ACTIVE_CAMERA_YAW: Mutex<Option<f32>> = Mutex::new(None);
static IN_VIEW_ROT: AtomicUsize = AtomicUsize::new(0);

struct SavedRotation {
    current: Rotation,
    previous: Rotation,
}

pub(crate) fn install(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    install_view_vector(env, classes)?;
    install_local_tick(env, classes)?;

    let _ = install_send_position(env, classes);
    let _ = install_slow_due_to_using_item(env, classes);

    install_keyboard_input(env, classes)?;
    install_render_pitch(env, classes)?;

    Ok(())
}

pub(crate) fn install_nametag_filter(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if NAMETAG_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    for member in [
        &MOJANG.render.entity_should_show_name,
        &MOJANG.render.living_should_show_name,
    ] {
        let _ = neon_jvm::hook_guarded(
            env,
            classes,
            member,
            has_hidden_nametags,
            move |env, invocation| {
                if !has_hidden_nametags() {
                    return Ok(Outcome::Proceed);
                }

                let Some(Value::Object(entity)) = invocation.arguments().first() else {
                    return Ok(Outcome::Proceed);
                };

                if entity.is_null() {
                    return Ok(Outcome::Proceed);
                }

                let id = call_method(env, entity, &MOJANG.entity.get_id, &[])?.i()?;

                Ok(if is_nametag_hidden(id) {
                    Outcome::Return(Value::Boolean(false))
                } else {
                    Outcome::Proceed
                })
            },
        );
    }

    Ok(())
}

pub(crate) fn install_block_filter(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if BLOCK_FILTER_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.render.should_render_face,
        has_visible_blocks,
        |env, invocation| {
            if !has_visible_blocks() {
                return Ok(Outcome::Proceed);
            }

            let [Value::Object(state), Value::Object(neighbor), ..] = invocation.arguments() else {
                return Ok(Outcome::Proceed);
            };

            Ok(Outcome::Return(Value::Boolean(
                is_visible(env, state)? || is_visible(env, neighbor)?,
            )))
        },
    )?;

    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.render.sodium_face_culled,
        has_visible_blocks,
        |env, invocation| {
            let Some(context) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            if !has_visible_blocks() {
                return Ok(Outcome::Proceed);
            }

            let state = field_object(env, context, &MOJANG.render.sodium_context_state)?;

            Ok(if is_visible(env, &state)? {
                Outcome::Return(Value::Boolean(false))
            } else {
                Outcome::Proceed
            })
        },
    );
    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.render.sodium_render_model,
        has_visible_blocks,
        |env, invocation| {
            if !has_visible_blocks() {
                return Ok(Outcome::Proceed);
            }

            let Some(Value::Object(state)) = invocation.arguments().get(1) else {
                return Ok(Outcome::Proceed);
            };

            Ok(if is_visible(env, state)? {
                Outcome::Proceed
            } else {
                Outcome::Cancel
            })
        },
    );

    Ok(())
}

pub(crate) fn install_full_bright(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if FULL_BRIGHT_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.render.extract_lightmap,
        has_full_bright,
        |env, invocation| {
            let result = invocation.call_original(env)?;

            if has_full_bright()
                && let Some(Value::Object(state)) = invocation.arguments().first()
                && !state.is_null()
            {
                set_field_float(env, state, &MOJANG.render.night_vision_intensity, 1.0)?;
            }

            Ok(Outcome::Return(result))
        },
    )?;

    Ok(())
}

fn is_visible(env: &mut Env, state: &JObject) -> Result<bool, DetourError> {
    if state.is_null() {
        return Ok(false);
    }

    let id = neon_sdk::backend()?
        .classes()
        .call_static(env, &MOJANG.world.block_state_id, &[JValue::Object(state)])?
        .i()?;

    Ok(is_block_visible(BlockState(id)))
}

fn freeze_input(env: &mut Env, classes: &GameClasses, input: &JObject) -> Result<(), DetourError> {
    let presses = field_object(env, input, &MOJANG.client.key_presses)?;

    if !presses.is_null() {
        let forward = call_bool(env, &presses, &MOJANG.client.input_forward)?;
        let backward = call_bool(env, &presses, &MOJANG.client.input_backward)?;
        let left = call_bool(env, &presses, &MOJANG.client.input_left)?;
        let right = call_bool(env, &presses, &MOJANG.client.input_right)?;
        let axis = |positive: bool, negative: bool| match (positive, negative) {
            (true, false) => 1.0,
            (false, true) => -1.0,
            _ => 0.0,
        };

        set_freecam_input(FreecamInput {
            forward: axis(forward, backward),
            strafe: axis(left, right),
            up: call_bool(env, &presses, &MOJANG.client.input_jump)?,
            down: call_bool(env, &presses, &MOJANG.client.input_shift)?,
        });
    }

    let none = classes.new_object(env, &MOJANG.client.new_input, &[JValue::Bool(false); 7])?;
    let still = classes.new_object(
        env,
        &MOJANG.world.new_vec2,
        &[JValue::Float(0.0), JValue::Float(0.0)],
    )?;

    set_field_object(env, input, &MOJANG.client.key_presses, &none)?;
    set_field_object(env, input, &MOJANG.client.move_vector_field, &still)?;

    Ok(())
}

pub(crate) fn install_freecam_hooks(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if FREECAM_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.client.start_attack,
        freecam_active,
        |_, _| {
            Ok(if freecam_active() {
                Outcome::Return(Value::Boolean(false))
            } else {
                Outcome::Proceed
            })
        },
    )?;

    for member in [
        &MOJANG.client.start_use_item,
        &MOJANG.entity.continue_attack,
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
        &MOJANG.entity.turn,
        freecam_active,
        |env, invocation| {
            if !freecam_active() || !is_local_player(env, invocation.receiver())? {
                return Ok(Outcome::Proceed);
            }

            if let [Value::Double(yaw), Value::Double(pitch), ..] = invocation.arguments() {
                freecam_turn(*yaw as f32, *pitch as f32);
            }

            Ok(Outcome::Cancel)
        },
    )?;

    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.is_controlled_camera,
        freecam_active,
        |_, _| {
            Ok(if freecam_active() {
                Outcome::Return(Value::Boolean(true))
            } else {
                Outcome::Proceed
            })
        },
    )?;

    Ok(())
}

fn is_local_player(env: &mut Env, entity: Option<&JObject>) -> Result<bool, DetourError> {
    let Some(entity) = entity else {
        return Ok(false);
    };

    let backend = neon_sdk::backend()?;
    let classes = backend.classes();

    env.with_local_frame(4, |env| {
        let minecraft = classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
        let player = field_object(env, &minecraft, &MOJANG.client.player)?;

        Ok(!player.is_null()
            && env
                .is_same_object(entity, &player)
                .map_err(neon_jvm::JvmError::from)?)
    })
}

pub(crate) fn install_camera_hooks(
    env: &mut Env,
    classes: &GameClasses,
    version: GameVersion,
) -> Result<(), SdkError> {
    if CAMERA_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.render.bob_hurt,
        hides_hurt_effect,
        |_, _| {
            Ok(if hides_hurt_effect() {
                Outcome::Cancel
            } else {
                Outcome::Proceed
            })
        },
    );
    let _ = neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.render.camera_max_zoom,
        disables_camera_clipping,
        |_, invocation| {
            Ok(match invocation.arguments().first() {
                Some(Value::Float(distance)) if disables_camera_clipping() => {
                    Outcome::Return(Value::Float(*distance))
                }

                _ => Outcome::Proceed,
            })
        },
    );

    if version == GameVersion::V26_4 {
        let _ = neon_jvm::hook_guarded(
            env,
            classes,
            &MOJANG.render.submit_block_sprite,
            disables_camera_clipping,
            |_, _| {
                Ok(if disables_camera_clipping() {
                    Outcome::Cancel
                } else {
                    Outcome::Proceed
                })
            },
        );
    }

    Ok(())
}

pub(crate) fn install_velocity_hook(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    if VELOCITY_INSTALLED.swap(true, Ordering::SeqCst) {
        return Ok(());
    }

    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.set_delta_movement_vec,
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
                let minecraft =
                    classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
                let player = field_object(env, &minecraft, &MOJANG.client.player)?;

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

            let Some(Value::Object(incoming)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            if incoming.is_null() {
                return Ok(Outcome::Proceed);
            }

            let current = call_object(env, entity, &MOJANG.entity.delta_movement)?;
            let cur_x = field_double(env, &current, &MOJANG.world.vec_x)?;
            let new_y = field_double(env, incoming, &MOJANG.world.vec_y)?;
            let cur_z = field_double(env, &current, &MOJANG.world.vec_z)?;

            let backend = neon_sdk::backend()?;
            let classes = backend.classes();
            let preserved = classes.new_object(
                env,
                &MOJANG.world.new_vec,
                &[
                    JValue::Double(cur_x),
                    JValue::Double(new_y),
                    JValue::Double(cur_z),
                ],
            )?;

            let result = invocation.call_original_with(env, &[Value::Object(preserved)])?;

            Ok(Outcome::Return(result))
        },
    )?;

    Ok(())
}

fn install_view_vector(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.get_view_vector,
        has_silent_rotation,
        move |env, invocation| {
            let Some(silent) = silent_rotation().filter(|silent| silent.raytrace) else {
                return Ok(Outcome::Proceed);
            };

            let Some(entity) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let Some(&Value::Float(_partial_tick)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            let is_local = env.with_local_frame(4, |env| {
                let backend = neon_sdk::backend()?;
                let classes = backend.classes();
                let minecraft =
                    classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
                let player = field_object(env, &minecraft, &MOJANG.client.player)?;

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

            let (yaw, pitch) = (silent.current.yaw, silent.current.pitch);

            let (yaw_sin, yaw_cos) = f64::from(yaw).to_radians().sin_cos();
            let (pitch_sin, pitch_cos) = f64::from(pitch).to_radians().sin_cos();
            let backend = neon_sdk::backend()?;
            let classes = backend.classes();

            let vector = classes.new_object(
                env,
                &MOJANG.world.new_vec,
                &[
                    JValue::Double(-yaw_sin * pitch_cos),
                    JValue::Double(-pitch_sin),
                    JValue::Double(yaw_cos * pitch_cos),
                ],
            )?;

            Ok(Outcome::Return(Value::Object(vector)))
        },
    )?;

    Ok(())
}

fn install_local_tick(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.local_tick,
        has_silent_rotation,
        move |env, invocation| {
            let Some(silent) = silent_rotation() else {
                return Ok(Outcome::Proceed);
            };

            let Some(player) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let player = env.new_local_ref(player)?;
            let saved = save_rotation(env, &player)?;
            let saved_bob = field_float(env, &player, &MOJANG.entity.y_bob)
                .ok()
                .zip(field_float(env, &player, &MOJANG.entity.x_bob).ok());

            *ACTIVE_CAMERA_YAW.lock().unwrap() = Some(saved.current.yaw);

            let result: Result<Value<'_>, DetourError> = (|| {
                apply_rotation(env, &player, silent.current, silent.previous)?;
                Ok(invocation.call_original(env)?)
            })();

            *ACTIVE_CAMERA_YAW.lock().unwrap() = None;

            let restore = apply_rotation(env, &player, saved.current, saved.previous);

            if let Some((saved_y_bob, saved_x_bob)) = saved_bob {
                let _ = set_field_float(env, &player, &MOJANG.entity.y_bob_o, saved_y_bob);
                let _ = set_field_float(env, &player, &MOJANG.entity.x_bob_o, saved_x_bob);
                let _ = set_field_float(
                    env,
                    &player,
                    &MOJANG.entity.y_bob,
                    saved_y_bob + (saved.current.yaw - saved_y_bob) * 0.5,
                );
                let _ = set_field_float(
                    env,
                    &player,
                    &MOJANG.entity.x_bob,
                    saved_x_bob + (saved.current.pitch - saved_x_bob) * 0.5,
                );
            }

            result.and_then(|value| restore.map(|()| Outcome::Return(value)))
        },
    )?;

    Ok(())
}

fn install_send_position(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.send_position,
        has_silent_rotation,
        move |env, invocation| {
            let Some(silent) = silent_rotation() else {
                return Ok(Outcome::Proceed);
            };

            if ACTIVE_CAMERA_YAW.lock().unwrap().is_some() {
                return Ok(Outcome::Proceed);
            }

            let Some(player) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let player = env.new_local_ref(player)?;
            let saved = save_rotation(env, &player)?;

            let result: Result<Value<'_>, DetourError> = (|| {
                apply_rotation(env, &player, silent.current, silent.previous)?;
                Ok(invocation.call_original(env)?)
            })();

            let restore = apply_rotation(env, &player, saved.current, saved.previous);

            result.and_then(|value| restore.map(|()| Outcome::Return(value)))
        },
    )?;

    Ok(())
}

fn install_slow_due_to_using_item(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.is_slow_due_to_using_item,
        || item_use_movement().is_some_and(|movement| movement.allow_sprint),
        move |_env, _invocation| {
            if item_use_movement().is_some_and(|movement| movement.allow_sprint) {
                return Ok(Outcome::Return(Value::Boolean(false)));
            }

            Ok(Outcome::Proceed)
        },
    )?;

    Ok(())
}

fn install_keyboard_input(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.client.keyboard_input_tick,
        || {
            has_silent_rotation()
                || freecam_active()
                || movement_input_override().is_active()
                || item_use_movement().is_some()
                || has_inventory_move()
        },
        move |env, invocation| {
            if has_inventory_move() {
                press_held_movement_keys(env)?;
            }

            let silent = silent_rotation();
            let camera_yaw = if silent.is_some() {
                *ACTIVE_CAMERA_YAW.lock().unwrap()
            } else {
                None
            };
            let input_override = movement_input_override();
            let item_use = item_use_movement();

            if camera_yaw.is_none()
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

            let backend = neon_sdk::backend()?;
            let classes = backend.classes();

            if freecam_active() {
                freeze_input(env, classes, input)?;

                return Ok(Outcome::Return(result));
            }

            if input_override.is_active()
                && let Ok(presses) = field_object(env, input, &MOJANG.client.key_presses)
                && !presses.is_null()
                && let (
                    Ok(mut fwd),
                    Ok(bwd),
                    Ok(left),
                    Ok(right),
                    Ok(mut jump),
                    Ok(shift),
                    Ok(sprint),
                ) = (
                    call_bool(env, &presses, &MOJANG.client.input_forward),
                    call_bool(env, &presses, &MOJANG.client.input_backward),
                    call_bool(env, &presses, &MOJANG.client.input_left),
                    call_bool(env, &presses, &MOJANG.client.input_right),
                    call_bool(env, &presses, &MOJANG.client.input_jump),
                    call_bool(env, &presses, &MOJANG.client.input_shift),
                    call_bool(env, &presses, &MOJANG.client.input_sprint),
                )
            {
                if input_override.force_forward {
                    fwd = true;
                }

                if input_override.force_jump {
                    jump = true;
                }

                if let Ok(new_presses) = classes.new_object(
                    env,
                    &MOJANG.client.new_input,
                    &[
                        JValue::Bool(fwd),
                        JValue::Bool(bwd),
                        JValue::Bool(left),
                        JValue::Bool(right),
                        JValue::Bool(jump),
                        JValue::Bool(shift),
                        JValue::Bool(sprint),
                    ],
                ) {
                    let _ = set_field_object(env, input, &MOJANG.client.key_presses, &new_presses);
                }

                let mut vec_f = if fwd == bwd {
                    0.0_f32
                } else if fwd {
                    1.0
                } else {
                    -1.0
                };
                let mut vec_s = if left == right {
                    0.0_f32
                } else if left {
                    1.0
                } else {
                    -1.0
                };

                let len = vec_f.hypot(vec_s);

                if len > 1.0 {
                    vec_f /= len;
                    vec_s /= len;
                }

                if let Ok(updated) = classes.new_object(
                    env,
                    &MOJANG.world.new_vec2,
                    &[JValue::Float(vec_s), JValue::Float(vec_f)],
                ) {
                    let _ =
                        set_field_object(env, input, &MOJANG.client.move_vector_field, &updated);
                }
            }

            if let (Some(silent), Some(camera_yaw)) = (silent, camera_yaw)
                && silent.correct_movement
            {
                let vector = call_object(env, input, &MOJANG.client.move_vector)?;
                let strafe = field_float(env, &vector, &MOJANG.world.vec2_x)?;
                let forward = field_float(env, &vector, &MOJANG.world.vec2_y)?;

                if forward != 0.0 || strafe != 0.0 {
                    let (fixed_forward, fixed_strafe) =
                        correct_movement_keys(forward, strafe, camera_yaw, silent.current.yaw);
                    let mut vec_f = f32::from(fixed_forward);
                    let mut vec_s = f32::from(fixed_strafe);

                    let len = vec_f.hypot(vec_s);

                    if len > 1.0 {
                        vec_f /= len;
                        vec_s /= len;
                    }

                    let updated = classes.new_object(
                        env,
                        &MOJANG.world.new_vec2,
                        &[JValue::Float(vec_s), JValue::Float(vec_f)],
                    )?;

                    set_field_object(env, input, &MOJANG.client.move_vector_field, &updated)?;

                    if let Ok(presses) = field_object(env, input, &MOJANG.client.key_presses)
                        && !presses.is_null()
                        && let (Ok(jump), Ok(shift), Ok(sprint)) = (
                            call_bool(env, &presses, &MOJANG.client.input_jump),
                            call_bool(env, &presses, &MOJANG.client.input_shift),
                            call_bool(env, &presses, &MOJANG.client.input_sprint),
                        )
                        && let Ok(new_presses) = classes.new_object(
                            env,
                            &MOJANG.client.new_input,
                            &[
                                JValue::Bool(fixed_forward > 0),
                                JValue::Bool(fixed_forward < 0),
                                JValue::Bool(fixed_strafe > 0),
                                JValue::Bool(fixed_strafe < 0),
                                JValue::Bool(jump),
                                JValue::Bool(shift),
                                JValue::Bool(sprint),
                            ],
                        )
                    {
                        let _ =
                            set_field_object(env, input, &MOJANG.client.key_presses, &new_presses);
                    }
                }
            }

            if let Some(item_use) = item_use {
                let using_item = env.with_local_frame(4, |env| {
                    let minecraft =
                        classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
                    let player = field_object(env, &minecraft, &MOJANG.client.player)?;

                    if player.is_null() {
                        return Ok::<bool, DetourError>(false);
                    }

                    if call_bool(env, &player, &MOJANG.entity.is_passenger)? {
                        return Ok(false);
                    }

                    Ok(call_bool(env, &player, &MOJANG.entity.is_using_item)?)
                })?;

                if using_item {
                    let vector = call_object(env, input, &MOJANG.client.move_vector)?;
                    let strafe = field_float(env, &vector, &MOJANG.world.vec2_x)?;
                    let forward = field_float(env, &vector, &MOJANG.world.vec2_y)?;

                    if forward != 0.0 || strafe != 0.0 {
                        let scale = item_use.input_scale;
                        let updated = classes.new_object(
                            env,
                            &MOJANG.world.new_vec2,
                            &[
                                JValue::Float(strafe * scale),
                                JValue::Float(forward * scale),
                            ],
                        )?;

                        set_field_object(env, input, &MOJANG.client.move_vector_field, &updated)?;
                    }
                }
            }

            Ok(Outcome::Return(result))
        },
    )?;

    Ok(())
}

fn press_held_movement_keys(env: &mut Env) -> Result<(), DetourError> {
    env.with_local_frame(16, |env| {
        let backend = neon_sdk::backend()?;
        let classes = backend.classes();
        let minecraft = classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
        let gui = field_object(env, &minecraft, &MOJANG.client.gui)?;

        if gui.is_null() {
            return Ok(());
        }

        let screen = call_object(env, &gui, &MOJANG.client.screen)?;

        let kind = if screen.is_null() {
            ScreenKind::None
        } else if classes.is_instance(
            env,
            &screen,
            "net.minecraft.client.gui.screens.ChatScreen",
        )? {
            ScreenKind::Chat
        } else if classes.is_instance(
            env,
            &screen,
            "net.minecraft.client.gui.screens.inventory.AbstractContainerScreen",
        )? {
            ScreenKind::Container
        } else {
            ScreenKind::Other
        };
        let allowed = dispatch_inventory_move(env, kind)?;

        if !allowed {
            return Ok(());
        }

        let options = field_object(env, &minecraft, &MOJANG.client.options)?;
        let version = backend.info().version;
        let keyboard = keyboard::key_type(env, classes, version)?;

        for (binding, releases) in [
            (&MOJANG.client.key_up, true),
            (&MOJANG.client.key_down, true),
            (&MOJANG.client.key_left, true),
            (&MOJANG.client.key_right, true),
            (&MOJANG.client.key_jump, true),
            (&MOJANG.client.key_sprint, false),
        ] {
            let mapping = field_object(env, &options, binding)?;
            let key = field_object(env, &mapping, &MOJANG.client.key_mapping_key)?;
            let kind = call_object(env, &key, &MOJANG.client.key_type)?;
            let code = call_method(env, &key, &MOJANG.client.key_value, &[])?.i()?;

            if code < 0
                || !env
                    .is_same_object(&kind, &keyboard)
                    .map_err(neon_jvm::JvmError::from)?
            {
                continue;
            }

            let held = keyboard::is_down(env, classes, version, &minecraft, code)?;

            let releases = releases || SPRINT_SYNCED.swap(held, Ordering::Relaxed);

            if held || releases {
                call_method(
                    env,
                    &mapping,
                    &MOJANG.client.set_key_down,
                    &[JValue::Bool(held)],
                )?;
            }
        }

        Ok(())
    })
}

fn install_render_pitch(env: &mut Env, classes: &GameClasses) -> Result<(), SdkError> {
    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.get_view_x_rot,
        has_silent_rotation,
        move |env, invocation| {
            if silent_rotation().is_none() {
                return Ok(Outcome::Proceed);
            }

            IN_VIEW_ROT.fetch_add(1, Ordering::SeqCst);

            let result = invocation.call_original(env);

            IN_VIEW_ROT.fetch_sub(1, Ordering::SeqCst);

            Ok(Outcome::Return(result?))
        },
    )?;

    neon_jvm::hook_guarded(
        env,
        classes,
        &MOJANG.entity.get_x_rot_partial,
        has_silent_rotation,
        move |env, invocation| {
            if IN_VIEW_ROT.load(Ordering::SeqCst) > 0 {
                return Ok(Outcome::Proceed);
            }

            let Some(silent) = silent_rotation() else {
                return Ok(Outcome::Proceed);
            };

            let Some(entity) = invocation.receiver() else {
                return Ok(Outcome::Proceed);
            };

            let Some(&Value::Float(partial_tick)) = invocation.arguments().first() else {
                return Ok(Outcome::Proceed);
            };

            let is_local = env.with_local_frame(4, |env| {
                let backend = neon_sdk::backend()?;
                let classes = backend.classes();
                let minecraft =
                    classes.call_static_object(env, &MOJANG.client.get_instance, &[])?;
                let player = field_object(env, &minecraft, &MOJANG.client.player)?;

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

            let pitch = if partial_tick == 1.0 {
                silent.current.pitch
            } else {
                silent.previous.pitch
                    + (silent.current.pitch - silent.previous.pitch) * partial_tick
            };

            Ok(Outcome::Return(Value::Float(pitch)))
        },
    )?;

    Ok(())
}

fn save_rotation(env: &mut Env, entity: &JObject) -> Result<SavedRotation, DetourError> {
    let current = Rotation {
        yaw: call_float(env, entity, &MOJANG.entity.get_y_rot)?,
        pitch: call_float(env, entity, &MOJANG.entity.get_x_rot)?,
    };
    let previous = Rotation {
        yaw: field_float(env, entity, &MOJANG.entity.y_rot_o).unwrap_or(current.yaw),
        pitch: field_float(env, entity, &MOJANG.entity.x_rot_o).unwrap_or(current.pitch),
    };

    Ok(SavedRotation { current, previous })
}

fn apply_rotation(
    env: &mut Env,
    entity: &JObject,
    current: Rotation,
    previous: Rotation,
) -> Result<(), DetourError> {
    call_method(
        env,
        entity,
        &MOJANG.entity.set_y_rot,
        &[JValue::Float(current.yaw)],
    )?;
    call_method(
        env,
        entity,
        &MOJANG.entity.set_x_rot,
        &[JValue::Float(current.pitch)],
    )?;

    let _ = set_field_float(env, entity, &MOJANG.entity.y_rot_o, previous.yaw);
    let _ = set_field_float(env, entity, &MOJANG.entity.x_rot_o, previous.pitch);

    Ok(())
}
