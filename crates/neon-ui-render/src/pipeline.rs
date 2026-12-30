use neon_render::{
    Buffer, BufferDescriptor, BufferUsage, ColorAttachment, CommandEncoder, Device, Error,
    GraphicsApi, ImageCopyTexture, Orientation, RenderPass, RenderPassDescriptor, RenderPipeline,
    RenderPipelineDescriptor, Sampler, ShaderStage, Texture, TextureFormat, TextureUsage,
    TextureView,
    command::TextureDataLayout,
    pipeline::{
        BlendState, ColorTargetState, CullMode, PrimitiveState, PrimitiveTopology, VertexAttribute,
        VertexBufferLayout, VertexFormat, VertexStepMode,
    },
    sampler::{AddressMode, FilterMode, SamplerDescriptor},
    texture::{Extent3d, TextureDescriptor, TextureDimension},
};

use crate::{
    atlas::{ATLAS_SIZE, AtlasKey, GlyphAtlas, RasterJob, snap_position, snap_size},
    blur::{BackdropBlur, BlurConfig},
    glyphs::GlyphStore,
    image::ImageAtlas,
    primitive::{DrawList, Primitive},
    shaders,
};

const INITIAL_PRIMITIVE_CAPACITY: u64 = 1024;
const QUAD_VERTICES: u32 = 4;
const DATA_TEXTURE_WIDTH: u32 = 4096;
const TEXEL_WORDS: usize = 4;
const TEXEL_BYTES: u32 = 16;
const INITIAL_DATA_ROWS: u32 = 1;
const PRIMITIVE_ATTRIBUTES: [VertexAttribute; 16] = [
    attribute(0, VertexFormat::Float32x4, 0),
    attribute(1, VertexFormat::Float32x4, 16),
    attribute(2, VertexFormat::Float32x4, 32),
    attribute(3, VertexFormat::Uint32, 48),
    attribute(4, VertexFormat::Uint32, 52),
    attribute(5, VertexFormat::Uint32, 56),
    attribute(6, VertexFormat::Float32, 60),
    attribute(7, VertexFormat::Uint32, 64),
    attribute(8, VertexFormat::Float32, 68),
    attribute(9, VertexFormat::Uint32, 72),
    attribute(10, VertexFormat::Float32x4, 80),
    attribute(11, VertexFormat::Float32x4, 96),
    attribute(12, VertexFormat::Float32, 76),
    attribute(13, VertexFormat::Uint32, 112),
    attribute(14, VertexFormat::Uint32, 116),
    attribute(15, VertexFormat::Float32x2, 120),
];

const INITIAL_JOB_CAPACITY: u64 = 256;
const ATLAS_FORMAT: TextureFormat = TextureFormat::R8Unorm;
const GLYPH_BOUNDS: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const RASTER_ATTRIBUTES: [VertexAttribute; 3] = [
    attribute(0, VertexFormat::Float32x4, 0),
    attribute(1, VertexFormat::Float32x4, 16),
    attribute(2, VertexFormat::Uint32, 32),
];

struct AtlasTarget {
    _texture: Texture,
    view: TextureView,
    sampler: Sampler,
    pipeline: RenderPipeline,
    jobs: Buffer,
    job_capacity: u64,
    vertical: f32,
}

struct DataTexture {
    label: &'static str,
    texture: Texture,
    view: TextureView,
    rows: u32,
}

pub struct UiRenderer {
    pipeline: RenderPipeline,
    glyph_curves: DataTexture,
    glyph_bands: DataTexture,
    bands: Vec<u32>,
    shapes: Vec<[f32; 4]>,
    atlas: GlyphAtlas,
    target: AtlasTarget,
    images: ImageAtlas,
    blur: BackdropBlur,
    chunks: Vec<(std::ops::Range<u32>, bool)>,
    cached: Vec<Primitive>,
    primitives: Buffer,
    capacity: u64,
    format: TextureFormat,
    count: u32,
    screen: [f32; 4],
}

