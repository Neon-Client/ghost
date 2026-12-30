use thiserror::Error;

use crate::descriptor::{Kind, parse_method};

const DISPATCH_DESCRIPTOR: &str = "(ILjava/lang/Object;[Ljava/lang/Object;[J)Z";
const ACC_STATIC: u16 = 0x0008;
const PROLOGUE_STACK: u16 = 8;
const PROLOGUE_LOCALS: u16 = 2;

#[derive(Debug, PartialEq, Eq, Error)]
pub enum ClassFileError {
    #[error("class file ends early at offset {offset}")]
    Truncated { offset: usize },

    #[error("unknown constant pool tag {tag}")]
    UnknownConstant { tag: u8 },

    #[error("unknown stack map frame type {frame_type}")]
    UnknownFrame { frame_type: u8 },

    #[error("method {name}{descriptor} has no code in this class")]
    MethodNotFound { name: String, descriptor: String },

    #[error("constant pool is full")]
    ConstantPoolFull,

    #[error("method code would be {length} bytes")]
    CodeTooLarge { length: usize },

    #[error("malformed method descriptor {descriptor}")]
    BadDescriptor { descriptor: String },

    #[error("method has too many parameters to hook")]
    TooManyParameters,
}

pub(crate) struct Target {
    pub(crate) name: &'static str,
    pub(crate) descriptor: &'static str,
    pub(crate) id: u16,
}

struct Pool {
    count: u16,
    bytes: Vec<u8>,
}

struct Prologue {
    code: Vec<u8>,
    resume: u16,
}

struct Reader<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl Pool {
    fn add(&mut self, tag: u8, body: &[u8]) -> Result<u16, ClassFileError> {
        let index = self.count;

        self.count = index
            .checked_add(1)
            .ok_or(ClassFileError::ConstantPoolFull)?;
        self.bytes.push(tag);
        self.bytes.extend_from_slice(body);

        Ok(index)
    }

    fn utf8(&mut self, value: &str) -> Result<u16, ClassFileError> {
        let mut body = (value.len() as u16).to_be_bytes().to_vec();

        body.extend_from_slice(value.as_bytes());

        self.add(1, &body) // CONSTANT_Utf8
    }

    fn class(&mut self, name: &str) -> Result<u16, ClassFileError> {
        let name = self.utf8(name)?;

        self.add(7, &name.to_be_bytes()) // CONSTANT_Class
    }

