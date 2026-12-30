use std::{
    cell::RefCell,
    collections::HashMap,
    hash::BuildHasherDefault,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use jni::{
    Env, JValue, JValueOwned, jni_sig, jni_str,
    objects::{JClass, JClassLoader, JObject, JStaticFieldID, JStaticMethodID, JString},
    refs::{Global, LoaderContext},
    signature::{JavaType, ReturnType, RuntimeFieldSignature, RuntimeMethodSignature},
    strings::JNIString,
};
use parking_lot::RwLock;

use crate::{JvmError, Member, call_object, elements, object::WordHasher, read_string};

type FastMap<K, V> = HashMap<K, V, BuildHasherDefault<WordHasher>>;
type CachedClass = Option<Arc<Global<JClass<'static>>>>;
type ClassTls = RefCell<(u64, FastMap<&'static str, CachedClass>)>;
type StaticMethodTls = RefCell<(u64, FastMap<Member, (JStaticMethodID, ReturnType)>)>;
type StaticFieldTls = RefCell<(u64, FastMap<Member, (JStaticFieldID, JavaType)>)>;

static SHARED_CLASSES: RwLock<Option<Arc<SharedClasses>>> = RwLock::new(None);
static CACHE_EPOCH: AtomicU64 = AtomicU64::new(1);

neon_tls::local! {
    static CLASS_TLS: ClassTls = RefCell::new((0, HashMap::default()));
    static STATIC_METHOD_TLS: StaticMethodTls = RefCell::new((0, HashMap::default()));
    static STATIC_FIELD_TLS: StaticFieldTls = RefCell::new((0, HashMap::default()));
}

pub(crate) fn cache_epoch() -> u64 {
    CACHE_EPOCH.load(Ordering::Relaxed)
}

pub fn release_classes() {
    CACHE_EPOCH.fetch_add(1, Ordering::SeqCst);

    let shared = SHARED_CLASSES.write().take();

    drop(shared);
    crate::object::clear_caches();
}

struct SharedClasses {
    loader: Global<JClassLoader<'static>>,
    classes: RwLock<FastMap<&'static str, Option<Arc<Global<JClass<'static>>>>>>,
}

impl SharedClasses {
    #[inline(never)]
    fn with_class<'local, R>(
        &self,
        env: &mut Env<'local>,
        name: &'static str,
        action: impl FnOnce(&mut Env<'local>, &JClass) -> Result<R, JvmError>,
    ) -> Result<R, JvmError> {
        let epoch = cache_epoch();

        let hit = CLASS_TLS.with(|tls| {
            let mut guard = tls.borrow_mut();

            if guard.0 != epoch {
                guard.1.clear();
                guard.0 = epoch;
                return None;
            }

            guard.1.get(name).map(|entry| match entry {
                Some(class) => Ok(class.clone()),
                None => Err(JvmError::ClassNotFound { name }),
            })
        });

        if let Some(result) = hit {
            let class = result?;

            return action(env, &class);
        }

        let resolved = self.class(env, name);

        match &resolved {
            Ok(class) => {
                CLASS_TLS.with(|tls| {
                    let mut guard = tls.borrow_mut();

                    if guard.0 != epoch {
                        guard.1.clear();
                        guard.0 = epoch;
                    }

                    guard.1.insert(name, Some(class.clone()));
                });
            }

            Err(JvmError::ClassNotFound { .. }) => {
                CLASS_TLS.with(|tls| {
                    let mut guard = tls.borrow_mut();

                    if guard.0 != epoch {
                        guard.1.clear();
                        guard.0 = epoch;
                    }

                    guard.1.insert(name, None);
                });
            }

            Err(_) => {}
        }

        let class = resolved?;
        action(env, &class)
    }

    fn class(
        &self,
        env: &mut Env,
        name: &'static str,
    ) -> Result<Arc<Global<JClass<'static>>>, JvmError> {
        if let Some(entry) = self.classes.read().get(name) {
            return entry.clone().ok_or(JvmError::ClassNotFound { name });
        }

        let loaded =
            LoaderContext::Loader(&self.loader).load_class(env, JNIString::new(name), false);

        let class = match loaded {
            Ok(class) => class,

            Err(error) => {
                env.exception_clear();

                return Err(match error {
                    jni::errors::Error::NoClassDefFound { .. } => {
                        self.classes.write().insert(name, None);
                        JvmError::ClassNotFound { name }
                    }

                    error => error.into(),
                });
            }
        };

        let class = Arc::new(env.new_global_ref(class)?);

        Ok(self
            .classes
            .write()
            .entry(name)
            .or_insert_with(|| Some(class))
            .clone()
            .unwrap())
    }
}

pub(crate) fn resolve_class(
    env: &mut Env,
    name: &'static str,
) -> Result<Arc<Global<JClass<'static>>>, JvmError> {
    if let Some(shared) = SHARED_CLASSES.read().clone() {
        return shared.class(env, name);
    }

    let internal = name.replace('.', "/");
    let class = env.find_class(JNIString::new(internal)).map_err(|error| {
        env.exception_clear();
        match error {
            jni::errors::Error::NoClassDefFound { .. } => JvmError::ClassNotFound { name },
            error => error.into(),
        }
    })?;

    Ok(Arc::new(env.new_global_ref(class)?))
}

