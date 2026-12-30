pub mod backend;
pub mod buffer;
pub mod command;
pub mod device;
pub mod error;
pub mod external;
pub mod memory;
pub mod orientation;
pub mod pipeline;
pub mod query;
pub mod sampler;
pub mod shader;
pub mod texture;
pub mod util;

mod dynamic;

pub use backend::Backend;
pub use buffer::{BufferDescriptor, BufferUsage, MapMode};
pub use device::{DeviceDescriptor, DeviceInfo, GraphicsApi};
pub use dynamic::{
    BackendMismatch, Buffer, BufferSlice, ColorAttachment, CommandEncoder, Device, Error,
    ImageCopyTexture, RenderPass, RenderPassDescriptor, RenderPipeline, RenderPipelineDescriptor,
    Sampler, ShaderModule, Texture, TextureView, TimestampQueryPool, TimestampWrites,
};
pub use memory::{ByteWriter, IndexFormat};
pub use orientation::Orientation;
pub use shader::{ShaderModuleDescriptor, ShaderStage};
pub use texture::{TextureFormat, TextureUsage};

pub mod hal {
    pub use crate::{
        backend::BindingResource,
        buffer::{Buffer, BufferSlice, MappedRange},
        command::{CommandEncoder, ComputePass, RenderPass},
        device::Device,
        error::Error,
        pipeline::{ComputePipeline, RenderPipeline},
        query::TimestampQueryPool,
        sampler::Sampler,
        shader::ShaderModule,
        texture::{Texture, TextureView},
    };
}

#[macro_export]
macro_rules! include_shader {
    ($name:literal) => {
        include!(concat!(env!("OUT_DIR"), "/", $name, ".rs"));
    };
}

#[macro_export]
macro_rules! include_shaders {
    () => {
        mod shaders {
            include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
        }
    };
    ($vis:vis) => {
        $vis mod shaders {
            include!(concat!(env!("OUT_DIR"), "/shaders.rs"));
        }
    };
}