    fn method(&mut self, owner: &str, name: &str, descriptor: &str) -> Result<u16, ClassFileError> {
        let owner = self.class(owner)?;
        let name = self.utf8(name)?;
        let descriptor = self.utf8(descriptor)?;

        let mut name_and_type = name.to_be_bytes().to_vec();

        push_u16(&mut name_and_type, descriptor);

        let name_and_type = self.add(12, &name_and_type)?; // CONSTANT_NameAndType

        let mut method = owner.to_be_bytes().to_vec();

        push_u16(&mut method, name_and_type);

        self.add(10, &method) // CONSTANT_Methodref
    }
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], ClassFileError> {
        let taken = self
            .offset
            .checked_add(length)
            .and_then(|end| self.bytes.get(self.offset..end))
            .ok_or(ClassFileError::Truncated {
                offset: self.offset,
            })?;

        self.offset += length;

        Ok(taken)
    }

    fn u8(&mut self) -> Result<u8, ClassFileError> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16, ClassFileError> {
        let bytes = self.take(2)?;

        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32, ClassFileError> {
        let bytes = self.take(4)?;

        Ok(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn rest(&self) -> &'a [u8] {
        &self.bytes[self.offset..]
    }
}

pub(crate) fn detour(
    class: &[u8],
    targets: &[Target],
    owner: &str,
    dispatch: &str,
) -> Result<Vec<u8>, ClassFileError> {
    let mut reader = Reader::new(class);

    let header = reader.take(8)?;
    let major = u16::from_be_bytes([header[6], header[7]]);
    let count = reader.u16()?;
    let pool_start = reader.offset;
    let utf8 = read_pool(&mut reader, count)?;

    let mut pool = Pool {
        count,
        bytes: class[pool_start..reader.offset].to_vec(),
    };

    let dispatch = pool.method(owner, dispatch, DISPATCH_DESCRIPTOR)?;
    let stack_map_name = pool.utf8("StackMapTable")?;

    let body_start = reader.offset;

    reader.take(6)?;

    let interfaces = reader.u16()?;

    reader.take(usize::from(interfaces) * 2)?;

    for _ in 0..reader.u16()? {
        reader.take(6)?;
        skip_attributes(&mut reader)?;
    }

    let methods = reader.u16()?;
    let mut body = class[body_start..reader.offset].to_vec();
    let mut patched = vec![false; targets.len()];

    for _ in 0..methods {
        let access = reader.u16()?;
        let name = reader.u16()?;
        let kind = reader.u16()?;
        let attributes = reader.u16()?;

        let target = targets.iter().position(|target| {
            utf8_at(&utf8, name) == Some(target.name.as_bytes())
                && utf8_at(&utf8, kind) == Some(target.descriptor.as_bytes())
        });

        for value in [access, name, kind, attributes] {
            push_u16(&mut body, value);
        }

        for _ in 0..attributes {
            let attribute = reader.u16()?;
            let length = reader.u32()? as usize;
            let info = reader.take(length)?;

            match target {
                Some(index) if utf8_at(&utf8, attribute) == Some(b"Code") => {
                    let mut code = Reader::new(info);

                    code.take(2)?;

                    let prologue = prologue(
                        &mut pool,
                        &targets[index],
                        access & ACC_STATIC != 0,
                        dispatch,
                        code.u16()?,
                    )?;
                    let frames = (major >= 50).then_some(stack_map_name);

                    push_attribute(
                        &mut body,
                        attribute,
                        &patch_code(info, &utf8, &prologue, frames)?,
                    );
                    patched[index] = true;
                }

                _ => push_attribute(&mut body, attribute, info),
            }
        }
    }

    if let Some(index) = patched.iter().position(|patched| !patched) {
        return Err(ClassFileError::MethodNotFound {
            name: targets[index].name.into(),
            descriptor: targets[index].descriptor.into(),
        });
    }

    let mut output = header.to_vec();

    push_u16(&mut output, pool.count);
    output.extend_from_slice(&pool.bytes);
    output.extend_from_slice(&body);
    output.extend_from_slice(reader.rest());

    Ok(output)
}

fn prologue(
    pool: &mut Pool,
    target: &Target,
    is_static: bool,
    dispatch: u16,
    first_local: u16,
) -> Result<Prologue, ClassFileError> {
    let (parameters, returns) =
        parse_method(target.descriptor).ok_or_else(|| ClassFileError::BadDescriptor {
            descriptor: target.descriptor.into(),
        })?;
    let references = parameters.iter().filter(|kind| kind.is_reference()).count();

    let reference_length = references.max(usize::from(returns.is_reference()));
    let primitive_length = (parameters.len() - references).max(usize::from(returns.is_primitive()));
    let reference_local = first_local;
    let primitive_local = first_local + 1;

    let mut slots = Vec::with_capacity(parameters.len());
    let mut slot = usize::from(!is_static);

    for kind in &parameters {
        slots.push(u8::try_from(slot).map_err(|_| ClassFileError::TooManyParameters)?);
        slot += kind.slots();
    }

    let mut code = Vec::new();

    if reference_length == 0 {
        code.push(0x01); // aconst_null
    } else {
        let object_class = pool.class("java/lang/Object")?;

        code.push(0x11); // sipush
        push_u16(&mut code, reference_length as u16);
        code.push(0xbd); // anewarray
        push_u16(&mut code, object_class);

        let references = parameters
            .iter()
            .zip(&slots)
            .filter(|(kind, _)| kind.is_reference());

        for (index, (_, slot)) in references.enumerate() {
            code.extend_from_slice(&[0x59, 0x11]); // dup, sipush
            push_u16(&mut code, index as u16);
            code.extend_from_slice(&[0x19, *slot, 0x53]); // aload slot, aastore
        }
    }

    push_wide(&mut code, 0x3a, reference_local); // astore

    if primitive_length == 0 {
        code.push(0x01); // aconst_null
    } else {
        code.push(0x11); // sipush
        push_u16(&mut code, primitive_length as u16);
        code.extend_from_slice(&[0xbc, 11]); // newarray long

        let primitives = parameters
            .iter()
            .zip(&slots)
            .filter(|(kind, _)| kind.is_primitive());

        for (index, (kind, slot)) in primitives.enumerate() {
            code.extend_from_slice(&[0x59, 0x11]); // dup, sipush
            push_u16(&mut code, index as u16);
            code.extend_from_slice(&[kind.load_opcode(), *slot]);
            push_widening(pool, &mut code, kind)?;
            code.push(0x50); // lastore
        }
    }

    push_wide(&mut code, 0x3a, primitive_local); // astore

    code.push(0x11); // sipush
    push_u16(&mut code, target.id);
    code.push(if is_static { 0x01 } else { 0x2a }); // aconst_null or aload_0 (this)
    push_wide(&mut code, 0x19, reference_local); // aload
    push_wide(&mut code, 0x19, primitive_local); // aload
    code.push(0xb8); // invokestatic
    push_u16(&mut code, dispatch);

    let mut early_return = Vec::new();

    match &returns {
        Kind::Void => {}

        Kind::Reference(name) => {
            let class = pool.class(name)?;

            push_wide(&mut early_return, 0x19, reference_local); // aload
            early_return.extend_from_slice(&[0x03, 0x32, 0xc0]); // iconst_0, aaload, checkcast
            push_u16(&mut early_return, class);
        }

        kind => {
            push_wide(&mut early_return, 0x19, primitive_local); // aload
            early_return.extend_from_slice(&[0x03, 0x2f]); // iconst_0, laload
            push_narrowing(pool, &mut early_return, kind)?;
        }
    }

    early_return.push(returns.return_opcode());

    // Skip the early return when the dispatcher returns false
    code.push(0x99); // ifeq
    push_u16(&mut code, early_return.len() as u16 + 3);
    code.extend_from_slice(&early_return);

    let resume = code.len() as u16;

    code.push(0x00); // nop, the target of the ifeq
    // Pad with nops, since switch instructions depend on their offset modulo 4
    code.resize(code.len().next_multiple_of(4), 0x00);

    Ok(Prologue { code, resume })
}

fn push_wide(code: &mut Vec<u8>, opcode: u8, local: u16) {
    code.extend_from_slice(&[0xc4, opcode]); // wide
    push_u16(code, local);
}

fn push_widening(pool: &mut Pool, code: &mut Vec<u8>, kind: &Kind) -> Result<(), ClassFileError> {
    match kind {
        Kind::Long => {}

        Kind::Float => {
            let bits = pool.method("java/lang/Float", "floatToRawIntBits", "(F)I")?;

            code.push(0xb8); // invokestatic
            push_u16(code, bits);
            code.push(0x85); // i2l
        }

        Kind::Double => {
            let bits = pool.method("java/lang/Double", "doubleToRawLongBits", "(D)J")?;

            code.push(0xb8); // invokestatic
            push_u16(code, bits);
        }

        _ => code.push(0x85), // i2l
    }

    Ok(())
}

fn push_narrowing(pool: &mut Pool, code: &mut Vec<u8>, kind: &Kind) -> Result<(), ClassFileError> {
    match kind {
        Kind::Long => {}

        Kind::Float => {
            let value = pool.method("java/lang/Float", "intBitsToFloat", "(I)F")?;

            code.push(0x88); // l2i
            code.push(0xb8); // invokestatic
            push_u16(code, value);
        }

        Kind::Double => {
            let value = pool.method("java/lang/Double", "longBitsToDouble", "(J)D")?;

            code.push(0xb8); // invokestatic
            push_u16(code, value);
        }

        _ => code.push(0x88), // l2i
    }

    Ok(())
}

fn read_pool<'a>(
    reader: &mut Reader<'a>,
    count: u16,
) -> Result<Vec<Option<&'a [u8]>>, ClassFileError> {
    let mut utf8 = vec![None; usize::from(count)];
    let mut index = 1;

    while index < usize::from(count) {
        let mut slots = 1;

        match reader.u8()? {
            1 => {
                let length = reader.u16()?;

                utf8[index] = Some(reader.take(usize::from(length))?);
            }

            3 | 4 | 9..=12 | 17 | 18 => {
                reader.take(4)?;
            }

            5 | 6 => {
                // long and double take two pool slots
                reader.take(8)?;
                slots = 2;
            }

            7 | 8 | 16 | 19 | 20 => {
                reader.take(2)?;
            }

            15 => {
                reader.take(3)?;
            }

            tag => return Err(ClassFileError::UnknownConstant { tag }),
        }

        index += slots;
    }

    Ok(utf8)
}

