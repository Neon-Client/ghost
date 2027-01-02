use jni::{Env, objects::JObject};
use neon_jvm::{Invocation, Member, Outcome, Value, call_method};
use neon_render::{
    Device, DeviceDescriptor, Orientation,
    external::{
        ExternalContext, ExternalLayout, ExternalRenderTarget, VkDevice, VkImage, VkImageView,
        VkInstance, VkPhysicalDevice, VkQueue, VulkanContext,
    },
};
use neon_render_vulkan::VulkanBackend;
use neon_sdk::hook_member;

use crate::render::{
    self, RenderError,
    gpu::Surface,
    platform::{
        modern::{device_backend, long, mappings, view_extent},
        vulkan::{borrowed_submission, get_instance_proc_addr, non_zero, pointer, record_into},
    },
};

pub(super) fn install(env: &mut Env) -> Result<(), RenderError> {
    hook_member(env, &mappings()?.vulkan_blit, |env, invocation| {
        on_vulkan_blit(env, invocation);

        Ok(Outcome::Proceed)
    })?;

    Ok(())
}

fn on_vulkan_blit<'local>(env: &mut Env<'local>, invocation: &Invocation<'local>) {
    let [Value::Object(encoder), Value::Object(view)] = invocation.arguments() else {
        return;
    };

    let _ = render::draw_overlay(env, |env| surface(env, encoder, view));
}

pub(super) fn surface(
    env: &mut Env,
    encoder: &JObject,
    view: &JObject,
) -> Result<Surface, RenderError> {
    env.with_local_frame(8, |env| {
        let mappings = mappings()?;
        let commands = object(env, encoder, &mappings.vulkan_command_buffer)?;

        record_into(env, &commands)?;

        let texture = object(env, view, &mappings.vulkan_view_texture)?;
        let image = long(env, &texture, &mappings.vulkan_image)?;
        let image_view = long(env, view, &mappings.vulkan_view_handle)?;
        Ok(Surface {
            format: crate::render::gpu::FORMAT,
            extent: view_extent(env, view)?,
            target: ExternalRenderTarget::Vulkan {
                image: VkImage(non_zero(image, "VkImage")?),
                view: VkImageView(non_zero(image_view, "VkImageView")?),
            },
            layout: ExternalLayout::General,
            orientation: Orientation::Flipped,
        })
    })
}

pub(in crate::render::platform) fn create_device(env: &mut Env) -> Result<Device, RenderError> {
    env.with_local_frame(16, |env| {
        let mappings = mappings()?;
        let device = device_backend(env)?;

        let instance = object(env, &device, &mappings.vulkan_instance)?;
        let instance = object(env, &instance, &mappings.vulkan_instance_handle)?;
        let logical = object(env, &device, &mappings.vulkan_logical_device)?;
        let physical = object(
            env,
            &logical,
            &Member::new(
                "org.lwjgl.vulkan.VkDevice",
                "getPhysicalDevice",
                "()Lorg/lwjgl/vulkan/VkPhysicalDevice;",
            ),
        )?;
        let queue = object(env, &device, &mappings.vulkan_graphics_queue)?;
        let queue_family_index =
            call_method(env, &queue, &mappings.vulkan_queue_family, &[])?.i()?;
        let queue = object(env, &queue, &mappings.vulkan_queue_handle)?;

        let context = VulkanContext {
            instance: VkInstance(pointer(env, &instance, "VkInstance")?),
            physical_device: VkPhysicalDevice(pointer(env, &physical, "VkPhysicalDevice")?),
            device: VkDevice(pointer(env, &logical, "VkDevice")?),
            queue: VkQueue(pointer(env, &queue, "VkQueue")?),
            queue_family_index: queue_family_index.max(0) as u32,
            get_instance_proc_addr: get_instance_proc_addr(env)?,
            submission: borrowed_submission(),
        };

        Ok(Device::new::<VulkanBackend>(
            ExternalContext::Vulkan(context),
            &DeviceDescriptor {
                label: None,
                debug: false,
            },
        )?)
    })
}

fn object<'local>(
    env: &mut Env<'local>,
    receiver: &JObject,
    member: &Member,
) -> Result<JObject<'local>, RenderError> {
    Ok(call_method(env, receiver, member, &[])?.l()?)
}
