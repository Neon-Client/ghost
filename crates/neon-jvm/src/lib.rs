mod classes;
mod classfile;
mod descriptor;
mod error;
mod hook;
mod jvmti;
mod member;
mod object;
mod value;
mod vm;

pub use classes::{GameClasses, release_classes};
pub use classfile::ClassFileError;
pub use error::JvmError;
pub use hook::{
    DetourError, DetourResult, Invocation, Outcome, abort_batch, begin_batch, commit_batch,
    disable_all, enable_all, hook, hook_guarded, unhook_all,
};
pub use member::Member;
pub use object::{
    call_bool, call_double, call_float, call_method, call_object, call_string, call_void, elements,
    field_bool, field_byte, field_double, field_float, field_int, field_long, field_object, ints,
    java_string, read_string, set_field_bool, set_field_double, set_field_float, set_field_int,
    set_field_object,
};
pub use value::Value;
pub use vm::get_running_vm;