fn utf8_at<'a>(utf8: &[Option<&'a [u8]>], index: u16) -> Option<&'a [u8]> {
    utf8.get(usize::from(index)).copied().flatten()
}

fn skip_attributes(reader: &mut Reader) -> Result<(), ClassFileError> {
    for _ in 0..reader.u16()? {
        reader.take(2)?;

        let length = reader.u32()?;

        reader.take(length as usize)?;
    }

    Ok(())
}

fn patch_code(
    info: &[u8],
    utf8: &[Option<&[u8]>],
    prologue: &Prologue,
    frames: Option<u16>,
) -> Result<Vec<u8>, ClassFileError> {
    let shift = prologue.code.len() as u16;
    let mut reader = Reader::new(info);

    let max_stack = reader.u16()?.max(PROLOGUE_STACK);

    let mut output = max_stack.to_be_bytes().to_vec();

    push_u16(&mut output, reader.u16()? + PROLOGUE_LOCALS);

    let code_length = reader.u32()? as usize;
    let code = reader.take(code_length)?;
    let new_length = code_length + prologue.code.len();

    if new_length > usize::from(u16::MAX) {
        return Err(ClassFileError::CodeTooLarge { length: new_length });
    }

    output.extend_from_slice(&(new_length as u32).to_be_bytes());
    output.extend_from_slice(&prologue.code);
    output.extend_from_slice(code);

    let handlers = reader.u16()?;

    push_u16(&mut output, handlers);

    for _ in 0..handlers {
        for _ in 0..3 {
            push_u16(&mut output, reader.u16()? + shift);
        }

        push_u16(&mut output, reader.u16()?);
    }

    let attributes = reader.u16()?;
    let mut patched = Vec::new();
    let mut has_stack_map = false;

    for _ in 0..attributes {
        let attribute = reader.u16()?;
        let length = reader.u32()? as usize;
        let info = reader.take(length)?;

        let info = match utf8_at(utf8, attribute) {
            Some(b"LineNumberTable") => patch_table(info, 4, shift, false)?,

            Some(b"LocalVariableTable" | b"LocalVariableTypeTable") => {
                patch_table(info, 10, shift, true)?
            }

            Some(b"StackMapTable") if frames.is_some() => {
                has_stack_map = true;
                patch_stack_map(info, shift, prologue.resume)?
            }

            _ => info.to_vec(),
        };

        push_attribute(&mut patched, attribute, &info);
    }

    let added = match frames {
        Some(attribute_name) if !has_stack_map => {
            let table = patch_stack_map(&[0, 0], shift, prologue.resume)?;

            push_attribute(&mut patched, attribute_name, &table);
            1
        }

        _ => 0,
    };

    push_u16(&mut output, attributes + added);
    output.extend_from_slice(&patched);

    Ok(output)
}