impl DataTexture {
    fn new(device: &Device, label: &'static str, rows: u32) -> Result<Self, Error> {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some(label),
            size: Extent3d::d2(DATA_TEXTURE_WIDTH, rows),
            mip_levels: 1,
            format: TextureFormat::Rgba32Uint,
            dimension: TextureDimension::D2,
            usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
        })?;
        let view = texture.create_default_view()?;

        let mut data_texture = Self {
            label,
            texture,
            view,
            rows,
        };

        data_texture.write(device, &[])?;

        Ok(data_texture)
    }

    fn write(&mut self, device: &Device, words: &[u32]) -> Result<(), Error> {
        let row_words = DATA_TEXTURE_WIDTH as usize * TEXEL_WORDS;
        let needed_rows = words.len().div_ceil(row_words).max(1) as u32;

        if needed_rows > self.rows {
            *self = Self::new(device, self.label, needed_rows.next_power_of_two())?;
        }

        let mut padded = words.to_vec();

        padded.resize(needed_rows as usize * row_words, 0);

        device.write_texture(
            &ImageCopyTexture::new(&self.texture),
            bytemuck::cast_slice(&padded),
            &TextureDataLayout {
                offset: 0,
                bytes_per_row: DATA_TEXTURE_WIDTH * TEXEL_BYTES,
                rows_per_image: needed_rows,
            },
            Extent3d::d2(DATA_TEXTURE_WIDTH, needed_rows),
        )
    }
}

impl AtlasTarget {
    fn new(device: &Device) -> Result<Self, Error> {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("glyph atlas"),
            size: Extent3d::d2(ATLAS_SIZE, ATLAS_SIZE),
            mip_levels: 1,
            format: ATLAS_FORMAT,
            dimension: TextureDimension::D2,
            usage: TextureUsage::TEXTURE_BINDING | TextureUsage::RENDER_ATTACHMENT,
        })?;
        let view = texture.create_default_view()?;

        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("glyph atlas sampler"),
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            mag_filter: FilterMode::Linear,
            min_filter: FilterMode::Linear,
            ..SamplerDescriptor::default()
        })?;

        let job_capacity = INITIAL_JOB_CAPACITY * size_of::<RasterJob>() as u64;

        Ok(Self {
            _texture: texture,
            view,
            sampler,
            pipeline: build_raster_pipeline(device)?,
            jobs: new_job_buffer(device, job_capacity)?,
            job_capacity,
            vertical: match device.info().api {
                GraphicsApi::Vulkan => Orientation::Upright.vertical(),
                GraphicsApi::OpenGl => Orientation::Flipped.vertical(),
            },
        })
    }
}

impl UiRenderer {
    pub fn new(device: &Device, format: TextureFormat) -> Result<Self, Error> {
        let capacity = INITIAL_PRIMITIVE_CAPACITY * size_of::<Primitive>() as u64;

        Ok(Self {
            pipeline: build_pipeline(device, format)?,
            glyph_curves: DataTexture::new(device, "glyph curves", INITIAL_DATA_ROWS)?,
            glyph_bands: DataTexture::new(device, "glyph bands", INITIAL_DATA_ROWS)?,
            bands: Vec::new(),
            shapes: Vec::new(),
            atlas: GlyphAtlas::default(),
            target: AtlasTarget::new(device)?,
            images: ImageAtlas::new(device)?,
            blur: BackdropBlur::new(device)?,
            chunks: Vec::new(),
            cached: Vec::new(),
            primitives: new_buffer(device, capacity)?,
            capacity,
            format,
            count: 0,
            screen: [0.0; 4],
        })
    }

    pub fn ensure_format(&mut self, device: &Device, format: TextureFormat) -> Result<(), Error> {
        if self.format != format {
            self.pipeline = build_pipeline(device, format)?;
            self.format = format;
        }

        Ok(())
    }

    pub fn upload_glyphs(&mut self, device: &Device, store: &GlyphStore) -> Result<(), Error> {
        if !store.dirty() {
            return Ok(());
        }

        self.glyph_curves
            .write(device, bytemuck::cast_slice(store.curves()))?;

        self.bands.clear();
        self.bands.extend_from_slice(store.bands());
        self.write_bands(device)?;

        store.mark_uploaded();

        Ok(())
    }

    fn shape_base(&self) -> u32 {
        self.bands.len().div_ceil(TEXEL_WORDS) as u32
    }

    fn write_bands(&mut self, device: &Device) -> Result<(), Error> {
        let mut words = self.bands.clone();

        words.resize(self.shape_base() as usize * TEXEL_WORDS, 0);
        words.extend(self.shapes.iter().flatten().map(|value| value.to_bits()));

        self.glyph_bands.write(device, &words)
    }

