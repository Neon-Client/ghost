use neon_jvm::Member;
use neon_sdk::{GameVersion, backend};

use crate::render::RenderError;

const BLAZE3D: Mappings = Mappings {
    get_device: Member::new(
        "com.mojang.blaze3d.systems.RenderSystem",
        "getDevice",
        "()Lcom/mojang/blaze3d/systems/GpuDevice;",
    ),
    device_backend: Member::new(
        "com.mojang.blaze3d.systems.GpuDevice",
        "backend",
        "Lcom/mojang/blaze3d/systems/GpuDeviceBackend;",
    ),
    color_texture_view: Member::new(
        "com.mojang.blaze3d.pipeline.RenderTarget",
        "getColorTextureView",
        "()Lcom/mojang/blaze3d/textures/GpuTextureView;",
    ),
    view_width: Member::new(
        "com.mojang.blaze3d.textures.GpuTextureView",
        "getWidth",
        "(I)I",
    ),
    view_height: Member::new(
        "com.mojang.blaze3d.textures.GpuTextureView",
        "getHeight",
        "(I)I",
    ),
    gl_proc_address: Member::new(
        "org.lwjgl.glfw.GLFW",
        "glfwGetProcAddress",
        "(Ljava/lang/CharSequence;)J",
    ),
    gl_present: Member::new("com.mojang.blaze3d.opengl.GlSurface", "present", "()V"),
    gl_surface_width: Member::new("com.mojang.blaze3d.opengl.GlSurface", "swapchainWidth", "I"),
    gl_surface_height: Member::new(
        "com.mojang.blaze3d.opengl.GlSurface",
        "swapchainHeight",
        "I",
    ),
    gl_view_texture: Member::new(
        "com.mojang.blaze3d.opengl.GlTextureView",
        "texture",
        "()Lcom/mojang/blaze3d/opengl/GlTexture;",
    ),
    gl_texture_id: Member::new("com.mojang.blaze3d.opengl.GlTexture", "glId", "()I"),
    vulkan_blit: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanGpuSurface",
        "blitFromTexture",
        "(Lcom/mojang/blaze3d/systems/CommandEncoderBackend;Lcom/mojang/blaze3d/textures/GpuTextureView;)V",
    ),
    vulkan_command_buffer: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanCommandEncoder",
        "commandBuffer",
        "()Lorg/lwjgl/vulkan/VkCommandBuffer;",
    ),
    vulkan_view_texture: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanGpuTextureView",
        "texture",
        "()Lcom/mojang/blaze3d/vulkan/VulkanGpuTexture;",
    ),
    vulkan_view_handle: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanGpuTextureView",
        "vkImageView",
        "()J",
    ),
    vulkan_image: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanGpuTexture",
        "vkImage",
        "()J",
    ),
    vulkan_instance: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanDevice",
        "instance",
        "()Lcom/mojang/blaze3d/vulkan/VulkanInstance;",
    ),
    vulkan_logical_device: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanDevice",
        "vkDevice",
        "()Lorg/lwjgl/vulkan/VkDevice;",
    ),
    vulkan_graphics_queue: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanDevice",
        "graphicsQueue",
        "()Lcom/mojang/blaze3d/vulkan/VulkanQueue;",
    ),
    vulkan_instance_handle: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanInstance",
        "vkInstance",
        "()Lorg/lwjgl/vulkan/VkInstance;",
    ),
    vulkan_queue_family: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanQueue",
        "queueFamilyIndex",
        "()I",
    ),
    vulkan_queue_handle: Member::new(
        "com.mojang.blaze3d.vulkan.VulkanQueue",
        "vkQueue",
        "()Lorg/lwjgl/vulkan/VkQueue;",
    ),
};

