use std::{ffi::c_void, sync::OnceLock};

use jni::{Env, JValue, objects::JValueOwned};
use neon_jvm::{GameClasses, JvmError, Member, get_running_vm};
use neon_sdk::SdkError;

pub(crate) trait IntoJava {
    fn into_java(self) -> JValue<'static>;
}

pub(crate) trait FromJava: Default {
    fn from_java(value: JValueOwned) -> Result<Self, jni::errors::Error>;
}

impl IntoJava for i32 {
    fn into_java(self) -> JValue<'static> {
        JValue::Int(self)
    }
}

impl IntoJava for u32 {
    fn into_java(self) -> JValue<'static> {
        JValue::Int(self as i32)
    }
}

impl IntoJava for f32 {
    fn into_java(self) -> JValue<'static> {
        JValue::Float(self)
    }
}

impl IntoJava for *const c_void {
    fn into_java(self) -> JValue<'static> {
        JValue::Long(self as i64)
    }
}

impl FromJava for () {
    fn from_java(value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.v()
    }
}

impl FromJava for u8 {
    fn from_java(value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.z().map(u8::from)
    }
}

impl FromJava for i32 {
    fn from_java(value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.i()
    }
}

impl FromJava for f32 {
    fn from_java(value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.f()
    }
}

impl FromJava for usize {
    fn from_java(value: JValueOwned) -> Result<Self, jni::errors::Error> {
        value.j().map(|address| address as usize)
    }
}

macro_rules! java_functions {
    ($($class:literal $method:literal $descriptor:literal =>
        $native:ident($($argument:ident: $input:ty),*) -> $output:ty;)*) => {
        $(
            #[allow(non_snake_case)]
            unsafe extern "system" fn $native($($argument: $input),*) -> $output {
                call(
                    &Member::new($class, $method, $descriptor),
                    &[$($argument.into_java()),*],
                )
            }
        )*

        pub(crate) fn proc_address(name: &str) -> Option<*const c_void> {
            match name {
                $(stringify!($native) => Some($native as *const c_void),)*
                _ => None,
            }
        }
    };
}

pub(crate) use java_functions;

