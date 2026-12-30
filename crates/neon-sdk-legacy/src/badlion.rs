use std::sync::atomic::{AtomicU32, Ordering};

use jni::{
    Env, JValue,
    objects::{JClass, JObject},
};
use neon_jvm::{GameClasses, JvmError, Member, call_bool, call_method, call_object, java_string};

const WRAPPER_CLASS: &str = "net.badlion.client.Wrapper";
const ENTITY_BOOST_PATH: [&str; 3] = [
    "getActiveModProfile",
    "getBetterframesConfig",
    "getAdvancedFpsBoost",
];
const ENFORCE_INTERVAL_FRAMES: u32 = 120;
const GET_CLASS: Member = Member::new("java.lang.Object", "getClass", "()Ljava/lang/Class;");
const GET_METHOD: Member = Member::new(
    "java.lang.Class",
    "getMethod",
    "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
);
const SET_ACCESSIBLE: Member = Member::new(
    "java.lang.reflect.AccessibleObject",
    "setAccessible",
    "(Z)V",
);
const INVOKE: Member = Member::new(
    "java.lang.reflect.Method",
    "invoke",
    "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
);
const IS_TRUE: Member = Member::new(
    "org.apache.commons.lang3.mutable.MutableBoolean",
    "isTrue",
    "()Z",
);
const SET_FALSE: Member = Member::new(
    "org.apache.commons.lang3.mutable.MutableBoolean",
    "setFalse",
    "()V",
);

static FRAMES: AtomicU32 = AtomicU32::new(0);

pub(crate) fn keep_entity_boost_disabled(env: &mut Env, classes: &GameClasses) {
    if !FRAMES
        .fetch_add(1, Ordering::Relaxed)
        .is_multiple_of(ENFORCE_INTERVAL_FRAMES)
    {
        return;
    }

    if disable_entity_boost(env, classes).is_err() {
        env.exception_clear();
    }
}

fn disable_entity_boost(env: &mut Env, classes: &GameClasses) -> Result<(), JvmError> {
    if !classes.exists(env, WRAPPER_CLASS)? {
        return Ok(());
    }

    let wrapper_class = classes.class(env, WRAPPER_CLASS)?;
    let wrapper_class: &JClass = &wrapper_class;
    let mut value = call_getter(env, wrapper_class, &JObject::null(), "getInstance")?;

    for getter in ENTITY_BOOST_PATH {
        if value.is_null() {
            return Ok(());
        }

        let class = call_object(env, &value, &GET_CLASS)?;

        value = call_getter(env, &class, &value, getter)?;
    }

    if !value.is_null() && call_bool(env, &value, &IS_TRUE)? {
        call_method(env, &value, &SET_FALSE, &[])?;
    }

    Ok(())
}

fn call_getter<'local>(
    env: &mut Env<'local>,
    class: &JObject,
    target: &JObject,
    name: &str,
) -> Result<JObject<'local>, JvmError> {
    let name = java_string(env, name)?;
    let method = call_method(
        env,
        class,
        &GET_METHOD,
        &[JValue::Object(&name), JValue::Object(&JObject::null())],
    )?
    .l()?;

    call_method(env, &method, &SET_ACCESSIBLE, &[JValue::Bool(true)])?;

    Ok(call_method(
        env,
        &method,
        &INVOKE,
        &[JValue::Object(target), JValue::Object(&JObject::null())],
    )?
    .l()?)
}
