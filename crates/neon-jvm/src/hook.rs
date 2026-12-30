use std::{
    cell::Cell,
    error::Error,
    ffi::c_void,
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
    time::Duration,
};

use jni::{
    Env, EnvUnowned, NativeMethod,
    errors::LogErrorAndDefault,
    jni_str,
    objects::{
        JClass, JClassLoader, JLongArray, JMethodID, JObject, JObjectArray, JStaticMethodID,
        JThrowable,
    },
    refs::{Global, LoaderContext},
    signature::{ReturnType, RuntimeMethodSignature},
    strings::JNIString,
    sys,
};
use parking_lot::{Mutex, RwLock};

use crate::{
    GameClasses, JvmError, Member, Value,
    classfile::{Target, detour, native_holder},
    descriptor::{Kind, parse_method},
    jvmti::{Jvmti, RawEnv},
    value::Slot,
};

struct DispatcherNames {
    class: String,
    method: String,
}

static DISPATCH_NAMES: LazyLock<DispatcherNames> = LazyLock::new(|| DispatcherNames {
    class: format!(
        "{}/{}/{}",
        random_identifier(),
        random_identifier(),
        random_identifier()
    ),
    method: random_identifier(),
});

const MAX_FAST_GUARDS: usize = 128;

static HOOKS: RwLock<Vec<Option<Arc<Hook>>>> = RwLock::new(Vec::new());
static FAST_GUARDS: [AtomicUsize; MAX_FAST_GUARDS] =
    [const { AtomicUsize::new(0) }; MAX_FAST_GUARDS];
static INSTALLER: Mutex<Option<Jvmti>> = Mutex::new(None);
static DISPATCHERS: Mutex<Vec<Global<JClass<'static>>>> = Mutex::new(Vec::new());
static ACTIVE: AtomicUsize = AtomicUsize::new(0);
static DISABLED: AtomicBool = AtomicBool::new(false);
static RESTORING: AtomicBool = AtomicBool::new(false);
static PATCH_OUTCOMES: Mutex<Vec<(String, Result<(), JvmError>)>> = Mutex::new(Vec::new());
static BATCH: Mutex<Option<Vec<usize>>> = Mutex::new(None);

neon_tls::local! {
    static BYPASS: Cell<Option<usize>> = const { Cell::new(None) };
}

pub type DetourError = Box<dyn Error + Send + Sync>;
pub type DetourResult<'local> = Result<Outcome<'local>, DetourError>;

type Detour = dyn for<'local> Fn(&mut Env<'local>, &mut Invocation<'local>) -> DetourResult<'local>
    + Send
    + Sync;

#[derive(Debug)]
pub enum Outcome<'local> {
    Proceed,
    Cancel,
    Return(Value<'local>),
}

struct ActiveCall;

struct Hook {
    member: Member,
    class: Global<JClass<'static>>,
    method: HookedMethod,
    return_type: ReturnType,
    parameters: Vec<Slot>,
    primitives: usize,
    returns: Slot,
    detour: Box<Detour>,
}

#[derive(Clone, Copy)]
enum HookedMethod {
    Static(JStaticMethodID),
    Instance(JMethodID),
}

pub struct Invocation<'local> {
    id: usize,
    hook: Arc<Hook>,
    receiver: Option<JObject<'local>>,
    arguments: Vec<Value<'local>>,
    result: Option<Value<'local>>,
    thrown: Option<JThrowable<'local>>,
}

impl ActiveCall {
    fn enter() -> Self {
        ACTIVE.fetch_add(1, Ordering::SeqCst);

        Self
    }
}

impl Drop for ActiveCall {
    fn drop(&mut self) {
        ACTIVE.fetch_sub(1, Ordering::SeqCst);
    }
}

