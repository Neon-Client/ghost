use jni::{
    Env, JValue,
    objects::{JObject, JObjectArray},
};
use neon_jvm::{Member, field_int, field_long, field_object};
use neon_render::{
    Device, DeviceDescriptor, Orientation,
    external::{
        ExternalContext, ExternalLayout, ExternalRenderTarget, VkDevice, VkImage, VkImageView,
        VkInstance, VkPhysicalDevice, VkQueue, VulkanContext,
    },
};
use neon_render_vulkan::VulkanBackend;

use crate::render::{
    RenderError,
    gpu::Surface,
    platform::{
        legacy::classes,
        vulkan::{borrowed_submission, get_instance_proc_addr, non_zero, pointer, record_into},
    },
};

const VK: &str = "org.polyfrost.polydium.vulkan.vk.Vk";
const GL_STATE: &str = "org.polyfrost.polydium.vulkan.gl.GlState";
const GL_TEXTURE: &str = "org.polyfrost.polydium.vulkan.gl.GlTexture";
const GL_TEXTURES: &str = "org.polyfrost.polydium.vulkan.gl.GlTextures";
const PASSES: &str = "org.polyfrost.polydium.vulkan.gl.Passes";

pub(super) fn screen(env: &mut Env) -> Result<Surface, RenderError> {
    framebuffer(env, "defaultFramebuffer")
}

pub(super) fn bound_framebuffer(env: &mut Env) -> Result<Surface, RenderError> {
    framebuffer(env, "drawFramebuffer")
}

pub(super) fn mask_surface(env: &mut Env) -> Result<Option<Surface>, RenderError> {
    let Some((name, _)) = neon_sdk::take_legacy_mask_texture() else {
        return Ok(None);
    };

    env.with_local_frame(8, |env| {
        let texture = classes()?.call_static_object(
            env,
            &Member::new(
                GL_TEXTURES,
                "get",
                "(I)Lorg/polyfrost/polydium/vulkan/gl/GlTexture;",
            ),
            &[JValue::Int(name as i32)],
        )?;

        surface(env, &texture).map(Some)
    })
}

pub(in crate::render::platform) fn create_device(env: &mut Env) -> Result<Device, RenderError> {
    env.with_local_frame(16, |env| {
        let instance = static_object(env, VK, "instance", "Lorg/lwjgl/vulkan/VkInstance;")?;
        let physical_device = static_object(
            env,
            VK,
            "physicalDevice",
            "Lorg/lwjgl/vulkan/VkPhysicalDevice;",
        )?;
        let device = static_object(env, VK, "device", "Lorg/lwjgl/vulkan/VkDevice;")?;
        let queue = static_object(env, VK, "queue", "Lorg/lwjgl/vulkan/VkQueue;")?;
        let queue_family_index = classes()?
            .static_field(env, &Member::new(VK, "queueFamily", "I"))?
            .i()?;

        let context = VulkanContext {
            instance: VkInstance(pointer(env, &instance, "VkInstance")?),
            physical_device: VkPhysicalDevice(pointer(env, &physical_device, "VkPhysicalDevice")?),
            device: VkDevice(pointer(env, &device, "VkDevice")?),
            queue: VkQueue(pointer(env, &queue, "VkQueue")?),
            queue_family_index: queue_family_index.max(0) as u32,
            get_instance_proc_addr: get_instance_proc_addr(env)?,
            submission: borrowed_submission(),
        };

        Ok(Device::new::<VulkanBackend>(
            ExternalContext::Vulkan(context),
            &DeviceDescriptor::default(),
        )?)
    })
}

pub(super) fn wait_idle(env: &mut Env) -> Result<(), RenderError> {
    classes()?.call_static(
        env,
        &Member::new("org.polyfrost.polydium.vulkan.vk.Frames", "waitIdle", "()V"),
        &[],
    )?;

    Ok(())
}

fn framebuffer(env: &mut Env, field: &'static str) -> Result<Surface, RenderError> {
    env.with_local_frame(8, |env| {
        let framebuffer = static_object(
            env,
            GL_STATE,
            field,
            "Lorg/polyfrost/polydium/vulkan/gl/GlFramebuffer;",
        )?;
        let attachments = field_object(
            env,
            &framebuffer,
            &Member::new(
                "org.polyfrost.polydium.vulkan.gl.GlFramebuffer",
                "color",
                "[Lorg/polyfrost/polydium/vulkan/gl/GlTexture;",
            ),
        )?;
        let texture = env
            .cast_local::<JObjectArray>(attachments)?
            .get_element(env, 0)?;

        surface(env, &texture)
    })
}

fn surface(env: &mut Env, texture: &JObject) -> Result<Surface, RenderError> {
    const RGBA8_UNORM: i32 = 37;

    if texture.is_null() {
        return Err(RenderError::NullHandle {
            handle: "GlTexture",
        });
    }

    let format = field_int(env, texture, &Member::new(GL_TEXTURE, "vkFormat", "I"))?;

    if format != RGBA8_UNORM {
        return Err(RenderError::UnsupportedVulkanFormat { format });
    }

    let image = field_long(env, texture, &Member::new(GL_TEXTURE, "image", "J"))?;
    let width = field_int(env, texture, &Member::new(GL_TEXTURE, "width", "I"))?;
    let height = field_int(env, texture, &Member::new(GL_TEXTURE, "height", "I"))?;
    let view = classes()?
        .call_static(
            env,
            &Member::new(
                GL_TEXTURES,
                "attachmentView",
                "(Lorg/polyfrost/polydium/vulkan/gl/GlTexture;II)J",
            ),
            &[JValue::Object(texture), JValue::Int(0), JValue::Int(0)],
        )?
        .j()?;

    begin_recording(env, texture)?;

    Ok(Surface {
        format: crate::render::gpu::FORMAT,
        target: ExternalRenderTarget::Vulkan {
            image: VkImage(non_zero(image, "VkImage")?),
            view: VkImageView(non_zero(view, "VkImageView")?),
        },
        extent: [width.max(0) as u32, height.max(0) as u32],
        layout: ExternalLayout::General,
        orientation: Orientation::Flipped,
    })
}

fn begin_recording(env: &mut Env, texture: &JObject) -> Result<(), RenderError> {
    let classes = classes()?;

    classes.call_static(
        env,
        &Member::new(
            PASSES,
            "flushClear",
            "(Lorg/polyfrost/polydium/vulkan/gl/GlTexture;)V",
        ),
        &[JValue::Object(texture)],
    )?;

    let commands = classes.call_static_object(
        env,
        &Member::new(
            PASSES,
            "transfer",
            "(Lorg/polyfrost/polydium/vulkan/gl/GlTexture;)Lorg/lwjgl/vulkan/VkCommandBuffer;",
        ),
        &[JValue::Object(texture)],
    )?;

    record_into(env, &commands)?;
    classes.call_static(env, &Member::new(GL_STATE, "invalidate", "()V"), &[])?;

    Ok(())
}

fn static_object<'local>(
    env: &mut Env<'local>,
    class: &'static str,
    name: &'static str,
    descriptor: &'static str,
) -> Result<JObject<'local>, RenderError> {
    let member = Member::new(class, name, descriptor);

    Ok(classes()?.static_field(env, &member)?.l()?)
}
