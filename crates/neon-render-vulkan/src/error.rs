use ash::vk;
use neon_render::device::GraphicsApi;
use thiserror::Error as ThisError;

#[derive(Debug, ThisError)]
pub enum VulkanError {
    #[error("the handle belongs to another graphics API")]
    ForeignHandle,

    #[error("{call} failed with {result:?}")]
    Call {
        call: &'static str,
        result: vk::Result,
    },

    #[error("memory allocation failed")]
    Allocation(#[from] gpu_allocator::AllocationError),

    #[error("device supports Vulkan {found_major}.{found_minor}; 1.2 is required")]
    ApiVersion { found_major: u32, found_minor: u32 },

    #[error("device command {name} is unavailable; enable {requirement} on the host device")]
    MissingCommand {
        name: &'static str,
        requirement: &'static str,
    },

    #[error("queue family {index} does not exist ({count} families)")]
    QueueFamily { index: u32, count: usize },

    #[error("a {api:?} context was given to the Vulkan backend")]
    ContextApi { api: GraphicsApi },

    #[error("a {api:?} external handle was given to the Vulkan backend")]
    HandleApi { api: GraphicsApi },

    #[error("the host supplied a D3D12 fence as a Vulkan sync point")]
    SyncPointApi,

    #[error("the host supplied a D3D12 command list to a Vulkan device")]
    CommandBufferApi,

    #[error("a command encoder is already recording on this device")]
    EncoderAlreadyOpen,

    #[error("entry point {name:?} contains a NUL byte")]
    EntryPointName { name: String },

    #[error("label {label:?} contains a NUL byte")]
    LabelName { label: String },

    #[error("buffer memory is not host visible")]
    NotHostVisible,

    #[error("texture data of {required} bytes exceeds the {available} bytes supplied")]
    TextureDataTooShort { required: usize, available: usize },
}

pub(crate) trait Check<T> {
    fn check(self, call: &'static str) -> Result<T, VulkanError>;
}

impl<T> Check<T> for Result<T, vk::Result> {
    fn check(self, call: &'static str) -> Result<T, VulkanError> {
        self.map_err(|result| VulkanError::Call { call, result })
    }
}
