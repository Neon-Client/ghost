use std::ffi::c_void;

use glow::HasContext;
use neon_render::{
    DeviceDescriptor, DeviceInfo, GraphicsApi,
    external::{ExternalContext, OpenGlContext},
};

use crate::error::OpenGlError;

pub(crate) const TEXTURE_UNITS: u32 = 8;
pub(crate) const UNIFORM_SLOTS: u32 = 4;
pub(crate) const PUSH_CONSTANT_BYTES: usize = 256;

pub(crate) type GlIsEnabledi = unsafe extern "system" fn(u32, u32) -> u8;

pub(crate) struct Context {
    pub gl: glow::Context,
    pub compatibility: bool,
    pub is_enabled_i: Option<GlIsEnabledi>,
    pub vertex_array: glow::VertexArray,
    pub push_constants: glow::Buffer,
    pub info: DeviceInfo,
}

impl Context {
    pub fn new(
        context: ExternalContext,
        _descriptor: &DeviceDescriptor<'_>,
    ) -> Result<Self, OpenGlError> {
        let ExternalContext::OpenGl(OpenGlContext { mut loader }) = context else {
            return Err(OpenGlError::ForeignHandle);
        };

        let is_enabled_i = {
            let pointer = loader(c"glIsEnabledi");

            (!pointer.is_null())
                .then(|| unsafe { std::mem::transmute::<*const c_void, GlIsEnabledi>(pointer) })
        };
        let gl = unsafe { glow::Context::from_loader_function_cstr(|name| loader(name)) };
        let (major, minor) = (gl.version().major, gl.version().minor);

        if (major, minor) < (3, 3) {
            return Err(OpenGlError::Version { major, minor });
        }

        let compatibility = unsafe { gl.get_parameter_i32(glow::CONTEXT_PROFILE_MASK) } as u32
            & glow::CONTEXT_COMPATIBILITY_PROFILE_BIT
            != 0;

        let vertex_array =
            unsafe { gl.create_vertex_array() }.map_err(|message| OpenGlError::Create {
                object: "vertex array",
                message,
            })?;
        let push_constants =
            unsafe { gl.create_buffer() }.map_err(|message| OpenGlError::Create {
                object: "push constant buffer",
                message,
            })?;

        let info = unsafe {
            DeviceInfo {
                api: GraphicsApi::OpenGl,
                renderer: gl.get_parameter_string(glow::RENDERER),
                vendor: gl.get_parameter_string(glow::VENDOR),
                version: gl.get_parameter_string(glow::VERSION),
            }
        };

        Ok(Self {
            gl,
            compatibility,
            is_enabled_i,
            vertex_array,
            push_constants,
            info,
        })
    }
}

impl Drop for Context {
    fn drop(&mut self) {
        unsafe {
            self.gl.delete_vertex_array(self.vertex_array);
            self.gl.delete_buffer(self.push_constants);
        }
    }
}
