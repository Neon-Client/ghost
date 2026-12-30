use std::{
    ffi::{CStr, c_char, c_void},
    fmt,
    num::NonZeroU64,
    ptr::NonNull,
};

use crate::{
    device::GraphicsApi,
    texture::{Extent3d, TextureDimension, TextureFormat, TextureUsage},
};

pub type VkVoidFunction = unsafe extern "system" fn();

pub type PfnGetInstanceProcAddr =
    unsafe extern "system" fn(instance: *mut c_void, name: *const c_char) -> Option<VkVoidFunction>;

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum SyncPoint {
    VkSemaphore(VkSemaphore),
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum CommandBufferHandle {
    Vulkan(VkCommandBuffer),
}

pub type SyncSource = Box<dyn FnMut() -> Option<SyncPoint>>;

pub enum Submission {
    Owned {
        wait: Option<SyncSource>,
        signal: Option<SyncSource>,
    },
    HostSubmits(Box<dyn FnMut(CommandBufferHandle)>),
    Borrowed(Box<dyn FnMut() -> CommandBufferHandle>),
}

#[derive(Debug)]
pub struct VulkanContext {
    pub instance: VkInstance,
    pub physical_device: VkPhysicalDevice,
    pub device: VkDevice,
    pub queue: VkQueue,
    pub queue_family_index: u32,
    pub get_instance_proc_addr: PfnGetInstanceProcAddr,
    pub submission: Submission,
}

pub type GlLoader = Box<dyn FnMut(&CStr) -> *const c_void>;

pub struct OpenGlContext {
    pub loader: GlLoader,
}

#[derive(Debug)]
pub enum ExternalContext {
    Vulkan(VulkanContext),
    OpenGl(OpenGlContext),
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum ExternalLayout {
    #[default]
    Undefined,
    General,
    TransferSrc,
    TransferDst,
    ColorAttachment,
    ShaderReadOnly,
    Present,
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ExternalTexture {
    Vulkan {
        image: VkImage,
        view: Option<VkImageView>,
    },
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum ExternalRenderTarget {
    Vulkan { image: VkImage, view: VkImageView },
    OpenGl { framebuffer: u32 },
    OpenGlTexture { texture: u32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExternalTextureDescriptor<'a> {
    pub label: Option<&'a str>,
    pub handle: ExternalTexture,
    pub size: Extent3d,
    pub mip_levels: u32,
    pub format: TextureFormat,
    pub dimension: TextureDimension,
    pub usage: TextureUsage,
    pub layout: ExternalLayout,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExternalRenderTargetDescriptor<'a> {
    pub label: Option<&'a str>,
    pub handle: ExternalRenderTarget,
    pub width: u32,
    pub height: u32,
    pub format: TextureFormat,
    pub initial_layout: ExternalLayout,
    pub render_layout: ExternalLayout,
    pub final_layout: ExternalLayout,
}

macro_rules! pointer_handles {
    ($($name:ident),* $(,)?) => {
        $(
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
            #[repr(transparent)]
            pub struct $name(pub NonNull<c_void>);
        )*
    };
}

macro_rules! u64_handles {
    ($($name:ident),* $(,)?) => {
        $(
            #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
            #[repr(transparent)]
            pub struct $name(pub NonZeroU64);
        )*
    };
}

pointer_handles!(
    VkInstance,
    VkPhysicalDevice,
    VkDevice,
    VkQueue,
    VkCommandBuffer,
);

u64_handles!(VkImage, VkImageView, VkSemaphore);

impl fmt::Debug for Submission {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Owned { wait, signal } => formatter
                .debug_struct("Owned")
                .field("wait", &wait.is_some())
                .field("signal", &signal.is_some())
                .finish(),
            Self::HostSubmits(_) => formatter.write_str("HostSubmits"),
            Self::Borrowed(_) => formatter.write_str("Borrowed"),
        }
    }
}

impl fmt::Debug for OpenGlContext {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("OpenGlContext")
    }
}

impl ExternalContext {
    pub fn api(&self) -> GraphicsApi {
        match self {
            Self::Vulkan(_) => GraphicsApi::Vulkan,
            Self::OpenGl(_) => GraphicsApi::OpenGl,
        }
    }
}

impl ExternalTexture {
    pub fn api(&self) -> GraphicsApi {
        match self {
            Self::Vulkan { .. } => GraphicsApi::Vulkan,
        }
    }
}

impl ExternalRenderTarget {
    pub fn api(&self) -> GraphicsApi {
        match self {
            Self::Vulkan { .. } => GraphicsApi::Vulkan,
            Self::OpenGl { .. } | Self::OpenGlTexture { .. } => GraphicsApi::OpenGl,
        }
    }
}

impl ExternalTextureDescriptor<'_> {
    pub const fn new(handle: ExternalTexture, size: Extent3d, format: TextureFormat) -> Self {
        Self {
            label: None,
            handle,
            size,
            mip_levels: 1,
            format,
            dimension: TextureDimension::D2,
            usage: TextureUsage::TEXTURE_BINDING,
            layout: ExternalLayout::ShaderReadOnly,
        }
    }
}

impl ExternalRenderTargetDescriptor<'_> {
    pub const fn new(
        handle: ExternalRenderTarget,
        width: u32,
        height: u32,
        format: TextureFormat,
    ) -> Self {
        Self {
            label: None,
            handle,
            width,
            height,
            format,
            initial_layout: ExternalLayout::Undefined,
            render_layout: ExternalLayout::ColorAttachment,
            final_layout: ExternalLayout::Present,
        }
    }
}
