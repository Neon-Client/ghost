use std::cell::Cell;

use jni::Env;
use neon_jvm::{DetourResult, Invocation, Outcome, Value};

use super::{Event, Registry, sealed::Subscribable};
use crate::{
    Entity, GameMethod, SdkError, Vec3,
    game::{hook, hook_guarded},
};

neon_tls::local! {
    static ATTACK_VELOCITY: Cell<Option<Vec3>> = const { Cell::new(None) };
}

#[derive(Debug)]
pub struct AttackSlowdown {
    pub motion: f64,
    pub keep_sprint: bool,
}

impl Event for AttackSlowdown {}

impl Subscribable for AttackSlowdown {
    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<AttackSlowdown> = Registry::new();

        &REGISTRY
    }

    fn install(env: &mut Env) -> Result<(), SdkError> {
        hook(env, GameMethod::AttackSlowdown, attack)?;
        hook_guarded(env, GameMethod::SetSprinting, is_attacking, set_sprinting)
    }
}

fn is_attacking() -> bool {
    ATTACK_VELOCITY.get().is_some()
}

fn attack<'local>(
    env: &mut Env<'local>,
    invocation: &mut Invocation<'local>,
) -> DetourResult<'local> {
    let Some(player) = invocation.receiver() else {
        return Ok(Outcome::Proceed);
    };

    let velocity = Entity::new(env.new_global_ref(player)?).velocity(env)?;

    let previous = ATTACK_VELOCITY.replace(Some(velocity));
    let result = invocation.call_original(env);

    ATTACK_VELOCITY.set(previous);

    Ok(Outcome::Return(result?))
}

fn set_sprinting<'local>(
    env: &mut Env<'local>,
    invocation: &mut Invocation<'local>,
) -> DetourResult<'local> {
    let (Some(player), Some(Value::Boolean(false))) =
        (invocation.receiver(), invocation.arguments().first())
    else {
        return Ok(Outcome::Proceed);
    };

    let Some(velocity) = ATTACK_VELOCITY.take() else {
        return Ok(Outcome::Proceed);
    };

    let player = Entity::new(env.new_global_ref(player)?);
    let mut event = AttackSlowdown {
        motion: 0.6,
        keep_sprint: false,
    };

    AttackSlowdown::registry().dispatch(env, &mut event, |_| false)?;

    let current = player.velocity(env)?;

    player.set_velocity(
        env,
        Vec3 {
            x: velocity.x * event.motion,
            y: current.y,
            z: velocity.z * event.motion,
        },
    )?;

    Ok(if event.keep_sprint {
        Outcome::Cancel
    } else {
        Outcome::Proceed
    })
}
