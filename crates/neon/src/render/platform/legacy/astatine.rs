use std::{ffi::c_void, ptr::NonNull};

use jni::{
    Env, JValue,
    objects::{JLongArray, JObject},
};
use neon_jvm::{Member, Outcome, call_method, call_object, field_int};
use neon_render::{
    Device, DeviceDescriptor, Orientation, TextureFormat,
    external::{
        ExternalContext, ExternalLayout, ExternalRenderTarget, PfnGetInstanceProcAddr, VkDevice,
        VkImage, VkImageView, VkInstance, VkPhysicalDevice, VkQueue, VulkanContext,
    },
};
use neon_render_vulkan::VulkanBackend;
use neon_sdk::{backend, hook_member};
use neon_sdk_legacy::AstatinePresentation;

use crate::render::{
    self, RenderError,
    gpu::Surface,
    platform::{
        legacy::classes,
        vulkan::{borrowed_submission, non_zero, record_into_handle},
    },
};

const NATIVE: &str = "yt.ren.astatine.Native";
const FRAMEBUFFER_HOLDER: &str = "yt.ren.astatine.extension.FramebufferHolder";
const FRAMEBUFFER_HANDLE: Member = Member::new(FRAMEBUFFER_HOLDER, "astatine$framebuffer", "()J");
const FRAMEBUFFER_BY_NAME: Member = Member::new(
    "yt.ren.astatine.compat.GLCompat",
    "framebufferHandle",
    "(I)J",
);

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    let presentation = presentation()?;

    hook_member(
        env,
        &presentation.framebuffer_render,
        move |env, invocation| {
            if render::is_active()
                && let Some(receiver) = invocation.receiver()
                && is_game_picture(env, receiver, &presentation)
            {
                let _ = render::draw_overlay(env, screen);
            }

            Ok(Outcome::Proceed)
        },
    )?;

    Ok(())
}

pub(super) fn screen(env: &mut Env) -> Result<Surface, RenderError> {
    env.with_local_frame(8, |env| {
        let presentation = presentation()?;
        let picture = game_picture(env, &presentation)?;

        surface(env, &picture)
    })
}

pub(super) fn mask_surface(env: &mut Env) -> Result<Option<Surface>, RenderError> {
    let Some((name, _)) = neon_sdk::take_legacy_mask_texture() else {
        return Ok(None);
    };

    env.with_local_frame(8, |env| {
        let classes = classes()?;
        let texture = classes
            .call_static(
                env,
                &Member::new("yt.ren.astatine.compat.TextureNames", "peek", "(I)J"),
                &[JValue::Int(name as i32)],
            )?
            .j()?;

        if texture == 0 {
            return Ok(None);
        }

        let image = classes.call_static_object(
            env,
            &Member::new(NATIVE, "textureImage", "(J)[J"),
            &[JValue::Long(texture)],
        )?;

        if image.is_null() {
            return Ok(None);
        }

        let [image, view, format, width, height, _levels, _layout] =
            longs(env, image, "mask image")?;

        Ok(Some(Surface {
            target: ExternalRenderTarget::Vulkan {
                image: VkImage(non_zero(image, "VkImage")?),
                view: VkImageView(non_zero(view, "VkImageView")?),
            },
            extent: [width.max(0) as u32, height.max(0) as u32],
            format: texture_format(format)?,
            layout: ExternalLayout::ShaderReadOnly,
            orientation: Orientation::Flipped,
        }))
    })
}

pub(in crate::render::platform) fn create_device(env: &mut Env) -> Result<Device, RenderError> {
    env.with_local_frame(8, |env| {
        let handles = classes()?.call_static_object(
            env,
            &Member::new(NATIVE, "vulkanHandles", "()[J"),
            &[],
        )?;
        let [
            instance,
            physical_device,
            device,
            queue,
            queue_family,
            _api_version,
            get_instance_proc_addr,
        ] = longs(env, handles, "Vulkan handles")?;

        if get_instance_proc_addr == 0 {
            return Err(RenderError::NullHandle {
                handle: "vkGetInstanceProcAddr",
            });
        }

        let context = VulkanContext {
            instance: VkInstance(pointer(instance, "VkInstance")?),
            physical_device: VkPhysicalDevice(pointer(physical_device, "VkPhysicalDevice")?),
            device: VkDevice(pointer(device, "VkDevice")?),
            queue: VkQueue(pointer(queue, "VkQueue")?),
            queue_family_index: queue_family.max(0) as u32,
            get_instance_proc_addr: unsafe {
                std::mem::transmute::<usize, PfnGetInstanceProcAddr>(
                    get_instance_proc_addr as usize,
                )
            },
            submission: borrowed_submission(),
        };

        Ok(Device::new::<VulkanBackend>(
            ExternalContext::Vulkan(context),
            &DeviceDescriptor::default(),
        )?)
    })
}

