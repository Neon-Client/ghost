#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Void,
    Boolean,
    Byte,
    Char,
    Short,
    Int,
    Long,
    Float,
    Double,
    Reference(String),
}

impl Kind {
    pub(crate) fn is_reference(&self) -> bool {
        matches!(self, Self::Reference(_))
    }

    pub(crate) fn is_primitive(&self) -> bool {
        !matches!(self, Self::Void | Self::Reference(_))
    }

    pub(crate) fn load_opcode(&self) -> u8 {
        match self {
            Self::Long => 0x16,                      // lload
            Self::Float => 0x17,                     // fload
            Self::Double => 0x18,                    // dload
            Self::Void | Self::Reference(_) => 0x19, // aload
            _ => 0x15,                               // iload
        }
    }

    pub(crate) fn return_opcode(&self) -> u8 {
        match self {
            Self::Void => 0xb1,         // return
            Self::Long => 0xad,         // lreturn
            Self::Float => 0xae,        // freturn
            Self::Double => 0xaf,       // dreturn
            Self::Reference(_) => 0xb0, // areturn
            _ => 0xac,                  // ireturn
        }
    }

    pub(crate) fn slots(&self) -> usize {
        match self {
            Self::Long | Self::Double => 2,
            _ => 1,
        }
    }
}

pub(crate) fn parse_method(descriptor: &str) -> Option<(Vec<Kind>, Kind)> {
    let (mut parameters, returns) = descriptor.strip_prefix('(')?.split_once(')')?;
    let mut kinds = Vec::new();

    while !parameters.is_empty() {
        let (kind, rest) = parse_kind(parameters)?;

        if kind == Kind::Void {
            return None;
        }

        kinds.push(kind);
        parameters = rest;
    }

    let (returns, rest) = parse_kind(returns)?;

    rest.is_empty().then_some((kinds, returns))
}

fn parse_kind(descriptor: &str) -> Option<(Kind, &str)> {
    let dimensions = descriptor.len() - descriptor.trim_start_matches('[').len();
    let element = &descriptor[dimensions..];

    let length = match element.chars().next()? {
        'L' => element.find(';')? + 1,
        'V' | 'Z' | 'B' | 'C' | 'S' | 'I' | 'J' | 'F' | 'D' => 1,
        _ => return None,
    };
    let (parsed, rest) = descriptor.split_at(dimensions + length);

    let kind = match parsed {
        "V" => Kind::Void,
        "Z" => Kind::Boolean,
        "B" => Kind::Byte,
        "C" => Kind::Char,
        "S" => Kind::Short,
        "I" => Kind::Int,
        "J" => Kind::Long,
        "F" => Kind::Float,
        "D" => Kind::Double,
        array if dimensions > 0 => Kind::Reference(array.into()),
        class => Kind::Reference(class.strip_prefix('L')?.strip_suffix(';')?.into()),
    };

    Some((kind, rest))
}