impl<'local> Invocation<'local> {
    pub fn receiver(&self) -> Option<&JObject<'local>> {
        self.receiver.as_ref()
    }

    pub fn arguments(&self) -> &[Value<'local>] {
        &self.arguments
    }

    pub fn call_original(&mut self, env: &mut Env<'local>) -> Result<Value<'local>, JvmError> {
        let arguments = std::mem::take(&mut self.arguments);

        let result = self.call_original_with(env, &arguments);

        self.arguments = arguments;

        result
    }

    pub fn call_original_with(
        &mut self,
        env: &mut Env<'local>,
        arguments: &[Value],
    ) -> Result<Value<'local>, JvmError> {
        let hook = self.hook.clone();
        let member = &hook.member;

        if arguments.len() != hook.parameters.len() {
            return Err(JvmError::ArgumentCount {
                expected: hook.parameters.len(),
                actual: arguments.len(),
            });
        }

        let mut stack_converted = [sys::jvalue { j: 0 }; 8];
        let mut heap_converted = Vec::new();

        let converted: &[sys::jvalue] = if arguments.len() <= stack_converted.len() {
            for (index, (slot, argument)) in hook.parameters.iter().zip(arguments).enumerate() {
                match argument.as_jni() {
                    Some(value) if slot.accepts(env, argument)? => {
                        stack_converted[index] = value.as_jni();
                    }

                    _ => return Err(JvmError::ArgumentType { index }),
                }
            }

            &stack_converted[..arguments.len()]
        } else {
            heap_converted.reserve(arguments.len());

            for (index, (slot, argument)) in hook.parameters.iter().zip(arguments).enumerate() {
                match argument.as_jni() {
                    Some(value) if slot.accepts(env, argument)? => {
                        heap_converted.push(value.as_jni());
                    }

                    _ => return Err(JvmError::ArgumentType { index }),
                }
            }

            &heap_converted
        };

        let class: &JClass = &hook.class;

        BYPASS.set(Some(self.id));

        let called = unsafe {
            match (hook.method, &self.receiver) {
                (HookedMethod::Instance(method), Some(receiver)) => env
                    .call_nonvirtual_method_unchecked(
                        receiver,
                        class,
                        method,
                        hook.return_type,
                        converted,
                    ),

                (HookedMethod::Static(method), _) => {
                    env.call_static_method_unchecked(class, method, hook.return_type, converted)
                }

                (HookedMethod::Instance(_), None) => {
                    BYPASS.set(None);

                    return Err(JvmError::MethodNotFound {
                        class: member.class,
                        name: member.name,
                        descriptor: member.descriptor,
                    });
                }
            }
        };

        BYPASS.set(None);

        let value = match called {
            Ok(value) => value,

            Err(error) => {
                self.thrown = env.exception_occurred();
                env.exception_clear();

                return Err(error.into());
            }
        };

        let value = match hook.returns.kind {
            Kind::Void => Value::Void,
            Kind::Boolean => Value::Boolean(value.z()?),
            Kind::Byte => Value::Byte(value.b()?),
            Kind::Char => Value::Char(value.c()?),
            Kind::Short => Value::Short(value.s()?),
            Kind::Int => Value::Int(value.i()?),
            Kind::Long => Value::Long(value.j()?),
            Kind::Float => Value::Float(value.f()?),
            Kind::Double => Value::Double(value.d()?),
            Kind::Reference(_) => Value::Object(value.l()?),
        };

        self.thrown = None;
        self.result = Some(value.duplicate(env)?);

        Ok(value)
    }

    fn finish(
        &mut self,
        env: &mut Env<'local>,
        outcome: DetourResult<'local>,
    ) -> Result<Option<Value<'local>>, DetourError> {
        match outcome? {
            Outcome::Proceed => Ok(None),
            Outcome::Cancel => Ok(Some(self.hook.returns.default_value())),

            Outcome::Return(value) => {
                if !self.hook.returns.accepts(env, &value)? {
                    return Err(JvmError::ReturnType {
                        descriptor: self.hook.member.descriptor,
                    }
                    .into());
                }

                Ok(Some(value))
            }
        }
    }
}

pub fn hook<F>(
    env: &mut Env,
    classes: &GameClasses,
    member: &Member,
    detour: F,
) -> Result<(), JvmError>
where
    F: for<'local> Fn(&mut Env<'local>, &mut Invocation<'local>) -> DetourResult<'local>
        + Send
        + Sync
        + 'static,
{
    install_hook(env, classes, member, None, Box::new(detour))
}

