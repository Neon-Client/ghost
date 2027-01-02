use std::ffi::{CStr, c_char, c_void};

use jni::{JValue, objects::JObject};
use neon_jvm::{Member, get_running_vm};
use neon_sdk::SdkError;

use crate::polydium::{FromJava, call};

const COMPAT: &str = "yt.ren.astatine.compat.GLCompat";
const VIEWPORT: u32 = 0x0BA2;
const COLOR_CLEAR_VALUE: u32 = 0x0C22;

pub(super) fn proc_address(name: &str) -> Option<*const c_void> {
    Some(match name {
        "glGetString" => get_string as *const c_void,
        "glGetIntegerv" => get_integerv as *const c_void,
        "glGetFloatv" => get_floatv as *const c_void,
        "glGenTextures" => gen_textures as *const c_void,
        "glDeleteTextures" => delete_textures as *const c_void,
        "glTexImage2D" => tex_image_2d as *const c_void,
        "glShaderSource" => shader_source as *const c_void,
        "glCompileShader" => compile_shader as *const c_void,
        "glGetShaderiv" => get_shaderiv as *const c_void,
        "glGetProgramiv" => get_programiv as *const c_void,
        "glGetUniformLocation" => get_uniform_location as *const c_void,
        "glGenFramebuffers" => gen_framebuffers as *const c_void,
        "glDeleteFramebuffers" => delete_framebuffers as *const c_void,
        _ => return None,
    })
}

fn compat(name: &'static str, descriptor: &'static str) -> Member {
    Member::new(COMPAT, name, descriptor)
}

fn call_with_text<T: FromJava>(member: &Member, number: u32, text: &str) -> T {
    let call = || -> Result<T, SdkError> {
        get_running_vm()?.attach_current_thread_for_scope(|env| {
            env.with_local_frame(4, |env| -> Result<T, SdkError> {
                let text = env.new_string(text)?;
                let value = neon_sdk::backend()?.classes().call_static(
                    env,
                    member,
                    &[JValue::Int(number as i32), JValue::Object(&text)],
                )?;

                Ok(T::from_java(value)?)
            })
        })
    };

    call().unwrap_or_default()
}

unsafe extern "system" fn get_string(name: u32) -> *const c_char {
    const VERSION: u32 = 0x1F02;
    const EXTENSIONS: u32 = 0x1F03;
    const SHADING_LANGUAGE_VERSION: u32 = 0x8B8C;

    match name {
        VERSION => c"2.1 Astatine",
        SHADING_LANGUAGE_VERSION => c"1.20",
        EXTENSIONS => c"",
        _ => c"Astatine",
    }
    .as_ptr()
}

unsafe extern "system" fn get_integerv(name: u32, out: *mut i32) {
    if out.is_null() {
        return;
    }

    if name == VIEWPORT {
        call::<()>(
            &Member::new("yt.ren.astatine.Native", "getViewport", "(J)V"),
            &[JValue::Long(out as i64)],
        );
    } else {
        let value = call(&compat("glGetInteger", "(I)I"), &[JValue::Int(name as i32)]);

        unsafe { out.write(value) };
    }
}

unsafe extern "system" fn get_floatv(name: u32, out: *mut f32) {
    if out.is_null() {
        return;
    }

    if name == COLOR_CLEAR_VALUE {
        unsafe { out.cast::<[f32; 4]>().write([0.0; 4]) };
    } else {
        let value = call(&compat("glGetFloat", "(I)F"), &[JValue::Int(name as i32)]);

        unsafe { out.write(value) };
    }
}

unsafe extern "system" fn gen_textures(count: i32, names: *mut u32) {
    generate(count, names, "glGenTextures");
}

unsafe extern "system" fn delete_textures(count: i32, names: *const u32) {
    delete(count, names, "glDeleteTextures");
}

unsafe extern "system" fn gen_framebuffers(count: i32, names: *mut u32) {
    generate(count, names, "glGenFramebuffers");
}

unsafe extern "system" fn delete_framebuffers(count: i32, names: *const u32) {
    delete(count, names, "glDeleteFramebuffers");
}

fn generate(count: i32, names: *mut u32, function: &'static str) {
    if names.is_null() {
        return;
    }

    for index in 0..count.max(0) as usize {
        let name: i32 = call(&compat(function, "()I"), &[]);

        unsafe { names.add(index).write(name as u32) };
    }
}

fn delete(count: i32, names: *const u32, function: &'static str) {
    if names.is_null() {
        return;
    }

    for index in 0..count.max(0) as usize {
        let name = unsafe { names.add(index).read() };

        call::<()>(&compat(function, "(I)V"), &[JValue::Int(name as i32)]);
    }
}

#[allow(clippy::too_many_arguments)]
unsafe extern "system" fn tex_image_2d(
    target: u32,
    level: i32,
    internal_format: i32,
    width: i32,
    height: i32,
    border: i32,
    format: u32,
    kind: u32,
    _pixels: *const c_void,
) {
    let pixels = JObject::null();

    call::<()>(
        &compat("glTexImage2D", "(IIIIIIIILjava/nio/ByteBuffer;)V"),
        &[
            JValue::Int(target as i32),
            JValue::Int(level),
            JValue::Int(internal_format),
            JValue::Int(width),
            JValue::Int(height),
            JValue::Int(border),
            JValue::Int(format as i32),
            JValue::Int(kind as i32),
            JValue::Object(&pixels),
        ],
    );
}

unsafe extern "system" fn shader_source(
    shader: u32,
    count: i32,
    sources: *const *const c_char,
    lengths: *const i32,
) {
    if sources.is_null() {
        return;
    }

    let mut text = String::new();

    for index in 0..count.max(0) as usize {
        let source = unsafe { sources.add(index).read() };

        if source.is_null() {
            continue;
        }

        let length = if lengths.is_null() {
            -1
        } else {
            unsafe { lengths.add(index).read() }
        };
        let bytes = if length < 0 {
            unsafe { CStr::from_ptr(source) }.to_bytes()
        } else {
            unsafe { std::slice::from_raw_parts(source.cast::<u8>(), length as usize) }
        };

        text.push_str(&String::from_utf8_lossy(bytes));
    }

    call_with_text::<()>(
        &compat("glShaderSource", "(ILjava/lang/CharSequence;)V"),
        shader,
        &text,
    );
}

unsafe extern "system" fn compile_shader(_shader: u32) {}

unsafe extern "system" fn get_shaderiv(shader: u32, name: u32, out: *mut i32) {
    query(out, "glGetShaderi", shader, name);
}

unsafe extern "system" fn get_programiv(program: u32, name: u32, out: *mut i32) {
    query(out, "glGetProgrami", program, name);
}

fn query(out: *mut i32, function: &'static str, object: u32, name: u32) {
    if out.is_null() {
        return;
    }

    let value = call(
        &compat(function, "(II)I"),
        &[JValue::Int(object as i32), JValue::Int(name as i32)],
    );

    unsafe { out.write(value) };
}

unsafe extern "system" fn get_uniform_location(program: u32, name: *const c_char) -> i32 {
    if name.is_null() {
        return -1;
    }

    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy();
    let member = compat("glGetUniformLocation", "(ILjava/lang/CharSequence;)I");

    call_with_text::<Location>(&member, program, &name).0
}

struct Location(i32);

impl Default for Location {
    fn default() -> Self {
        Self(-1)
    }
}

impl FromJava for Location {
    fn from_java(value: jni::objects::JValueOwned) -> Result<Self, jni::errors::Error> {
        value.i().map(Self)
    }
}
