use thiserror::Error;

#[derive(Debug, Error)]
pub enum JvmError {
    #[error("libjvm is not loaded in this process")]
    LibJvmNotLoaded(#[source] libloading::Error),

    #[error("symbol {symbol} is missing from libjvm")]
    SymbolMissing {
        symbol: &'static str,
        #[source]
        source: libloading::Error,
    },

    #[error("no Java VM has been created yet (status {status})")]
    NoVmCreated { status: i32 },

    #[error("no thread named any of {names:?}")]
    GameThreadNotFound { names: &'static [&'static str] },

    #[error("thread {name} has no context class loader")]
    ContextLoaderMissing { name: String },

    #[error("class {name} not found")]
    ClassNotFound { name: &'static str },

    #[error("method {class}.{name}{descriptor} not found")]
    MethodNotFound {
        class: &'static str,
        name: &'static str,
        descriptor: &'static str,
    },

    #[error("field {class}.{name}:{descriptor} not found")]
    FieldNotFound {
        class: &'static str,
        name: &'static str,
        descriptor: &'static str,
    },

    #[error("this JVM does not offer JVMTI (status {status})")]
    JvmtiUnavailable { status: i32 },

    #[error("hook targets remain without a JVMTI environment")]
    HookInstallerMissing,

    #[error("JVMTI {function} failed with error {code}")]
    Jvmti { function: &'static str, code: u32 },

    #[error("{class}.{name} is already hooked")]
    AlreadyHooked {
        class: &'static str,
        name: &'static str,
    },

    #[error("{name} cannot be hooked")]
    UnhookableMethod { name: &'static str },

    #[error("expected {expected} arguments, got {actual}")]
    ArgumentCount { expected: usize, actual: usize },

    #[error("argument {index} has the wrong type")]
    ArgumentType { index: usize },

    #[error("returned value does not match {descriptor}")]
    ReturnType { descriptor: &'static str },

    #[error("the JVM never offered {class} for patching")]
    HookNotApplied { class: &'static str },

    #[error(transparent)]
    ClassFile(#[from] crate::ClassFileError),

    #[error(transparent)]
    Jni(#[from] jni::errors::Error),
}