pub(super) fn wait_idle(env: &mut Env) -> Result<(), RenderError> {
    let classes = classes()?;
    let mut pixel = [0u8; 4];
    let address = JValue::Long(pixel.as_mut_ptr() as i64);

    let texture = classes
        .call_static(env, &Member::new(NATIVE, "textureCreate", "()J"), &[])?
        .j()?;

    if texture == 0 {
        return Err(RenderError::NullHandle {
            handle: "Astatine texture",
        });
    }

    let texture = JValue::Long(texture);
    let (zero, one) = (JValue::Int(0), JValue::Int(1));

    classes.call_static(
        env,
        &Member::new(NATIVE, "textureAllocate", "(JII)V"),
        &[texture, one, one],
    )?;
    classes.call_static(
        env,
        &Member::new(NATIVE, "textureUpload", "(JIIIIIJ)V"),
        &[texture, zero, zero, zero, one, one, address],
    )?;
    classes.call_static(
        env,
        &Member::new(NATIVE, "readTexture", "(JJ)V"),
        &[texture, address],
    )?;
    classes.call_static(
        env,
        &Member::new(NATIVE, "textureDetach", "(J)V"),
        &[texture],
    )?;

    borrow_commands(env)?;

    Ok(())
}

fn presentation() -> Result<AstatinePresentation, RenderError> {
    neon_sdk_legacy::astatine_presentation(backend()?.info()).ok_or(RenderError::NullHandle {
        handle: "Astatine mappings",
    })
}

fn game_picture<'local>(
    env: &mut Env<'local>,
    presentation: &AstatinePresentation,
) -> Result<JObject<'local>, RenderError> {
    let minecraft = classes()?.call_static_object(env, &presentation.get_minecraft, &[])?;

    if minecraft.is_null() {
        return Err(RenderError::NullHandle {
            handle: "Minecraft",
        });
    }

    let picture = call_object(env, &minecraft, &presentation.get_framebuffer)?;

    if picture.is_null() {
        return Err(RenderError::NullHandle {
            handle: "Framebuffer",
        });
    }

    Ok(picture)
}

fn is_game_picture(
    env: &mut Env,
    candidate: &JObject,
    presentation: &AstatinePresentation,
) -> bool {
    env.with_local_frame(8, |env| -> Result<bool, RenderError> {
        let picture = game_picture(env, presentation)?;

        Ok(env.is_same_object(candidate, &picture)?)
    })
    .unwrap_or(false)
}

fn surface(env: &mut Env, picture: &JObject) -> Result<Surface, RenderError> {
    let framebuffer = framebuffer_handle(env, picture)?;

    if framebuffer == 0 {
        return Err(RenderError::NullHandle {
            handle: "Astatine framebuffer",
        });
    }

    let images = classes()?.call_static_object(
        env,
        &Member::new(NATIVE, "framebufferImages", "(J)[J"),
        &[JValue::Long(framebuffer)],
    )?;
    let [image, view, format, width, height, _levels] = longs(env, images, "framebuffer images")?;

    let format = texture_format(format)?;

    record_into_handle(borrow_commands(env)?);

    Ok(Surface {
        target: ExternalRenderTarget::Vulkan {
            image: VkImage(non_zero(image, "VkImage")?),
            view: VkImageView(non_zero(view, "VkImageView")?),
        },
        extent: [width.max(0) as u32, height.max(0) as u32],
        format,
        layout: ExternalLayout::ShaderReadOnly,
        orientation: Orientation::Flipped,
    })
}

fn framebuffer_handle(env: &mut Env, picture: &JObject) -> Result<i64, RenderError> {
    let classes = classes()?;

    if classes.exists(env, FRAMEBUFFER_HOLDER)? {
        return Ok(call_method(env, picture, &FRAMEBUFFER_HANDLE, &[])?.j()?);
    }

    let name = field_int(env, picture, &presentation()?.framebuffer_object)?;

    Ok(classes
        .call_static(env, &FRAMEBUFFER_BY_NAME, &[JValue::Int(name)])?
        .j()?)
}

fn borrow_commands(env: &mut Env) -> Result<NonNull<c_void>, RenderError> {
    let commands = classes()?
        .call_static(env, &Member::new(NATIVE, "borrowCommands", "()J"), &[])?
        .j()?;

    pointer(commands, "VkCommandBuffer")
}

fn longs<const N: usize>(
    env: &mut Env,
    array: JObject,
    handle: &'static str,
) -> Result<[i64; N], RenderError> {
    if array.is_null() {
        return Err(RenderError::NullHandle { handle });
    }

    let array = env.cast_local::<JLongArray>(array)?;

    if array.len(env)? < N {
        return Err(RenderError::NullHandle { handle });
    }

    let mut values = [0; N];

    array.get_region(env, 0, &mut values)?;

    Ok(values)
}

fn pointer(address: i64, handle: &'static str) -> Result<NonNull<c_void>, RenderError> {
    NonNull::new(address as usize as *mut c_void).ok_or(RenderError::NullHandle { handle })
}

fn texture_format(format: i64) -> Result<TextureFormat, RenderError> {
    const RGBA8_UNORM: i64 = 37;
    const BGRA8_UNORM: i64 = 44;

    match format {
        RGBA8_UNORM => Ok(TextureFormat::Rgba8Unorm),
        BGRA8_UNORM => Ok(TextureFormat::Bgra8Unorm),

        _ => Err(RenderError::UnsupportedVulkanFormat {
            format: format as i32,
        }),
    }
}