    pub fn raster_pending(&mut self, device: &Device) -> Result<(), Error> {
        let jobs = self.atlas.take_jobs();

        if jobs.is_empty() {
            return Ok(());
        }

        let bytes = bytemuck::cast_slice::<RasterJob, u8>(&jobs);

        if bytes.len() as u64 > self.target.job_capacity {
            self.target.job_capacity = (bytes.len() as u64).next_power_of_two();
            self.target.jobs = new_job_buffer(device, self.target.job_capacity)?;
        }

        device.write_buffer(&self.target.jobs, 0, bytes)?;

        let push = [
            ATLAS_SIZE as f32,
            ATLAS_SIZE as f32,
            self.target.vertical,
            0.0,
        ];

        let mut encoder = device.create_command_encoder()?;

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("glyph atlas raster"),
            ..RenderPassDescriptor::new(&[ColorAttachment::load_store(&self.target.view)])
        })?;

        pass.set_pipeline(&self.target.pipeline)?;
        pass.set_push_constants(ShaderStage::VERTEX, 0, bytemuck::bytes_of(&push))?;
        pass.bind_texture("glyph_curves", &self.glyph_curves.view)?;
        pass.bind_texture("glyph_bands", &self.glyph_bands.view)?;
        pass.set_vertex_buffer(0, &self.target.jobs, 0)?;
        pass.draw(0..QUAD_VERTICES, 0..jobs.len() as u32)?;

        drop(pass);
        encoder.submit()
    }

    pub fn prepare(
        &mut self,
        device: &Device,
        extent: [u32; 2],
        orientation: Orientation,
        list: &DrawList,
    ) -> Result<(), Error> {
        self.atlas.begin_frame();

        self.count = list.primitives.len() as u32;
        self.screen = [
            extent[0] as f32,
            extent[1] as f32,
            orientation.vertical(),
            list.time,
        ];

        if list.primitives.is_empty() {
            return Ok(());
        }

        if self.shapes != list.shapes {
            self.shapes.clone_from(&list.shapes);
            self.write_bands(device)?;
        }

        self.images.upload(device, &list.images)?;

        let shape_base = self.shape_base() as f32;

        self.cached.clear();
        self.chunks.clear();

        let mut chunk_start = 0u32;
        let mut chunk_blur = false;

        for (index, primitive) in list.primitives.iter().enumerate() {
            let index = index as u32;

            if index > chunk_start && primitive.has_blur_break() {
                self.chunks.push((chunk_start..index, chunk_blur));
                chunk_start = index;
                chunk_blur = false;
            }

            let mut primitive = cache_glyph(&mut self.atlas, primitive).unwrap_or(*primitive);

            if primitive.is_merged() {
                primitive.extra[0] += shape_base;
            }

            if primitive.is_image() {
                match list
                    .images
                    .get(primitive.image_index())
                    .and_then(|image| self.images.slot(image))
                {
                    Some(slot) => primitive.extra = slot,
                    None => primitive.fill = 0,
                }
            }

            if primitive.has_blur() {
                chunk_blur = true;
            }

            self.cached.push(primitive);
        }

        if chunk_start < self.count {
            self.chunks.push((chunk_start..self.count, chunk_blur));
        }

        let bytes = bytemuck::cast_slice::<Primitive, u8>(&self.cached);

        if bytes.len() as u64 > self.capacity {
            self.capacity = (bytes.len() as u64).next_power_of_two();
            self.primitives = new_buffer(device, self.capacity)?;
        }

        device.write_buffer(&self.primitives, 0, bytes)
    }

    pub fn render(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder<'_>,
        target: &TextureView,
        extent: [u32; 2],
        blur: BlurConfig,
    ) -> Result<(), Error> {
        if self.count == 0 {
            return Ok(());
        }

        let chunks = self.chunks.clone();

        for (range, needs_blur) in chunks {
            if needs_blur && blur.enabled && blur.radius > 0.0 {
                self.blur
                    .capture_and_blur(device, encoder, target, extent, blur)?;
            }

            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("neon ui"),
                ..RenderPassDescriptor::new(&[ColorAttachment::load_store(target)])
            })?;

            self.draw_range(&mut pass, range)?;
        }

        Ok(())
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) -> Result<(), Error> {
        if self.count == 0 {
            return Ok(());
        }

        self.draw_range(pass, 0..self.count)
    }

    fn draw_range(
        &self,
        pass: &mut RenderPass<'_>,
        range: std::ops::Range<u32>,
    ) -> Result<(), Error> {
        if range.is_empty() {
            return Ok(());
        }

        let offset = u64::from(range.start) * size_of::<Primitive>() as u64;

        pass.set_pipeline(&self.pipeline)?;
        pass.set_push_constants(
            ShaderStage::VERTEX | ShaderStage::FRAGMENT,
            0,
            bytemuck::bytes_of(&self.screen),
        )?;
        pass.bind_texture("glyph_curves", &self.glyph_curves.view)?;
        pass.bind_texture("glyph_bands", &self.glyph_bands.view)?;
        pass.bind_texture("glyph_atlas", &self.target.view)?;
        pass.bind_sampler("atlas_sampler", &self.target.sampler)?;
        pass.bind_texture("backdrop", self.blur.view())?;
        pass.bind_texture("image_atlas", self.images.view())?;
        pass.set_vertex_buffer(0, &self.primitives, offset)?;
        pass.draw(0..QUAD_VERTICES, 0..range.len() as u32)
    }
}