fn patch_table(
    info: &[u8],
    entry_length: usize,
    shift: u16,
    has_range: bool,
) -> Result<Vec<u8>, ClassFileError> {
    let mut reader = Reader::new(info);

    let entries = reader.u16()?;
    let mut output = entries.to_be_bytes().to_vec();

    for _ in 0..entries {
        let start = reader.u16()?;

        if has_range && start == 0 {
            push_u16(&mut output, 0);
            push_u16(&mut output, reader.u16()? + shift);
            output.extend_from_slice(reader.take(entry_length - 4)?);
        } else {
            push_u16(&mut output, start + shift);
            output.extend_from_slice(reader.take(entry_length - 2)?);
        }
    }

    Ok(output)
}

fn patch_stack_map(info: &[u8], shift: u16, resume: u16) -> Result<Vec<u8>, ClassFileError> {
    let mut reader = Reader::new(info);

    let frames = reader.u16()?;
    let mut output = (frames + 1).to_be_bytes().to_vec();

    if resume < 64 {
        output.push(resume as u8);
    } else {
        output.push(251); // same_frame_extended
        push_u16(&mut output, resume);
    }

    for index in 0..frames {
        let added = if index == 0 { shift - resume - 1 } else { 0 };
        let frame_type = reader.u8()?;

        match frame_type {
            0..=63 => {
                let delta = u16::from(frame_type) + added;

                if delta < 64 {
                    output.push(delta as u8);
                } else {
                    output.push(251); // same_frame_extended
                    push_u16(&mut output, delta);
                }
            }

            64..=127 => {
                let delta = u16::from(frame_type - 64) + added;

                if delta < 64 {
                    output.push(64 + delta as u8);
                } else {
                    output.push(247); // same_locals_1_stack_item_frame_extended
                    push_u16(&mut output, delta);
                }

                copy_types(&mut reader, &mut output, 1, shift)?;
            }

            247..=255 => {
                output.push(frame_type);
                push_u16(&mut output, reader.u16()? + added);

                match frame_type {
                    247 => copy_types(&mut reader, &mut output, 1, shift)?,

                    252..=254 => {
                        copy_types(&mut reader, &mut output, u16::from(frame_type - 251), shift)?
                    }

                    255 => {
                        for _ in 0..2 {
                            let count = reader.u16()?;

                            push_u16(&mut output, count);
                            copy_types(&mut reader, &mut output, count, shift)?;
                        }
                    }

                    _ => {}
                }
            }

            frame_type => return Err(ClassFileError::UnknownFrame { frame_type }),
        }
    }

    Ok(output)
}

