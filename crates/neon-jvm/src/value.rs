use jni::{
    Env, JValue,
    objects::{JClass, JObject},
    refs::Global,
};

use crate::{JvmError, descriptor::Kind};

#[derive(Debug)]
pub enum Value<'local> {
    Void,
    Boolean(bool),
    Byte(i8),
    Char(u16),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    Object(JObject<'local>),
}

pub(crate) struct Slot {
    pub(crate) kind: Kind,
    pub(crate) class: Option<Global<JClass<'static>>>,
}

impl<'local> Value<'local> {
    pub(crate) fn as_jni(&self) -> Option<JValue<'_>> {
        Some(match self {
            Self::Void => return None,
            Self::Boolean(value) => JValue::Bool(*value),
            Self::Byte(value) => JValue::Byte(*value),
            Self::Char(value) => JValue::Char(*value),
            Self::Short(value) => JValue::Short(*value),
            Self::Int(value) => JValue::Int(*value),
            Self::Long(value) => JValue::Long(*value),
            Self::Float(value) => JValue::Float(*value),
            Self::Double(value) => JValue::Double(*value),
            Self::Object(value) => JValue::Object(value),
        })
    }

    pub(crate) fn bits(&self) -> Option<i64> {
        Some(match self {
            Self::Void | Self::Object(_) => return None,
            Self::Boolean(value) => i64::from(*value),
            Self::Byte(value) => i64::from(*value),
            Self::Char(value) => i64::from(*value),
            Self::Short(value) => i64::from(*value),
            Self::Int(value) => i64::from(*value),
            Self::Long(value) => *value,
            Self::Float(value) => i64::from(value.to_bits() as i32),
            Self::Double(value) => value.to_bits() as i64,
        })
    }

    pub(crate) fn duplicate(&self, env: &mut Env<'local>) -> Result<Self, JvmError> {
        Ok(match self {
            Self::Void => Self::Void,
            Self::Boolean(value) => Self::Boolean(*value),
            Self::Byte(value) => Self::Byte(*value),
            Self::Char(value) => Self::Char(*value),
            Self::Short(value) => Self::Short(*value),
            Self::Int(value) => Self::Int(*value),
            Self::Long(value) => Self::Long(*value),
            Self::Float(value) => Self::Float(*value),
            Self::Double(value) => Self::Double(*value),
            Self::Object(value) if value.is_null() => Self::Object(JObject::null()),
            Self::Object(value) => Self::Object(env.new_local_ref(value)?),
        })
    }
}

impl Slot {
    pub(crate) fn accepts(&self, env: &mut Env, value: &Value) -> Result<bool, JvmError> {
        Ok(match (&self.kind, value) {
            (Kind::Void, Value::Void)
            | (Kind::Boolean, Value::Boolean(_))
            | (Kind::Byte, Value::Byte(_))
            | (Kind::Char, Value::Char(_))
            | (Kind::Short, Value::Short(_))
            | (Kind::Int, Value::Int(_))
            | (Kind::Long, Value::Long(_))
            | (Kind::Float, Value::Float(_))
            | (Kind::Double, Value::Double(_)) => true,
            (Kind::Reference(_), Value::Object(object)) => match &self.class {
                _ if object.is_null() => true,

                Some(class) => {
                    let class: &JClass = class;

                    env.is_instance_of(object, class)?
                }

                None => false,
            },
            _ => false,
        })
    }

    pub(crate) fn default_value<'local>(&self) -> Value<'local> {
        match self.kind {
            Kind::Void => Value::Void,
            Kind::Boolean => Value::Boolean(false),
            Kind::Byte => Value::Byte(0),
            Kind::Char => Value::Char(0),
            Kind::Short => Value::Short(0),
            Kind::Int => Value::Int(0),
            Kind::Long => Value::Long(0),
            Kind::Float => Value::Float(0.0),
            Kind::Double => Value::Double(0.0),
            Kind::Reference(_) => Value::Object(JObject::null()),
        }
    }

    pub(crate) fn decode<'local>(&self, bits: i64) -> Value<'local> {
        match self.kind {
            Kind::Void => Value::Void,
            Kind::Reference(_) => Value::Object(JObject::null()),
            Kind::Boolean => Value::Boolean(bits != 0),
            Kind::Byte => Value::Byte(bits as i8),
            Kind::Char => Value::Char(bits as u16),
            Kind::Short => Value::Short(bits as i16),
            Kind::Int => Value::Int(bits as i32),
            Kind::Long => Value::Long(bits),
            Kind::Float => Value::Float(f32::from_bits(bits as u32)),
            Kind::Double => Value::Double(f64::from_bits(bits as u64)),
        }
    }
}
