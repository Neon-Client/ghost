use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{BuildHasherDefault, Hasher},
    sync::OnceLock,
};

use jni::{
    Env, JValue, JValueOwned,
    objects::{JClass, JFieldID, JIntArray, JMethodID, JObject, JObjectArray, JString},
    refs::Global,
    signature::{JavaType, ReturnType, RuntimeFieldSignature, RuntimeMethodSignature},
    strings::JNIString,
};
use parking_lot::RwLock;

use crate::{JvmError, Member, classes};

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<WordHasher>>;
type MemberCache<T> = RwLock<FastMap<Member, T>>;
type MethodTls = RefCell<(u64, FastMap<Member, (JMethodID, ReturnType)>)>;
type FieldTls = RefCell<(u64, FastMap<Member, (JFieldID, JavaType)>)>;

static METHOD_CACHE: OnceLock<MemberCache<(JMethodID, ReturnType)>> = OnceLock::new();
static FIELD_CACHE: OnceLock<MemberCache<(JFieldID, JavaType)>> = OnceLock::new();

neon_tls::local! {
    static METHOD_TLS: MethodTls = RefCell::new((0, HashMap::default()));
    static FIELD_TLS: FieldTls = RefCell::new((0, HashMap::default()));
}

pub(crate) fn clear_caches() {
    if let Some(cache) = METHOD_CACHE.get() {
        cache.write().clear();
    }

    if let Some(cache) = FIELD_CACHE.get() {
        cache.write().clear();
    }
}

#[derive(Default)]
pub(crate) struct WordHasher(u64);

impl Hasher for WordHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        const MULTIPLIER: u64 = 0x517c_c1b7_2722_0a95;

        for chunk in bytes.chunks(size_of::<u64>()) {
            let mut word = [0; size_of::<u64>()];

            word[..chunk.len()].copy_from_slice(chunk);

            self.0 = (self.0.rotate_left(5) ^ u64::from_le_bytes(word)).wrapping_mul(MULTIPLIER);
        }
    }
}

fn method_cache() -> &'static MemberCache<(JMethodID, ReturnType)> {
    METHOD_CACHE.get_or_init(RwLock::default)
}

fn field_cache() -> &'static MemberCache<(JFieldID, JavaType)> {
    FIELD_CACHE.get_or_init(RwLock::default)
}

#[inline(never)]
fn resolve_method(env: &mut Env, member: &Member) -> Option<(JMethodID, ReturnType)> {
    let epoch = classes::cache_epoch();

    if let Some(cached) = METHOD_TLS.with(|tls| {
        let mut guard = tls.borrow_mut();

        if guard.0 != epoch {
            guard.1.clear();
            guard.0 = epoch;
            return None;
        }

        guard.1.get(member).copied()
    }) {
        return Some(cached);
    }

    let resolved = if let Some(&cached) = method_cache().read().get(member) {
        cached
    } else {
        let class = classes::resolve_class(env, member.class).ok()?;
        let class: &JClass = &class;
        let signature = RuntimeMethodSignature::from_str(member.descriptor).ok()?;
        let sig = signature.method_signature();
        let ret = sig.ret();

        let id = match env.get_method_id(class, JNIString::new(member.name), sig) {
            Ok(id) => id,

            Err(_) => {
                env.exception_clear();
                return None;
            }
        };

        method_cache().write().insert(*member, (id, ret));
        (id, ret)
    };

    METHOD_TLS.with(|tls| {
        let mut guard = tls.borrow_mut();

        if guard.0 != epoch {
            guard.1.clear();
            guard.0 = epoch;
        }

        guard.1.insert(*member, resolved);
    });

    Some(resolved)
}

#[inline(never)]
fn resolve_field(env: &mut Env, member: &Member) -> Option<(JFieldID, JavaType)> {
    let epoch = classes::cache_epoch();

    if let Some(cached) = FIELD_TLS.with(|tls| {
        let mut guard = tls.borrow_mut();

        if guard.0 != epoch {
            guard.1.clear();
            guard.0 = epoch;
            return None;
        }

        guard.1.get(member).copied()
    }) {
        return Some(cached);
    }

    let resolved = if let Some(&cached) = field_cache().read().get(member) {
        cached
    } else {
        let class = classes::resolve_class(env, member.class).ok()?;
        let class: &JClass = &class;
        let signature = RuntimeFieldSignature::from_str(member.descriptor).ok()?;
        let sig = signature.field_signature();
        let ty = sig.ty();

        let id = match env.get_field_id(class, JNIString::new(member.name), sig) {
            Ok(id) => id,

            Err(_) => {
                env.exception_clear();
                return None;
            }
        };

        field_cache().write().insert(*member, (id, ty));
        (id, ty)
    };

    FIELD_TLS.with(|tls| {
        let mut guard = tls.borrow_mut();

        if guard.0 != epoch {
            guard.1.clear();
            guard.0 = epoch;
        }

        guard.1.insert(*member, resolved);
    });

    Some(resolved)
}