pub fn hook_guarded<F>(
    env: &mut Env,
    classes: &GameClasses,
    member: &Member,
    guard: fn() -> bool,
    detour: F,
) -> Result<(), JvmError>
where
    F: for<'local> Fn(&mut Env<'local>, &mut Invocation<'local>) -> DetourResult<'local>
        + Send
        + Sync
        + 'static,
{
    install_hook(env, classes, member, Some(guard), Box::new(detour))
}

fn install_hook(
    env: &mut Env,
    classes: &GameClasses,
    member: &Member,
    guard: Option<fn() -> bool>,
    detour: Box<Detour>,
) -> Result<(), JvmError> {
    let mut installer = INSTALLER.lock();

    if HOOKS
        .read()
        .iter()
        .flatten()
        .any(|hook| hook.member == *member)
    {
        return Err(JvmError::AlreadyHooked {
            class: member.class,
            name: member.name,
        });
    }

    let hook = prepare(env, classes, member, detour)?;
    let jvmti = Jvmti::initialize(
        &mut installer,
        || Jvmti::new(&env.get_java_vm()?),
        file_load_hook,
    )?;

    ensure_dispatcher(env, &hook.class)?;

    RESTORING.store(false, Ordering::SeqCst);

    let class = hook.class.as_raw();

    let hook = Arc::new(hook);
    let id = {
        let mut hooks = HOOKS.write();

        hooks.push(Some(hook.clone()));
        hooks.len() - 1
    };

    if id < MAX_FAST_GUARDS {
        FAST_GUARDS[id].store(guard.map_or(0, |f| f as usize), Ordering::Release);
    }

    if let Some(pending) = BATCH.lock().as_mut() {
        pending.push(id);
        log::debug!(
            "Queued hook #{id} on {}.{}{}",
            member.class,
            member.name,
            member.descriptor
        );

        return Ok(());
    }

    PATCH_OUTCOMES.lock().clear();

    let retransformed = jvmti.retransform(class);
    let outcome = take_outcome(member.class).unwrap_or(Err(JvmError::HookNotApplied {
        class: member.class,
    }));

    let installed = outcome.and(retransformed);

    if installed.is_err() {
        if let Err(ref error) = installed {
            log::debug!(
                "Failed to install hook #{id} on {}.{}{} ({error})",
                member.class,
                member.name,
                member.descriptor
            );
        }

        if id < MAX_FAST_GUARDS {
            FAST_GUARDS[id].store(0, Ordering::Release);
        }

        HOOKS.write()[id] = None;

        if let Err(error) = jvmti.retransform(class) {
            HOOKS.write()[id] = Some(hook);

            if id < MAX_FAST_GUARDS {
                FAST_GUARDS[id].store(guard.map_or(0, |f| f as usize), Ordering::Release);
            }

            return Err(error);
        }
    } else {
        log::debug!(
            "Installed hook #{id} on {}.{}{}",
            member.class,
            member.name,
            member.descriptor
        );
    }

    installed
}

pub fn begin_batch() {
    *BATCH.lock() = Some(Vec::new());
}

pub fn abort_batch() {
    let Some(ids) = BATCH.lock().take() else {
        return;
    };

    let mut hooks = HOOKS.write();

    for id in ids {
        if id < MAX_FAST_GUARDS {
            FAST_GUARDS[id].store(0, Ordering::Release);
        }

        if let Some(slot) = hooks.get_mut(id) {
            *slot = None;
        }
    }
}

