use std::hash::{Hash, Hasher};

use crate::JvmError;

#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub class: &'static str,
    pub name: &'static str,
    pub descriptor: &'static str,
}

impl PartialEq for Member {
    fn eq(&self, other: &Self) -> bool {
        str_eq(self.name, other.name)
            && str_eq(self.class, other.class)
            && str_eq(self.descriptor, other.descriptor)
    }
}

impl Eq for Member {}

#[inline]
fn str_eq(left: &'static str, right: &'static str) -> bool {
    (std::ptr::eq(left.as_ptr(), right.as_ptr()) && left.len() == right.len()) || left == right
}

impl Hash for Member {
    fn hash<H: Hasher>(&self, state: &mut H) {
        state.write(self.name.as_bytes());
        state.write_usize(self.class.len());
        state.write_usize(self.descriptor.len());
    }
}

impl Member {
    pub const fn new(class: &'static str, name: &'static str, descriptor: &'static str) -> Self {
        Self {
            class,
            name,
            descriptor,
        }
    }
}

impl Member {
    pub(crate) fn method_error(&self, env: &mut jni::Env, error: jni::errors::Error) -> JvmError {
        env.exception_clear();

        match error {
            jni::errors::Error::MethodNotFound { .. } => JvmError::MethodNotFound {
                class: self.class,
                name: self.name,
                descriptor: self.descriptor,
            },
            error => error.into(),
        }
    }

    pub(crate) fn field_error(&self, env: &mut jni::Env, error: jni::errors::Error) -> JvmError {
        env.exception_clear();

        match error {
            jni::errors::Error::FieldNotFound { .. } => JvmError::FieldNotFound {
                class: self.class,
                name: self.name,
                descriptor: self.descriptor,
            },
            error => error.into(),
        }
    }
}