pub fn call_object<'local>(
    env: &mut Env<'local>,
    object: &JObject,
    member: &Member,
) -> Result<JObject<'local>, JvmError> {
    invoke(env, object, member, &[], |value| value.l())
}

pub fn call_double(env: &mut Env, object: &JObject, member: &Member) -> Result<f64, JvmError> {
    invoke(env, object, member, &[], |value| value.d())
}

pub fn call_float(env: &mut Env, object: &JObject, member: &Member) -> Result<f32, JvmError> {
    invoke(env, object, member, &[], |value| value.f())
}

pub fn call_bool(env: &mut Env, object: &JObject, member: &Member) -> Result<bool, JvmError> {
    invoke(env, object, member, &[], |value| value.z())
}

pub fn call_void(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    argument: &JObject,
) -> Result<(), JvmError> {
    invoke(env, object, member, &[JValue::Object(argument)], |value| {
        value.v()
    })
}

pub fn call_method<'local>(
    env: &mut Env<'local>,
    object: &JObject,
    member: &Member,
    args: &[JValue],
) -> Result<JValueOwned<'local>, JvmError> {
    invoke(env, object, member, args, Ok)
}

pub fn call_string(
    env: &mut Env,
    object: &JObject,
    member: &Member,
) -> Result<Option<String>, JvmError> {
    let value = call_object(env, object, member)?;

    if value.is_null() {
        return Ok(None);
    }

    read_string(env, value).map(Some)
}

pub fn field_object<'local>(
    env: &mut Env<'local>,
    object: &JObject,
    member: &Member,
) -> Result<JObject<'local>, JvmError> {
    read_field(env, object, member, |value| value.l())
}

pub fn field_double(env: &mut Env, object: &JObject, member: &Member) -> Result<f64, JvmError> {
    read_field(env, object, member, |value| value.d())
}

pub fn field_byte(env: &mut Env, object: &JObject, member: &Member) -> Result<i8, JvmError> {
    read_field(env, object, member, |value| value.b())
}

pub fn field_int(env: &mut Env, object: &JObject, member: &Member) -> Result<i32, JvmError> {
    read_field(env, object, member, |value| value.i())
}

pub fn field_long(env: &mut Env, object: &JObject, member: &Member) -> Result<i64, JvmError> {
    read_field(env, object, member, |value| value.j())
}

pub fn field_float(env: &mut Env, object: &JObject, member: &Member) -> Result<f32, JvmError> {
    read_field(env, object, member, |value| value.f())
}

pub fn field_bool(env: &mut Env, object: &JObject, member: &Member) -> Result<bool, JvmError> {
    read_field(env, object, member, |value| value.z())
}

pub fn set_field_object(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    value: &JObject,
) -> Result<(), JvmError> {
    write_field(env, object, member, JValue::Object(value))
}

pub fn set_field_bool(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    value: bool,
) -> Result<(), JvmError> {
    write_field(env, object, member, JValue::Bool(value))
}

pub fn set_field_int(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    value: i32,
) -> Result<(), JvmError> {
    write_field(env, object, member, JValue::Int(value))
}

pub fn set_field_float(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    value: f32,
) -> Result<(), JvmError> {
    write_field(env, object, member, JValue::Float(value))
}

pub fn set_field_double(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    value: f64,
) -> Result<(), JvmError> {
    write_field(env, object, member, JValue::Double(value))
}

pub fn java_string<'local>(
    env: &mut Env<'local>,
    value: &str,
) -> Result<JString<'local>, JvmError> {
    Ok(env.new_string(value)?)
}

pub fn read_string(env: &mut Env, value: JObject) -> Result<String, JvmError> {
    let value = env.cast_local::<JString>(value)?;

    Ok(value.try_to_string(env)?)
}