pub fn commit_batch() -> Result<(), JvmError> {
    let Some(ids) = BATCH.lock().take() else {
        return Ok(());
    };

    if ids.is_empty() {
        return Ok(());
    }

    let installer = INSTALLER.lock();
    let jvmti = installer.as_ref().ok_or(JvmError::HookInstallerMissing)?;

    let mut classes: Vec<(sys::jclass, &'static str)> = Vec::new();

    {
        let hooks = HOOKS.read();

        for &id in &ids {
            if let Some(hook) = hooks.get(id).and_then(Option::as_ref) {
                let class = hook.class.as_raw();

                if classes.iter().all(|(existing, _)| *existing != class) {
                    classes.push((class, hook.member.class));
                }
            }
        }
    }

    RESTORING.store(false, Ordering::SeqCst);
    PATCH_OUTCOMES.lock().clear();

    let raw: Vec<sys::jclass> = classes.iter().map(|(class, _)| *class).collect();
    let retransformed = jvmti.retransform_many(&raw);

    log::debug!(
        "Retransformed {} class(es) for {} batched hook(s)",
        classes.len(),
        ids.len()
    );

    let mut failures: Vec<sys::jclass> = Vec::new();
    let mut first_error = retransformed.err();

    for (class, member_class) in &classes {
        let outcome = take_outcome(member_class).unwrap_or(Err(JvmError::HookNotApplied {
            class: member_class,
        }));

        if let Err(error) = outcome {
            failures.push(*class);

            if first_error.is_none() {
                first_error = Some(error);
            }
        }
    }

    let Some(error) = first_error else {
        return Ok(());
    };

    {
        let mut hooks = HOOKS.write();

        for &id in &ids {
            let failed = hooks
                .get(id)
                .and_then(Option::as_ref)
                .is_some_and(|hook| failures.contains(&hook.class.as_raw()));

            if failed {
                if id < MAX_FAST_GUARDS {
                    FAST_GUARDS[id].store(0, Ordering::Release);
                }

                hooks[id] = None;
            }
        }
    }

    if !failures.is_empty()
        && let Err(restore) = jvmti.retransform_many(&failures)
    {
        log::error!("Failed to restore classes after batch hook failure: {restore}");
    }

    Err(error)
}

fn take_outcome(class: &str) -> Option<Result<(), JvmError>> {
    let slashed = class.replace('.', "/");
    let mut outcomes = PATCH_OUTCOMES.lock();

    let index = outcomes.iter().position(|(name, _)| *name == slashed)?;

    Some(outcomes.swap_remove(index).1)
}

pub fn disable_all() {
    DISABLED.store(true, Ordering::SeqCst);
}

pub fn enable_all() {
    DISABLED.store(false, Ordering::SeqCst);
}

pub fn unhook_all(env: &mut Env) -> Result<(), JvmError> {
    disable_all();
    RESTORING.store(true, Ordering::SeqCst);

    let mut installer = INSTALLER.lock();
    let hooks: Vec<_> = HOOKS
        .read()
        .iter()
        .enumerate()
        .filter_map(|(id, hook)| Some((id, hook.clone()?)))
        .collect();

    log::debug!("Unhooking {} installed hook(s)", hooks.len());

    let jvmti = installer.as_ref().ok_or(JvmError::HookInstallerMissing)?;
    let mut classes: Vec<sys::jclass> = Vec::new();

    for (_, hook) in &hooks {
        let class = hook.class.as_raw();

        if !classes.contains(&class) {
            classes.push(class);
        }
    }

    jvmti.retransform_many(&classes)?;

    {
        let mut live = HOOKS.write();

        for (id, _) in &hooks {
            live[*id] = None;
        }
    }

    while ACTIVE.load(Ordering::SeqCst) > 0 {
        std::thread::sleep(Duration::from_millis(1));
    }

    let mut dispatchers = DISPATCHERS.lock();

    for holder in dispatchers.drain(..) {
        let class: &JClass = &holder;

        env.unregister_native_methods(class)?;
    }

    if let Some(jvmti) = installer.as_ref() {
        jvmti.dispose()?;
        *installer = None;
    }

    for guard in &FAST_GUARDS {
        guard.store(0, Ordering::Release);
    }

    HOOKS.write().clear();
    PATCH_OUTCOMES.lock().clear();

    std::thread::sleep(Duration::from_millis(100));

    Ok(())
}

fn prepare(
    env: &mut Env,
    classes: &GameClasses,
    member: &Member,
    detour: Box<Detour>,
) -> Result<Hook, JvmError> {
    let not_found = JvmError::MethodNotFound {
        class: member.class,
        name: member.name,
        descriptor: member.descriptor,
    };

    if member.name.starts_with('<') {
        return Err(JvmError::UnhookableMethod { name: member.name });
    }

    let Some((parameters, returns)) = parse_method(member.descriptor) else {
        return Err(not_found);
    };
    let class = classes.class(env, member.class)?;
    let class: &JClass = &class;
    let signature = RuntimeMethodSignature::from_str(member.descriptor)?;

    let static_method = env.get_static_method_id(
        class,
        JNIString::new(member.name),
        signature.method_signature(),
    );

    env.exception_clear();

    let method = match static_method {
        Ok(id) => HookedMethod::Static(id),

        Err(_) => {
            let found = env.get_method_id(
                class,
                JNIString::new(member.name),
                signature.method_signature(),
            );

            match found {
                Ok(id) => HookedMethod::Instance(id),

                Err(_) => {
                    env.exception_clear();
                    return Err(not_found);
                }
            }
        }
    };
    let return_type = signature.method_signature().ret();

    let parameters = parameters
        .into_iter()
        .map(|kind| slot(env, classes, kind))
        .collect::<Result<Vec<_>, _>>()?;
    let primitives = parameters
        .iter()
        .filter(|slot| slot.kind.is_primitive())
        .count();
    let returns = slot(env, classes, returns)?;

    Ok(Hook {
        member: *member,
        class: env.new_global_ref(class)?,
        method,
        return_type,
        parameters,
        primitives,
        returns,
        detour,
    })
}

fn slot(env: &mut Env, classes: &GameClasses, kind: Kind) -> Result<Slot, JvmError> {
    let class = match &kind {
        Kind::Reference(name) => Some(classes.load_global(env, &name.replace('/', "."))?),
        _ => None,
    };

    Ok(Slot { kind, class })
}

fn ensure_dispatcher(env: &mut Env, target_class: &JClass) -> Result<(), JvmError> {
    const GET_CLASS_LOADER: Member = Member::new(
        "java.lang.Class",
        "getClassLoader",
        "()Ljava/lang/ClassLoader;",
    );

    env.with_local_frame(8, |env| {
        let loader_obj = crate::call_object(env, target_class, &GET_CLASS_LOADER)?;
        let loader = unsafe { JClassLoader::from_raw(env, loader_obj.into_raw()) };
        let names = &*DISPATCH_NAMES;
        let dot_name = names.class.replace('/', ".");

        {
            let dispatchers = DISPATCHERS.lock();

            for existing in dispatchers.iter() {
                let existing_loader =
                    crate::call_object(env, existing.as_ref(), &GET_CLASS_LOADER)?;

                if env.is_same_object(&existing_loader, &loader)? {
                    return Ok(());
                }
            }

            if !loader.is_null() {
                match LoaderContext::Loader(&loader).load_class(
                    env,
                    JNIString::new(&dot_name),
                    false,
                ) {
                    Ok(found) => {
                        for existing in dispatchers.iter() {
                            if env.is_same_object(&found, existing.as_obj())? {
                                return Ok(());
                            }
                        }
                    }

                    Err(_) => env.exception_clear(),
                }
            }
        }

        let bytes = native_holder(&names.class, &names.method)?;

        let class_name = JNIString::new(&names.class);
        let method_name = JNIString::new(&names.method);
        let defined = env
            .define_class(Some(&class_name), &loader, &bytes)
            .map_err(|error| {
                env.exception_clear();
                JvmError::from(error)
            })?;
        let holder = env.new_global_ref(defined)?;
        let class: &JClass = &holder;

        unsafe {
            env.register_native_methods(
                class,
                &[NativeMethod::from_raw_parts(
                    &method_name,
                    jni_str!("(ILjava/lang/Object;[Ljava/lang/Object;[J)Z"),
                    dispatch as *mut c_void,
                )],
            )?;
        }

        DISPATCHERS.lock().push(holder);
        log::debug!("Defined native hook dispatcher {}", names.class);

        Ok(())
    })
}

fn random_identifier() -> String {
    std::iter::repeat_with(fastrand::alphabetic)
        .take(24)
        .collect()
}

extern "system" fn dispatch<'local>(
    mut env: EnvUnowned<'local>,
    _class: JClass<'local>,
    id: sys::jint,
    receiver: JObject<'local>,
    references: JObjectArray<'local>,
    primitives: JLongArray<'local>,
) -> sys::jboolean {
    let _active = ActiveCall::enter();
    let id = id as usize;

    if BYPASS.get() == Some(id) {
        BYPASS.set(None);
        return false;
    }

    if DISABLED.load(Ordering::Relaxed) {
        return false;
    }

    if id < MAX_FAST_GUARDS {
        let raw = FAST_GUARDS[id].load(Ordering::Acquire);

        if raw != 0 {
            let guard: fn() -> bool = unsafe { std::mem::transmute(raw) };

            if !guard() {
                return false;
            }
        }
    }

    env.with_env(|env| -> Result<sys::jboolean, JvmError> {
        let Some(hook) = HOOKS.read().get(id).cloned().flatten() else {
            return Ok(false);
        };
        let mut stack_bits = [0i64; 8];
        let mut heap_bits = Vec::new();

        let bits: &[i64] = if hook.primitives == 0 {
            &[]
        } else if hook.primitives <= stack_bits.len() {
            primitives.get_region(env, 0, &mut stack_bits[..hook.primitives])?;
            &stack_bits[..hook.primitives]
        } else {
            heap_bits.resize(hook.primitives, 0);
            primitives.get_region(env, 0, &mut heap_bits)?;
            &heap_bits
        };

        let mut bit_index = 0;
        let mut reference = 0;
        let mut arguments = Vec::with_capacity(hook.parameters.len());

        for slot in &hook.parameters {
            arguments.push(if slot.kind.is_primitive() {
                let value = bits.get(bit_index).copied().unwrap_or_default();

                bit_index += 1;
                slot.decode(value)
            } else {
                let argument = references.get_element(env, reference)?;

                reference += 1;

                Value::Object(argument)
            });
        }

        let mut invocation = Invocation {
            id,
            receiver: matches!(hook.method, HookedMethod::Instance(_)).then_some(receiver),
            hook: hook.clone(),
            arguments,
            result: None,
            thrown: None,
        };

        let outcome = (hook.detour)(env, &mut invocation);

        env.exception_clear();

        let value = match invocation.finish(env, outcome) {
            Ok(value) => value,

            Err(error) => {
                if let Some(thrown) = invocation.thrown.take() {
                    let _ = env.throw(thrown);

                    return Ok(false);
                }

                log::error!(
                    "Detour for {}.{} failed: {error}",
                    hook.member.class,
                    hook.member.name
                );
                invocation.result.take()
            }
        };

        match value {
            None => return Ok(false),
            Some(Value::Object(object)) => references.set_element(env, 0, &object)?,

            Some(value) => {
                if let Some(bits) = value.bits() {
                    primitives.set_region(env, 0, &[bits])?;
                }
            }
        }

        Ok(true)
    })
    .resolve::<LogErrorAndDefault>()
}