pub struct GameClasses {
    shared: Arc<SharedClasses>,
    static_methods: RwLock<FastMap<Member, (JStaticMethodID, ReturnType)>>,
    static_fields: RwLock<FastMap<Member, (JStaticFieldID, JavaType)>>,
}

impl GameClasses {
    pub fn from_game_thread(
        env: &mut Env,
        names: &'static [&'static str],
    ) -> Result<Self, JvmError> {
        env.with_local_frame(16, |env| {
            let traces = env
                .call_static_method(
                    jni_str!("java/lang/Thread"),
                    jni_str!("getAllStackTraces"),
                    jni_sig!("()Ljava/util/Map;"),
                    &[],
                )?
                .l()?;
            let threads = call_object(
                env,
                &traces,
                &Member::new("java.util.Map", "keySet", "()Ljava/util/Set;"),
            )?;

            for thread in elements(env, &threads)? {
                let name = call_object(
                    env,
                    thread.as_obj(),
                    &Member::new("java.lang.Thread", "getName", "()Ljava/lang/String;"),
                )?;
                let name = read_string(env, name)?;

                if !names.contains(&name.as_str()) {
                    continue;
                }

                let loader = call_object(
                    env,
                    thread.as_obj(),
                    &Member::new(
                        "java.lang.Thread",
                        "getContextClassLoader",
                        "()Ljava/lang/ClassLoader;",
                    ),
                )?;

                if loader.is_null() {
                    return Err(JvmError::ContextLoaderMissing { name });
                }

                let loader = env.cast_local::<JClassLoader>(loader)?;
                let shared = Arc::new(SharedClasses {
                    loader: env.new_global_ref(loader)?,
                    classes: RwLock::default(),
                });

                *SHARED_CLASSES.write() = Some(shared.clone());
                CACHE_EPOCH.fetch_add(1, Ordering::SeqCst);

                return Ok(Self {
                    shared,
                    static_methods: RwLock::default(),
                    static_fields: RwLock::default(),
                });
            }

            Err(JvmError::GameThreadNotFound { names })
        })
    }

    pub fn class(
        &self,
        env: &mut Env,
        name: &'static str,
    ) -> Result<Arc<Global<JClass<'static>>>, JvmError> {
        self.shared.class(env, name)
    }

    pub fn exists(&self, env: &mut Env, name: &'static str) -> Result<bool, JvmError> {
        match self.class(env, name) {
            Ok(_) => Ok(true),
            Err(JvmError::ClassNotFound { .. }) => Ok(false),
            Err(error) => Err(error),
        }
    }

    pub fn has_static_method(&self, env: &mut Env, member: &Member) -> Result<bool, JvmError> {
        let class = match self.class(env, member.class) {
            Ok(class) => class,
            Err(JvmError::ClassNotFound { .. }) => return Ok(false),
            Err(error) => return Err(error),
        };
        let signature = RuntimeMethodSignature::from_str(member.descriptor)?;
        let class: &JClass = &class;

        let found = env.get_static_method_id(
            class,
            JNIString::new(member.name),
            signature.method_signature(),
        );

        match found {
            Ok(_) => Ok(true),

            Err(jni::errors::Error::MethodNotFound { .. }) => {
                env.exception_clear();
                Ok(false)
            }

            Err(error) => {
                env.exception_clear();
                Err(error.into())
            }
        }
    }

    pub fn has_field(&self, env: &mut Env, member: &Member) -> Result<bool, JvmError> {
        let class = match self.class(env, member.class) {
            Ok(class) => class,
            Err(JvmError::ClassNotFound { .. }) => return Ok(false),
            Err(error) => return Err(error),
        };
        let signature = RuntimeFieldSignature::from_str(member.descriptor)?;
        let class: &JClass = &class;

        let found = env.get_field_id(
            class,
            JNIString::new(member.name),
            signature.field_signature(),
        );

        match found {
            Ok(_) => Ok(true),

            Err(jni::errors::Error::FieldNotFound { .. }) => {
                env.exception_clear();
                Ok(false)
            }

            Err(error) => {
                env.exception_clear();
                Err(error.into())
            }
        }
    }

    #[inline(never)]
    pub fn call_static<'local>(
        &self,
        env: &mut Env<'local>,
        member: &Member,
        args: &[JValue],
    ) -> Result<JValueOwned<'local>, JvmError> {
        let epoch = cache_epoch();

        self.shared.with_class(env, member.class, |env, class| {
            let cached = STATIC_METHOD_TLS.with(|tls| {
                let mut guard = tls.borrow_mut();

                if guard.0 != epoch {
                    guard.1.clear();
                    guard.0 = epoch;
                    return None;
                }

                guard.1.get(member).copied()
            });

            let (method_id, ret) = if let Some(pair) = cached {
                pair
            } else {
                let pair = if let Some(&pair) = self.static_methods.read().get(member) {
                    pair
                } else {
                    let signature = RuntimeMethodSignature::from_str(member.descriptor)?;
                    let sig = signature.method_signature();
                    let ret = sig.ret();
                    let id = env
                        .get_static_method_id(class, JNIString::new(member.name), sig)
                        .map_err(|error| member.method_error(env, error))?;

                    self.static_methods.write().insert(*member, (id, ret));
                    (id, ret)
                };

                STATIC_METHOD_TLS.with(|tls| {
                    let mut guard = tls.borrow_mut();

                    if guard.0 != epoch {
                        guard.1.clear();
                        guard.0 = epoch;
                    }

                    guard.1.insert(*member, pair);
                });

                pair
            };

            let mut raw_args = [jni::sys::jvalue { j: 0 }; 8];

            let result = if args.len() <= raw_args.len() {
                for (slot, arg) in raw_args.iter_mut().zip(args.iter()) {
                    *slot = arg.as_jni();
                }
                unsafe {
                    env.call_static_method_unchecked(class, method_id, ret, &raw_args[..args.len()])
                }
            } else {
                let vec_args: Vec<jni::sys::jvalue> = args.iter().map(JValue::as_jni).collect();
                unsafe { env.call_static_method_unchecked(class, method_id, ret, &vec_args) }
            };

            result.map_err(|error| member.method_error(env, error))
        })
    }

    pub fn call_static_object<'local>(
        &self,
        env: &mut Env<'local>,
        member: &Member,
        args: &[JValue],
    ) -> Result<JObject<'local>, JvmError> {
        Ok(self.call_static(env, member, args)?.l()?)
    }

    #[inline(never)]
    pub fn static_field<'local>(
        &self,
        env: &mut Env<'local>,
        member: &Member,
    ) -> Result<JValueOwned<'local>, JvmError> {
        let epoch = cache_epoch();

        self.shared.with_class(env, member.class, |env, class| {
            let cached = STATIC_FIELD_TLS.with(|tls| {
                let mut guard = tls.borrow_mut();

                if guard.0 != epoch {
                    guard.1.clear();
                    guard.0 = epoch;
                    return None;
                }

                guard.1.get(member).copied()
            });

            let (field_id, ty) = if let Some(pair) = cached {
                pair
            } else {
                let pair = if let Some(&pair) = self.static_fields.read().get(member) {
                    pair
                } else {
                    let signature = RuntimeFieldSignature::from_str(member.descriptor)?;
                    let sig = signature.field_signature();
                    let ty = sig.ty();
                    let id = env
                        .get_static_field_id(class, JNIString::new(member.name), sig)
                        .map_err(|error| member.field_error(env, error))?;

                    self.static_fields.write().insert(*member, (id, ty));
                    (id, ty)
                };

                STATIC_FIELD_TLS.with(|tls| {
                    let mut guard = tls.borrow_mut();

                    if guard.0 != epoch {
                        guard.1.clear();
                        guard.0 = epoch;
                    }

                    guard.1.insert(*member, pair);
                });

                pair
            };

            let result = unsafe { env.get_static_field_unchecked(class, field_id, ty) };

            result.map_err(|error| member.field_error(env, error))
        })
    }

    pub fn new_object<'local>(
        &self,
        env: &mut Env<'local>,
        constructor: &Member,
        args: &[JValue],
    ) -> Result<JObject<'local>, JvmError> {
        let class = self.class(env, constructor.class)?;
        let signature = RuntimeMethodSignature::from_str(constructor.descriptor)?;
        let class: &JClass = &class;

        let result = env.new_object(class, signature.method_signature(), args);

        result.map_err(|error| constructor.method_error(env, error))
    }

    pub fn new_object_from_string<'local>(
        &self,
        env: &mut Env<'local>,
        constructor: &Member,
        argument: &JString,
    ) -> Result<JObject<'local>, JvmError> {
        let class = self.class(env, constructor.class)?;
        let signature = RuntimeMethodSignature::from_str(constructor.descriptor)?;
        let class: &JClass = &class;

        let result = env.new_object(
            class,
            signature.method_signature(),
            &[JValue::Object(argument)],
        );

        result.map_err(|error| constructor.method_error(env, error))
    }

    pub(crate) fn load_global(
        &self,
        env: &mut Env,
        name: &str,
    ) -> Result<Global<JClass<'static>>, JvmError> {
        let loaded =
            LoaderContext::Loader(&self.shared.loader).load_class(env, JNIString::new(name), false);

        match loaded {
            Ok(class) => Ok(env.new_global_ref(class)?),

            Err(error) => {
                env.exception_clear();
                Err(error.into())
            }
        }
    }

    pub fn is_instance(
        &self,
        env: &mut Env,
        object: &JObject,
        name: &'static str,
    ) -> Result<bool, JvmError> {
        self.shared.with_class(env, name, |env, class| {
            Ok(env.is_instance_of(object, class)?)
        })
    }
}