fn copy_types(
    reader: &mut Reader,
    output: &mut Vec<u8>,
    count: u16,
    shift: u16,
) -> Result<(), ClassFileError> {
    for _ in 0..count {
        let tag = reader.u8()?;

        output.push(tag);

        match tag {
            7 => push_u16(output, reader.u16()?), // Object_variable_info
            8 => push_u16(output, reader.u16()? + shift), // Uninitialized_variable_info
            _ => {}
        }
    }

    Ok(())
}

fn push_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_be_bytes());
}

fn push_attribute(output: &mut Vec<u8>, name: u16, info: &[u8]) {
    push_u16(output, name);

    output.extend_from_slice(&(info.len() as u32).to_be_bytes());
    output.extend_from_slice(info);
}

pub(crate) fn native_holder(name: &str, method: &str) -> Result<Vec<u8>, ClassFileError> {
    let mut pool = Pool {
        count: 1,
        bytes: Vec::new(),
    };

    let this = pool.class(name)?;
    let parent = pool.class("java/lang/Object")?;
    let method = pool.utf8(method)?;
    let descriptor = pool.utf8(DISPATCH_DESCRIPTOR)?;

    // Class file magic, then version 52 (Java 8)
    let mut output = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 52];

    push_u16(&mut output, pool.count);
    output.extend_from_slice(&pool.bytes);

    // A public final class (0x0031) with one public static native method (0x0109)
    for value in [
        0x0031, this, parent, 0, 0, 1, 0x0109, method, descriptor, 0, 0,
    ] {
        push_u16(&mut output, value);
    }

    Ok(output)
}
