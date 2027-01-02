use std::ffi::{CStr, c_void};

use jni::{Env, JValue};
use neon_jvm::{Member, get_running_vm};
use neon_render::{
    Device, DeviceDescriptor, Orientation,
    external::{ExternalContext, ExternalLayout, ExternalRenderTarget, GlLoader, OpenGlContext},
};
use neon_render_opengl::OpenGlBackend;

use crate::render::{
    RenderError,
    gpu::Surface,
    platform::legacy::{classes, display},
};

pub(super) fn screen(env: &mut Env) -> Result<Surface, RenderError> {
    surface(env, 0)
}

pub(super) fn bound_framebuffer(env: &mut Env) -> Result<Surface, RenderError> {
    let framebuffer = classes()?
        .call_static(
            env,
            &Member::new("org.lwjgl.opengl.GL11", "glGetInteger", "(I)I"),
            &[JValue::Int(0x8CA6)],
        )?
        .i()?;

    surface(env, framebuffer.max(0) as u32)
}

pub(super) fn mask_surface(_env: &mut Env) -> Result<Option<Surface>, RenderError> {
    let Some((texture, extent)) = neon_sdk::take_legacy_mask_texture() else {
        return Ok(None);
    };

    Ok(Some(Surface {
        format: crate::render::gpu::FORMAT,
        target: ExternalRenderTarget::OpenGlTexture { texture },
        extent,
        layout: ExternalLayout::General,
        orientation: Orientation::Upright,
    }))
}

pub(in crate::render::platform) fn create_device() -> Result<Device, RenderError> {
    let loader: GlLoader = Box::new(|name| {
        let native = native_proc_address(name);

        if !native.is_null() {
            return native;
        }

        lwjgl_proc_address(name).unwrap_or(std::ptr::null())
    });

    Ok(Device::new::<OpenGlBackend>(
        ExternalContext::OpenGl(OpenGlContext { loader }),
        &DeviceDescriptor::default(),
    )?)
}

#[cfg(target_os = "linux")]
mod native_gl {
    use std::ffi::c_void;

    pub(super) type GetProc = unsafe extern "C" fn(*const libc::c_char) -> *const c_void;

    pub(super) struct LinuxGl {
        pub(super) handles: Vec<*mut c_void>,
        pub(super) resolvers: Vec<GetProc>,
    }

    unsafe impl Send for LinuxGl {}
    unsafe impl Sync for LinuxGl {}

    pub(super) static LINUX_GL: parking_lot::Mutex<Option<LinuxGl>> = parking_lot::Mutex::new(None);
}

pub(in crate::render::platform) fn release_libraries() -> Result<(), RenderError> {
    #[cfg(target_os = "linux")]
    {
        let mut stored = native_gl::LINUX_GL.lock();

        if let Some(gl) = stored.as_mut() {
            while let Some(handle) = gl.handles.pop() {
                if unsafe { libc::dlclose(handle) } != 0 {
                    gl.handles.push(handle);

                    let reason = unsafe { libc::dlerror() };

                    return Err(RenderError::CloseGraphicsLibrary {
                        handle: handle as usize,
                        reason: (!reason.is_null()).then(|| {
                            unsafe { CStr::from_ptr(reason) }
                                .to_string_lossy()
                                .into_owned()
                        }),
                    });
                }
            }
        }

        stored.take();
    }

    Ok(())
}

#[cfg(target_os = "linux")]
fn native_proc_address(name: &CStr) -> *const c_void {
    let mut stored = native_gl::LINUX_GL.lock();

    let gl = stored.get_or_insert_with(|| {
        let mut handles = Vec::new();
        let mut resolvers = Vec::new();

        for lib in [
            c"libGL.so.1",
            c"libGLX.so.0",
            c"libEGL.so.1",
            c"libOpenGL.so.0",
            c"libGL.so",
        ] {
            let handle = unsafe { libc::dlopen(lib.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL) };

            if handle.is_null() {
                continue;
            }

            handles.push(handle);

            for symbol in [
                c"glXGetProcAddressARB",
                c"glXGetProcAddress",
                c"eglGetProcAddress",
            ] {
                let ptr = unsafe { libc::dlsym(handle, symbol.as_ptr()) };

                if !ptr.is_null() {
                    resolvers.push(unsafe {
                        std::mem::transmute::<*mut c_void, native_gl::GetProc>(ptr)
                    });
                }
            }
        }

        native_gl::LinuxGl { handles, resolvers }
    });

    for &get_proc in &gl.resolvers {
        let ptr = unsafe { get_proc(name.as_ptr()) };

        if !ptr.is_null() {
            return ptr;
        }
    }

    for &handle in &gl.handles {
        let ptr = unsafe { libc::dlsym(handle, name.as_ptr()) };

        if !ptr.is_null() {
            return ptr as *const c_void;
        }
    }

    unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) as *const c_void }
}

#[cfg(target_os = "windows")]
fn native_proc_address(name: &CStr) -> *const c_void {
    use std::sync::OnceLock;

    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};

    type WglGetProcAddress = unsafe extern "system" fn(*const i8) -> *const c_void;

    struct WinGl {
        module: *mut c_void,
        wgl: Option<WglGetProcAddress>,
    }

    unsafe impl Send for WinGl {}
    unsafe impl Sync for WinGl {}

    static WIN_GL: OnceLock<WinGl> = OnceLock::new();

    let gl = WIN_GL.get_or_init(|| {
        let module = unsafe { GetModuleHandleA(c"opengl32.dll".as_ptr().cast()) };
        let wgl = if module.is_null() {
            None
        } else {
            unsafe { GetProcAddress(module, c"wglGetProcAddress".as_ptr().cast()) }.map(
                |func| unsafe {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, WglGetProcAddress>(
                        func,
                    )
                },
            )
        };

        WinGl { module, wgl }
    });

    if let Some(wgl) = gl.wgl {
        let ptr = unsafe { wgl(name.as_ptr()) };
        let addr = ptr as usize;

        if addr > 3 && addr != usize::MAX {
            return ptr;
        }
    }

    if !gl.module.is_null()
        && let Some(func) = unsafe { GetProcAddress(gl.module, name.as_ptr().cast()) }
    {
        return func as *const c_void;
    }

    std::ptr::null()
}

fn lwjgl_proc_address(name: &CStr) -> Result<*const c_void, RenderError> {
    get_running_vm()?.attach_current_thread_for_scope(|env| {
        env.with_local_frame(4, |env| {
            let name = env.new_string(name.to_string_lossy())?;
            let address = classes()?
                .call_static(
                    env,
                    &Member::new(
                        "org.lwjgl.opengl.GLContext",
                        "getFunctionAddress",
                        "(Ljava/lang/String;)J",
                    ),
                    &[JValue::Object(&name)],
                )?
                .j()?;

            Ok(address as usize as *const c_void)
        })
    })
}

fn surface(env: &mut Env, framebuffer: u32) -> Result<Surface, RenderError> {
    let width = display(env, "getWidth")?;
    let height = display(env, "getHeight")?;

    Ok(Surface {
        format: crate::render::gpu::FORMAT,
        target: ExternalRenderTarget::OpenGl { framebuffer },
        extent: [width, height],
        layout: ExternalLayout::General,
        orientation: Orientation::Upright,
    })
}