pub fn ints(env: &mut Env, array: JObject) -> Result<Vec<i32>, JvmError> {
    let array = env.cast_local::<JIntArray>(array)?;
    let mut ints = vec![0; array.len(env)?];

    array.get_region(env, 0, &mut ints)?;

    Ok(ints)
}

pub fn elements(
    env: &mut Env,
    iterable: &JObject,
) -> Result<Vec<Global<JObject<'static>>>, JvmError> {
    const COLLECTION_TO_ARRAY: Member =
        Member::new("java.util.Collection", "toArray", "()[Ljava/lang/Object;");
    const ITERABLE_ITERATOR: Member =
        Member::new("java.lang.Iterable", "iterator", "()Ljava/util/Iterator;");
    const ITERATOR_HAS_NEXT: Member = Member::new("java.util.Iterator", "hasNext", "()Z");
    const ITERATOR_NEXT: Member = Member::new("java.util.Iterator", "next", "()Ljava/lang/Object;");

    if let Ok(collection_class) = classes::resolve_class(env, "java.util.Collection") {
        let collection_class: &JClass = &collection_class;

        if env.is_instance_of(iterable, collection_class)? {
            return env.with_local_frame(8, |env| {
                let array = call_object(env, iterable, &COLLECTION_TO_ARRAY)?;
                let array = env.cast_local::<JObjectArray>(array)?;
                let len = array.len(env)?;
                let mut result = Vec::with_capacity(len);

                for index in 0..len {
                    let element = array.get_element(env, index)?;

                    result.push(env.new_global_ref(&element)?);
                    env.delete_local_ref(element);
                }

                Ok(result)
            });
        }
    }

    env.with_local_frame(8, |env| {
        let iterator = call_object(env, iterable, &ITERABLE_ITERATOR)?;
        let mut elements = Vec::new();

        while call_bool(env, &iterator, &ITERATOR_HAS_NEXT)? {
            let element = call_object(env, &iterator, &ITERATOR_NEXT)?;

            elements.push(env.new_global_ref(&element)?);
            env.delete_local_ref(element);
        }

        Ok(elements)
    })
}

pub(crate) fn invoke<'local, T>(
    env: &mut Env<'local>,
    object: &JObject,
    member: &Member,
    args: &[JValue],
    convert: impl FnOnce(JValueOwned<'local>) -> jni::errors::Result<T>,
) -> Result<T, JvmError> {
    let result = if let Some((method_id, ret)) = resolve_method(env, member) {
        let mut raw_args = [jni::sys::jvalue { j: 0 }; 8];
        if args.len() <= raw_args.len() {
            for (slot, arg) in raw_args.iter_mut().zip(args.iter()) {
                *slot = arg.as_jni();
            }
            unsafe { env.call_method_unchecked(object, method_id, ret, &raw_args[..args.len()]) }
        } else {
            let vec_args: Vec<jni::sys::jvalue> = args.iter().map(JValue::as_jni).collect();
            unsafe { env.call_method_unchecked(object, method_id, ret, &vec_args) }
        }
    } else {
        let signature = RuntimeMethodSignature::from_str(member.descriptor)?;
        env.call_method(
            object,
            JNIString::new(member.name),
            signature.method_signature(),
            args,
        )
    }
    .and_then(convert);

    result.map_err(|error| member.method_error(env, error))
}

fn write_field(
    env: &mut Env,
    object: &JObject,
    member: &Member,
    value: JValue,
) -> Result<(), JvmError> {
    let result = if let Some((field_id, _ty)) = resolve_field(env, member) {
        unsafe { env.set_field_unchecked(object, field_id, value) }
    } else {
        let signature = RuntimeFieldSignature::from_str(member.descriptor)?;
        env.set_field(
            object,
            JNIString::new(member.name),
            signature.field_signature(),
            value,
        )
    };

    result.map_err(|error| member.field_error(env, error))
}

fn read_field<'local, T>(
    env: &mut Env<'local>,
    object: &JObject,
    member: &Member,
    convert: impl FnOnce(JValueOwned<'local>) -> jni::errors::Result<T>,
) -> Result<T, JvmError> {
    let result = if let Some((field_id, ty)) = resolve_field(env, member) {
        unsafe { env.get_field_unchecked(object, field_id, ty) }
    } else {
        let signature = RuntimeFieldSignature::from_str(member.descriptor)?;
        env.get_field(
            object,
            JNIString::new(member.name),
            signature.field_signature(),
        )
    }
    .and_then(convert);

    result.map_err(|error| member.field_error(env, error))
}