unsafe extern "system" fn file_load_hook(
    jvmti: RawEnv,
    _jni: *mut c_void,
    class_being_redefined: sys::jclass,
    _loader: sys::jobject,
    name: *const std::ffi::c_char,
    _protection_domain: sys::jobject,
    length: sys::jint,
    data: *const u8,
    new_length: *mut sys::jint,
    new_data: *mut *mut u8,
) {
    if RESTORING.load(Ordering::SeqCst) || class_being_redefined.is_null() || name.is_null() {
        return;
    }

    let name = unsafe { std::ffi::CStr::from_ptr(name) };
    let targets: Vec<Target> = HOOKS
        .read()
        .iter()
        .enumerate()
        .filter_map(|(id, hook)| Some((id, hook.as_ref()?)))
        .filter(|(_, hook)| hook.member.class.replace('.', "/").as_bytes() == name.to_bytes())
        .map(|(id, hook)| Target {
            name: hook.member.name,
            descriptor: hook.member.descriptor,
            id: id as u16,
        })
        .collect();

    if targets.is_empty() {
        return;
    }

    let class_name = name.to_string_lossy();
    let class = unsafe { std::slice::from_raw_parts(data, length as usize) };

    let names = &*DISPATCH_NAMES;

    let outcome = detour(class, &targets, &names.class, &names.method)
        .map_err(JvmError::from)
        .and_then(|bytes| {
            log::debug!(
                "Retransformed {class_name} with {} target(s) ({} -> {} bytes)",
                targets.len(),
                class.len(),
                bytes.len()
            );

            unsafe { Jvmti::hand_over(jvmti, &bytes, new_length, new_data) }
        });

    PATCH_OUTCOMES
        .lock()
        .push((name.to_string_lossy().into_owned(), outcome));
}
