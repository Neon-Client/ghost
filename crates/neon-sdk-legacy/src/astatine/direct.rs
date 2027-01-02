use std::ffi::c_void;

use neon_jvm::Member;

use crate::polydium::{IntoJava, call, java_functions};

java_functions! {
    "yt.ren.astatine.compat.GLCompat" "glIsEnabled" "(I)Z" => glIsEnabled(capability: u32) -> u8;
    "yt.ren.astatine.compat.GLCompat" "glEnable" "(I)V" => glEnable(capability: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glDisable" "(I)V" => glDisable(capability: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glClearColor" "(FFFF)V" => glClearColor(red: f32, green: f32, blue: f32, alpha: f32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glClear" "(I)V" => glClear(mask: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glBindTexture" "(II)V" => glBindTexture(target: u32, texture: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glTexParameteri" "(III)V" => glTexParameteri(target: u32, name: u32, value: i32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glCreateShader" "(I)I" => glCreateShader(kind: u32) -> i32;
    "yt.ren.astatine.compat.GLCompat" "glDeleteShader" "(I)V" => glDeleteShader(shader: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glCreateProgram" "()I" => glCreateProgram() -> i32;
    "yt.ren.astatine.compat.GLCompat" "glAttachShader" "(II)V" => glAttachShader(program: u32, shader: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glDetachShader" "(II)V" => glDetachShader(program: u32, shader: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glLinkProgram" "(I)V" => glLinkProgram(program: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glUseProgram" "(I)V" => glUseProgram(program: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glDeleteProgram" "(I)V" => glDeleteProgram(program: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glUniform1i" "(II)V" => glUniform1i(location: i32, value: i32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glUniform4f" "(IFFFF)V" => glUniform4f(location: i32, x: f32, y: f32, z: f32, w: f32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glBindFramebuffer" "(II)V" => glBindFramebuffer(target: u32, framebuffer: u32) -> ();
    "yt.ren.astatine.compat.GLCompat" "glFramebufferTexture2D" "(IIIII)V" => glFramebufferTexture2D(target: u32, attachment: u32, texture_target: u32, texture: u32, level: i32) -> ();
}