fn build_pipeline(device: &Device, format: TextureFormat) -> Result<RenderPipeline, Error> {
    let vertex = device.create_shader_module(&shaders::ui::VS_MAIN)?;
    let fragment = device.create_shader_module(if format.is_srgb() {
        &shaders::ui::FS_MAIN_LINEAR
    } else {
        &shaders::ui::FS_MAIN_GAMMA
    })?;

    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("ui"),
        color_targets: &[ColorTargetState::blended(
            format,
            BlendState::PREMULTIPLIED_ALPHA,
        )],
        vertex_buffers: &[VertexBufferLayout {
            array_stride: size_of::<Primitive>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: PRIMITIVE_ATTRIBUTES.to_vec(),
        }],
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleStrip,
            cull_mode: CullMode::None,
            ..PrimitiveState::default()
        },
        ..RenderPipelineDescriptor::new(&vertex, Some(&fragment))
    })
}

fn build_raster_pipeline(device: &Device) -> Result<RenderPipeline, Error> {
    let vertex = device.create_shader_module(&shaders::ui::VS_GLYPH_RASTER)?;
    let fragment = device.create_shader_module(&shaders::ui::FS_GLYPH_RASTER)?;

    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some("glyph atlas raster"),
        color_targets: &[ColorTargetState::new(ATLAS_FORMAT)],
        vertex_buffers: &[VertexBufferLayout {
            array_stride: size_of::<RasterJob>() as u64,
            step_mode: VertexStepMode::Instance,
            attributes: RASTER_ATTRIBUTES.to_vec(),
        }],
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleStrip,
            cull_mode: CullMode::None,
            ..PrimitiveState::default()
        },
        ..RenderPipelineDescriptor::new(&vertex, Some(&fragment))
    })
}

fn cache_glyph(atlas: &mut GlyphAtlas, primitive: &Primitive) -> Option<Primitive> {
    if !primitive.is_glyph() {
        return None;
    }

    let [x, y, width, height] = primitive.rect;

    let key = AtlasKey::new(primitive.band_offset(), [x, y], [width, height])?;
    let slot = atlas.lookup(key, GLYPH_BOUNDS)?;

    Some(primitive.cached_glyph(
        [
            snap_position(x),
            snap_position(y),
            snap_size(width),
            snap_size(height),
        ],
        slot.rect,
        slot.uv,
    ))
}

const fn attribute(shader_location: u32, format: VertexFormat, offset: u64) -> VertexAttribute {
    VertexAttribute {
        format,
        offset,
        shader_location,
    }
}

fn new_buffer(device: &Device, size: u64) -> Result<Buffer, Error> {
    device.create_buffer(&BufferDescriptor {
        label: Some("ui primitives"),
        size,
        usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
    })
}

fn new_job_buffer(device: &Device, size: u64) -> Result<Buffer, Error> {
    device.create_buffer(&BufferDescriptor {
        label: Some("glyph raster jobs"),
        size,
        usage: BufferUsage::VERTEX | BufferUsage::COPY_DST,
    })
}