java_functions! {
    "org.lwjgl.opengl.GL11" "nglGetString" "(I)J" => glGetString(name: u32) -> usize;
    "org.lwjgl.opengl.GL11" "nglGetIntegerv" "(IJ)V" => glGetIntegerv(name: u32, out: *const c_void) -> ();
    "org.lwjgl.opengl.GL11" "nglGetFloatv" "(IJ)V" => glGetFloatv(name: u32, out: *const c_void) -> ();
    "org.lwjgl.opengl.GL11" "glIsEnabled" "(I)Z" => glIsEnabled(capability: u32) -> u8;
    "org.lwjgl.opengl.GL11" "glEnable" "(I)V" => glEnable(capability: u32) -> ();
    "org.lwjgl.opengl.GL11" "glDisable" "(I)V" => glDisable(capability: u32) -> ();
    "org.lwjgl.opengl.GL11" "glClearColor" "(FFFF)V" => glClearColor(red: f32, green: f32, blue: f32, alpha: f32) -> ();
    "org.lwjgl.opengl.GL11" "glClear" "(I)V" => glClear(mask: u32) -> ();
    "org.lwjgl.opengl.GL11" "nglGenTextures" "(IJ)V" => glGenTextures(count: i32, names: *const c_void) -> ();
    "org.lwjgl.opengl.GL11" "nglDeleteTextures" "(IJ)V" => glDeleteTextures(count: i32, names: *const c_void) -> ();
    "org.lwjgl.opengl.GL11" "glBindTexture" "(II)V" => glBindTexture(target: u32, texture: u32) -> ();
    "org.lwjgl.opengl.GL11" "glTexParameteri" "(III)V" => glTexParameteri(target: u32, name: u32, value: i32) -> ();
    "org.lwjgl.opengl.GL11" "nglTexImage2D" "(IIIIIIIIJ)V" => glTexImage2D(target: u32, level: i32, internal_format: i32, width: i32, height: i32, border: i32, format: u32, kind: u32, pixels: *const c_void) -> ();
    "org.lwjgl.opengl.GL20" "glCreateShader" "(I)I" => glCreateShader(kind: u32) -> i32;
    "org.lwjgl.opengl.GL20" "nglShaderSource" "(IIJJ)V" => glShaderSource(shader: u32, count: i32, sources: *const c_void, lengths: *const c_void) -> ();
    "org.lwjgl.opengl.GL20" "glCompileShader" "(I)V" => glCompileShader(shader: u32) -> ();
    "org.lwjgl.opengl.GL20" "nglGetShaderiv" "(IIJ)V" => glGetShaderiv(shader: u32, name: u32, out: *const c_void) -> ();
    "org.lwjgl.opengl.GL20" "glDeleteShader" "(I)V" => glDeleteShader(shader: u32) -> ();
    "org.lwjgl.opengl.GL20" "glCreateProgram" "()I" => glCreateProgram() -> i32;
    "org.lwjgl.opengl.GL20" "glAttachShader" "(II)V" => glAttachShader(program: u32, shader: u32) -> ();
    "org.lwjgl.opengl.GL20" "glDetachShader" "(II)V" => glDetachShader(program: u32, shader: u32) -> ();
    "org.lwjgl.opengl.GL20" "glLinkProgram" "(I)V" => glLinkProgram(program: u32) -> ();
    "org.lwjgl.opengl.GL20" "nglGetProgramiv" "(IIJ)V" => glGetProgramiv(program: u32, name: u32, out: *const c_void) -> ();
    "org.lwjgl.opengl.GL20" "glUseProgram" "(I)V" => glUseProgram(program: u32) -> ();
    "org.lwjgl.opengl.GL20" "glDeleteProgram" "(I)V" => glDeleteProgram(program: u32) -> ();
    "org.lwjgl.opengl.GL20" "nglGetUniformLocation" "(IJ)I" => glGetUniformLocation(program: u32, name: *const c_void) -> i32;
    "org.lwjgl.opengl.GL20" "glUniform1i" "(II)V" => glUniform1i(location: i32, value: i32) -> ();
    "org.lwjgl.opengl.GL20" "glUniform4f" "(IFFFF)V" => glUniform4f(location: i32, x: f32, y: f32, z: f32, w: f32) -> ();
    "org.lwjgl.opengl.GL30" "nglGetStringi" "(II)J" => glGetStringi(name: u32, index: u32) -> usize;
    "org.lwjgl.opengl.GL30" "nglGenFramebuffers" "(IJ)V" => glGenFramebuffers(count: i32, names: *const c_void) -> ();
    "org.lwjgl.opengl.GL30" "nglDeleteFramebuffers" "(IJ)V" => glDeleteFramebuffers(count: i32, names: *const c_void) -> ();
    "org.lwjgl.opengl.GL30" "glBindFramebuffer" "(II)V" => glBindFramebuffer(target: u32, framebuffer: u32) -> ();
    "org.lwjgl.opengl.GL30" "glFramebufferTexture2D" "(IIIII)V" => glFramebufferTexture2D(target: u32, attachment: u32, texture_target: u32, texture: u32, level: i32) -> ();
}

pub fn uses_vulkan(env: &mut Env, classes: &GameClasses) -> Result<bool, JvmError> {
    const ACTIVE: Member =
        Member::new("org.polyfrost.polydium.api.PolydiumVulkan", "active", "()Z");

    static USES_VULKAN: OnceLock<bool> = OnceLock::new();

    if let Some(&active) = USES_VULKAN.get() {
        return Ok(active);
    }

    let active =
        classes.exists(env, ACTIVE.class)? && classes.call_static(env, &ACTIVE, &[])?.z()?;

    Ok(*USES_VULKAN.get_or_init(|| active))
}

pub(crate) fn call<T: FromJava>(member: &Member, arguments: &[JValue]) -> T {
    let call = || -> Result<T, SdkError> {
        get_running_vm()?.attach_current_thread_for_scope(|env| {
            let value = neon_sdk::backend()?
                .classes()
                .call_static(env, member, arguments)?;

            Ok(T::from_java(value)?)
        })
    };

    call().unwrap_or_default()
}
