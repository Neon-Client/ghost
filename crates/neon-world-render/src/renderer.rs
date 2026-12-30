use bytemuck::{Pod, Zeroable};
use neon_render::{
    Buffer, BufferDescriptor, BufferUsage, Device, Error, Orientation, RenderPass, RenderPipeline,
    RenderPipelineDescriptor, ShaderStage, TextureFormat,
    pipeline::{
        BlendState, ColorTargetState, CullMode, PrimitiveState, PrimitiveTopology, VertexAttribute,
        VertexBufferLayout, VertexFormat,
    },
};

use crate::{
    scene::{Scene, View},
    shaders,
};

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    position: [f32; 3],
    other: [f32; 3],
    color: [f32; 4],
    side: f32,
    width: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Pod, Zeroable)]
struct Push {
    view_projection: [f32; 16],
    vertical: f32,
    padding: f32,
    viewport: [f32; 2],
}

pub struct WorldRenderer {
    pipeline: RenderPipeline,
    vertices: Buffer,
    capacity: u64,
    count: u32,
    push: Push,
}

impl WorldRenderer {
    pub fn new(device: &Device, format: TextureFormat) -> Result<Self, Error> {
        let capacity = 1024 * size_of::<Vertex>() as u64;

        Ok(Self {
            pipeline: build_pipeline(device, format)?,
            vertices: vertex_buffer(device, capacity)?,
            capacity,
            count: 0,
            push: Push::default(),
        })
    }

    pub fn prepare(
        &mut self,
        device: &Device,
        view: &View,
        orientation: Orientation,
        extent: [u32; 2],
        scene: &Scene,
    ) -> Result<(), Error> {
        let relative =
            |point: [f64; 3]| std::array::from_fn(|axis| (point[axis] - view.origin[axis]) as f32);
        let fills = scene.triangles.iter().flat_map(|triangle| {
            triangle.corners.map(|corner| Vertex {
                position: relative(corner),
                other: relative(corner),
                color: triangle.color.0,
                side: 0.0,
                width: 0.0,
            })
        });
        let strokes = scene.lines.iter().flat_map(|line| {
            let [from, to] = line.ends.map(relative);
            let end = |position, other, side| Vertex {
                position,
                other,
                color: line.color.0,
                side,
                width: line.width,
            };

            [
                end(from, to, -1.0),
                end(from, to, 1.0),
                end(to, from, -1.0),
                end(from, to, -1.0),
                end(to, from, -1.0),
                end(to, from, 1.0),
            ]
        });

        let vertices: Vec<Vertex> = fills.chain(strokes).collect();

        self.count = vertices.len() as u32;
        self.push = Push {
            view_projection: view.view_projection,
            vertical: orientation.vertical(),
            padding: 0.0,
            viewport: extent.map(|size| size as f32),
        };

        if vertices.is_empty() {
            return Ok(());
        }

        let bytes = bytemuck::cast_slice::<Vertex, u8>(&vertices);

        if bytes.len() as u64 > self.capacity {
            self.capacity = (bytes.len() as u64).next_power_of_two();
            self.vertices = vertex_buffer(device, self.capacity)?;
        }

        device.write_buffer(&self.vertices, 0, bytes)
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) -> Result<(), Error> {
        if self.count == 0 {
            return Ok(());
        }

        pass.set_pipeline(&self.pipeline)?;
        pass.set_push_constants(ShaderStage::VERTEX, 0, bytemuck::bytes_of(&self.push))?;
        pass.set_vertex_buffer(0, &self.vertices, 0)?;
        pass.draw(0..self.count, 0..1)
    }
}

fn build_pipeline(device: &Device, format: TextureFormat) -> Result<RenderPipeline, Error> {
    let vertex = device.create_shader_module(&shaders::lines::VS_MAIN)?;
    let fragment = device.create_shader_module(&shaders::lines::FS_MAIN)?;

    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("world lines"),
        color_targets: &[ColorTargetState::blended(
            format,
            BlendState::PREMULTIPLIED_ALPHA,
        )],
        vertex_buffers: &[VertexBufferLayout {
            array_stride: size_of::<Vertex>() as u64,
            attributes: vec![
                VertexAttribute {
                    format: VertexFormat::Float32x3,
                    offset: 0,
                    shader_location: 0,
                },
                VertexAttribute {
                    format: VertexFormat::Float32x3,
                    offset: 12,
                    shader_location: 1,
                },
                VertexAttribute {
                    format: VertexFormat::Float32x4,
                    offset: 24,
                    shader_location: 2,
                },
                VertexAttribute {
                    format: VertexFormat::Float32,
                    offset: 40,
                    shader_location: 3,
                },
                VertexAttribute {
                    format: VertexFormat::Float32,
                    offset: 44,
                    shader_location: 4,
                },
            ],
            ..VertexBufferLayout::default()
        }],
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: CullMode::None,
            ..PrimitiveState::default()
        },
        ..RenderPipelineDescriptor::new(&vertex, Some(&fragment))
    })
}

fn vertex_buffer(device: &Device, size: u64) -> Result<Buffer, Error> {
    device.create_buffer(&BufferDescriptor {
        label: Some("world vertices"),
        size,
        usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
    })
}