const RENDERPEARL: Mappings = Mappings {
    get_device: Member::new(
        "com.mojang.blaze3d.systems.RenderSystem",
        "getDevice",
        "()Lcom/mojang/renderpearl/api/device/GpuDevice;",
    ),
    device_backend: Member::new(
        "com.mojang.renderpearl.frontend.FrontendGpuDevice",
        "backend",
        "Lcom/mojang/renderpearl/backend/api/GpuDeviceBackend;",
    ),
    color_texture_view: Member::new(
        "com.mojang.blaze3d.pipeline.RenderTarget",
        "getColorTextureView",
        "()Lcom/mojang/renderpearl/api/textures/GpuTextureView;",
    ),
    view_width: Member::new(
        "com.mojang.renderpearl.api.textures.GpuTextureView",
        "getWidth",
        "(I)I",
    ),
    view_height: Member::new(
        "com.mojang.renderpearl.api.textures.GpuTextureView",
        "getHeight",
        "(I)I",
    ),
    gl_proc_address: Member::new(
        "org.lwjgl.sdl.SDLVideo",
        "SDL_GL_GetProcAddress",
        "(Ljava/lang/CharSequence;)J",
    ),
    gl_present: Member::new(
        "com.mojang.renderpearl.backend.opengl.GlSurface",
        "present",
        "()V",
    ),
    gl_surface_width: Member::new(
        "com.mojang.renderpearl.backend.opengl.GlSurface",
        "swapchainWidth",
        "I",
    ),
    gl_surface_height: Member::new(
        "com.mojang.renderpearl.backend.opengl.GlSurface",
        "swapchainHeight",
        "I",
    ),
    gl_view_texture: Member::new(
        "com.mojang.renderpearl.backend.opengl.GlTextureView",
        "texture",
        "()Lcom/mojang/renderpearl/backend/opengl/GlTexture;",
    ),
    gl_texture_id: Member::new(
        "com.mojang.renderpearl.backend.opengl.GlTexture",
        "glId",
        "()I",
    ),
    vulkan_blit: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanGpuSurface",
        "blitFromTexture",
        "(Lcom/mojang/renderpearl/backend/api/CommandEncoderBackend;Lcom/mojang/renderpearl/api/textures/GpuTextureView;)V",
    ),
    vulkan_command_buffer: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanCommandEncoder",
        "commandBuffer",
        "()Lorg/lwjgl/vulkan/VkCommandBuffer;",
    ),
    vulkan_view_texture: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanGpuTextureView",
        "texture",
        "()Lcom/mojang/renderpearl/backend/vulkan/VulkanGpuTexture;",
    ),
    vulkan_view_handle: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanGpuTextureView",
        "vkImageView",
        "()J",
    ),
    vulkan_image: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanGpuTexture",
        "vkImage",
        "()J",
    ),
    vulkan_instance: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanDevice",
        "instance",
        "()Lcom/mojang/renderpearl/backend/vulkan/VulkanInstance;",
    ),
    vulkan_logical_device: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanDevice",
        "vkDevice",
        "()Lorg/lwjgl/vulkan/VkDevice;",
    ),
    vulkan_graphics_queue: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanDevice",
        "graphicsQueue",
        "()Lcom/mojang/renderpearl/backend/vulkan/VulkanQueue;",
    ),
    vulkan_instance_handle: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanInstance",
        "vkInstance",
        "()Lorg/lwjgl/vulkan/VkInstance;",
    ),
    vulkan_queue_family: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanQueue",
        "queueFamilyIndex",
        "()I",
    ),
    vulkan_queue_handle: Member::new(
        "com.mojang.renderpearl.backend.vulkan.VulkanQueue",
        "vkQueue",
        "()Lorg/lwjgl/vulkan/VkQueue;",
    ),
};

pub(super) struct Mappings {
    pub(super) get_device: Member,
    pub(super) device_backend: Member,
    pub(super) color_texture_view: Member,
    pub(super) view_width: Member,
    pub(super) view_height: Member,
    pub(super) gl_proc_address: Member,
    pub(super) gl_present: Member,
    pub(super) gl_surface_width: Member,
    pub(super) gl_surface_height: Member,
    pub(super) gl_view_texture: Member,
    pub(super) gl_texture_id: Member,
    pub(super) vulkan_blit: Member,
    pub(super) vulkan_command_buffer: Member,
    pub(super) vulkan_view_texture: Member,
    pub(super) vulkan_view_handle: Member,
    pub(super) vulkan_image: Member,
    pub(super) vulkan_instance: Member,
    pub(super) vulkan_logical_device: Member,
    pub(super) vulkan_graphics_queue: Member,
    pub(super) vulkan_instance_handle: Member,
    pub(super) vulkan_queue_family: Member,
    pub(super) vulkan_queue_handle: Member,
}

pub(super) fn mappings() -> Result<&'static Mappings, RenderError> {
    Ok(match backend()?.info().version {
        GameVersion::V26_2 => &BLAZE3D,
        _ => &RENDERPEARL,
    })
}
