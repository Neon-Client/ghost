use bytemuck::{Pod, Zeroable};
use neon_render::{
    ColorAttachment, CommandEncoder, Device, Error, GraphicsApi, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, Sampler, ShaderModule, ShaderStage, Texture,
    TextureFormat, TextureUsage, TextureView,
    pipeline::{BlendState, ColorTargetState, CullMode, PrimitiveState, PrimitiveTopology},
    sampler::{AddressMode, FilterMode, SamplerDescriptor},
    texture::{Extent3d, TextureDescriptor},
};

use crate::shaders;

const MAX_BLOOM_LEVELS: usize = 6;
const TILE_SIZE: u32 = 32;
const TILE_VERTICES: u32 = 6;
const FULLSCREEN_VERTICES: u32 = 3;
const SEED_MARGIN: f32 = 2.0;
const TRANSPARENT: [f32; 4] = [0.0; 4];
const MASK_FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;
const BLOOM_FORMAT: TextureFormat = TextureFormat::Rgba16Float;
const JFA_FORMAT: TextureFormat = TextureFormat::Rg16Unorm;
const COVERAGE_FORMAT: TextureFormat = TextureFormat::R8Unorm;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HighlightConfig {
    pub outline: bool,
    pub outline_width: f32,
    pub glow: bool,
    pub glow_width: f32,
    pub glow_iterations: u32,
    pub glow_offset: f32,
    pub glow_cutout: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct TilePush {
    tile_uv: [f32; 2],
    grid: [i32; 2],
    cull_radius: i32,
    vertical: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct JfaPush {
    tiles: TilePush,
    resolution: [f32; 2],
    jump_distance: f32,
    outline_width: f32,
    axis: [i32; 2],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GlowPush {
    tiles: TilePush,
    texel: [f32; 2],
    inv_resolution: [f32; 2],
    scatter: f32,
    core_intensity: f32,
    bloom_intensity: f32,
    cutout: f32,
}

#[derive(Clone, Copy)]
struct Tiles {
    grid: [u32; 2],
    tile_uv: [f32; 2],
    vertical: f32,
}

#[derive(Clone, Copy)]
struct Culling<'a> {
    tiles: Tiles,
    coverage: &'a TextureView,
    radius: i32,
}

#[derive(Clone, Copy)]
enum SeedField {
    Ping,
    Pong,
}

struct Target {
    texture: Texture,
    view: TextureView,
    extent: [u32; 2],
}

struct SeedPass<'a> {
    pipeline: &'a RenderPipeline,
    source: Option<&'a TextureView>,
    mask: Option<&'a TextureView>,
    dest: &'a TextureView,
    jump_distance: f32,
    width: f32,
    label: &'a str,
}

struct ShapePass<'a> {
    field: Option<SeedField>,
    dest: Option<&'a Target>,
    jump: &'a RenderPipeline,
    thin: &'a RenderPipeline,
    width: f32,
}

struct BloomPass<'a> {
    pipeline: &'a RenderPipeline,
    source: &'a TextureView,
    detail: Option<&'a TextureView>,
    mask: Option<&'a TextureView>,
    dest: &'a TextureView,
    preserve_dest: bool,
    push: GlowPush,
    label: &'a str,
}

pub struct HighlightRenderer {
    coverage_build: RenderPipeline,
    coverage_dilate: RenderPipeline,
    jfa_mask: RenderPipeline,
    jfa_jump: RenderPipeline,
    jfa_outline: RenderPipeline,
    jfa_emission: RenderPipeline,
    thin_outline: RenderPipeline,
    thin_emission: RenderPipeline,
    bloom_downsample: RenderPipeline,
    bloom_upsample: RenderPipeline,
    bloom_resolve: RenderPipeline,
    composite: RenderPipeline,
    nearest_sampler: Sampler,
    linear_sampler: Sampler,
    vertical: f32,
    mask_copy: Option<Target>,
    coverage: Option<Target>,
    coverage_scratch: Option<Target>,
    bloom_coverage: Option<Target>,
    jfa_ping: Option<Target>,
    jfa_pong: Option<Target>,
    emission: Option<Target>,
    outline_out: Option<Target>,
    down: [Option<Target>; MAX_BLOOM_LEVELS],
    up: [Option<Target>; MAX_BLOOM_LEVELS - 1],
}

impl HighlightConfig {
    fn core_width(&self) -> f32 {
        (1.0 + self.glow_width * 0.06).clamp(1.0, 3.5)
    }

    pub fn is_active(&self) -> bool {
        self.outline || self.glow
    }
}

impl Tiles {
    fn new(extent: [u32; 2], vertical: f32) -> Self {
        Self {
            grid: extent.map(|size| size.div_ceil(TILE_SIZE)),
            tile_uv: extent.map(|size| TILE_SIZE as f32 / size as f32),
            vertical,
        }
    }

    fn vertices(&self) -> u32 {
        self.grid[0] * self.grid[1] * TILE_VERTICES
    }

    fn radius(&self, reach: f32) -> i32 {
        let furthest = self.grid[0].max(self.grid[1]) as i32;

        ((reach / TILE_SIZE as f32).ceil() as i32).clamp(1, furthest)
    }

    fn push(&self, cull_radius: i32) -> TilePush {
        TilePush {
            tile_uv: self.tile_uv,
            grid: self.grid.map(|count| count as i32),
            cull_radius,
            vertical: self.vertical,
        }
    }
}

impl SeedField {
    fn flipped(self) -> Self {
        match self {
            Self::Ping => Self::Pong,
            Self::Pong => Self::Ping,
        }
    }
}

impl HighlightRenderer {
    pub fn new(device: &Device, target_format: TextureFormat) -> Result<Self, Error> {
        let full_vs = device.create_shader_module(&shaders::jfa::VS_FULL)?;
        let jfa_vs = device.create_shader_module(&shaders::jfa::VS_TILES)?;
        let coverage_fs = device.create_shader_module(&shaders::jfa::FS_COVERAGE)?;
        let dilate_fs = device.create_shader_module(&shaders::jfa::FS_COVERAGE_DILATE)?;
        let jfa_mask_fs = device.create_shader_module(&shaders::jfa::FS_JFA_MASK)?;
        let jfa_jump_fs = device.create_shader_module(&shaders::jfa::FS_JFA_JUMP)?;
        let jfa_outline_fs = device.create_shader_module(&shaders::jfa::FS_JFA_OUTLINE)?;
        let jfa_emission_fs = device.create_shader_module(&shaders::jfa::FS_JFA_EMISSION)?;
        let thin_outline_fs = device.create_shader_module(&shaders::jfa::FS_THIN_OUTLINE)?;
        let thin_emission_fs = device.create_shader_module(&shaders::jfa::FS_THIN_EMISSION)?;

        let glow_vs = device.create_shader_module(&shaders::glow::VS_TILES)?;
        let bloom_down_fs = device.create_shader_module(&shaders::glow::FS_DOWNSAMPLE)?;
        let bloom_up_fs = device.create_shader_module(&shaders::glow::FS_UPSAMPLE)?;
        let bloom_resolve_fs = device.create_shader_module(&shaders::glow::FS_BLOOM_RESOLVE)?;
        let composite_fs = device.create_shader_module(&shaders::glow::FS_COMPOSITE)?;

        let opaque = |label, vertex, fragment, format| {
            build_pipeline(device, label, vertex, fragment, format, None)
        };
        let blended = |label, fragment| {
            build_pipeline(
                device,
                label,
                &glow_vs,
                fragment,
                target_format,
                Some(BlendState::PREMULTIPLIED_ALPHA),
            )
        };

        let nearest_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("jfa nearest"),
            min_filter: FilterMode::Nearest,
            mag_filter: FilterMode::Nearest,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..SamplerDescriptor::default()
        })?;

        let linear_sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("glow linear"),
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..SamplerDescriptor::default()
        })?;

        Ok(Self {
            coverage_build: opaque(
                "highlight coverage",
                &full_vs,
                &coverage_fs,
                COVERAGE_FORMAT,
            )?,
            coverage_dilate: opaque("highlight dilate", &full_vs, &dilate_fs, COVERAGE_FORMAT)?,
            jfa_mask: opaque("jfa mask", &jfa_vs, &jfa_mask_fs, JFA_FORMAT)?,
            jfa_jump: opaque("jfa jump", &jfa_vs, &jfa_jump_fs, JFA_FORMAT)?,
            jfa_outline: opaque("jfa outline", &jfa_vs, &jfa_outline_fs, MASK_FORMAT)?,
            jfa_emission: opaque("jfa emission", &jfa_vs, &jfa_emission_fs, BLOOM_FORMAT)?,
            thin_outline: opaque("thin outline", &jfa_vs, &thin_outline_fs, MASK_FORMAT)?,
            thin_emission: opaque("thin emission", &jfa_vs, &thin_emission_fs, BLOOM_FORMAT)?,
            bloom_downsample: opaque("bloom downsample", &glow_vs, &bloom_down_fs, BLOOM_FORMAT)?,
            bloom_upsample: opaque("bloom upsample", &glow_vs, &bloom_up_fs, BLOOM_FORMAT)?,
            bloom_resolve: blended("bloom resolve", &bloom_resolve_fs)?,
            composite: blended("highlight composite", &composite_fs)?,
            nearest_sampler,
            linear_sampler,
            vertical: match device.info().api {
                GraphicsApi::Vulkan => -1.0,
                GraphicsApi::OpenGl => 1.0,
            },
            mask_copy: None,
            coverage: None,
            coverage_scratch: None,
            bloom_coverage: None,
            jfa_ping: None,
            jfa_pong: None,
            emission: None,
            outline_out: None,
            down: [const { None }; MAX_BLOOM_LEVELS],
            up: [const { None }; MAX_BLOOM_LEVELS - 1],
        })
    }

    pub fn render(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder<'_>,
        mask_target: &TextureView,
        scene_target: &TextureView,
        extent: [u32; 2],
        config: HighlightConfig,
    ) -> Result<(), Error> {
        if extent[0] == 0 || extent[1] == 0 || !config.is_active() {
            return Ok(());
        }

        let tiles = Tiles::new(extent, self.vertical);
        let core_width = config.core_width();
        let outline_width = config.outline_width.max(0.5);

        let seed_width = match (config.glow, config.outline) {
            (true, true) => core_width.max(outline_width),
            (true, false) => core_width,
            _ => outline_width,
        };
        let thin = seed_width <= 1.0;

        ensure_target(
            device,
            &mut self.mask_copy,
            "highlight mask copy",
            MASK_FORMAT,
            extent,
        )?;
        ensure_target(
            device,
            &mut self.coverage,
            "highlight coverage",
            COVERAGE_FORMAT,
            tiles.grid,
        )?;

        if !thin {
            ensure_target(device, &mut self.jfa_ping, "jfa ping", JFA_FORMAT, extent)?;
            ensure_target(device, &mut self.jfa_pong, "jfa pong", JFA_FORMAT, extent)?;
        }

        let bloom_levels = if config.glow {
            self.ensure_bloom_targets(device, tiles, extent, config)?
        } else {
            0
        };

        if config.outline {
            ensure_target(
                device,
                &mut self.outline_out,
                "highlight outline",
                MASK_FORMAT,
                extent,
            )?;
        }

        let (Some(mask_copy), Some(coverage)) = (&self.mask_copy, &self.coverage) else {
            return Ok(());
        };

        encoder.copy_render_target_to_texture(mask_target, &mask_copy.texture)?;

        self.build_coverage(encoder, mask_copy, coverage)?;

        let culling = Culling {
            tiles,
            coverage: &coverage.view,
            radius: tiles.radius(seed_width + SEED_MARGIN),
        };
        let field = if thin {
            None
        } else {
            self.run_jfa(encoder, culling, extent, seed_width)?
        };

        if config.glow {
            self.draw_shape(
                encoder,
                culling,
                extent,
                ShapePass {
                    field,
                    dest: self.emission.as_ref(),
                    jump: &self.jfa_emission,
                    thin: &self.thin_emission,
                    width: core_width,
                },
            )?;
            self.run_bloom(encoder, scene_target, tiles, extent, bloom_levels, config)?;
        }

        if config.outline {
            self.draw_shape(
                encoder,
                culling,
                extent,
                ShapePass {
                    field,
                    dest: self.outline_out.as_ref(),
                    jump: &self.jfa_outline,
                    thin: &self.thin_outline,
                    width: outline_width,
                },
            )?;

            if let Some(outline_out) = &self.outline_out {
                self.draw_composite(encoder, culling, &outline_out.view, scene_target, extent)?;
            }
        }

        Ok(())
    }

    fn build_coverage(
        &self,
        encoder: &mut CommandEncoder<'_>,
        mask_copy: &Target,
        coverage: &Target,
    ) -> Result<(), Error> {
        let push = JfaPush {
            resolution: mask_copy.extent.map(|size| size as f32),
            ..JfaPush::zeroed()
        };

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("highlight coverage"),
            ..RenderPassDescriptor::new(&[ColorAttachment::clear_store(
                &coverage.view,
                TRANSPARENT,
            )])
        })?;

        pass.set_pipeline(&self.coverage_build)?;
        pass.set_push_constants(ShaderStage::FRAGMENT, 0, bytemuck::bytes_of(&push))?;
        pass.bind_texture("source", &mask_copy.view)?;
        pass.bind_sampler("linear_sampler", &self.linear_sampler)?;
        pass.draw(0..FULLSCREEN_VERTICES, 0..1)
    }

    fn dilate_coverage(
        &self,
        encoder: &mut CommandEncoder<'_>,
        tiles: Tiles,
        source: &TextureView,
        dest: &TextureView,
        radius: i32,
        axis: [i32; 2],
    ) -> Result<(), Error> {
        let push = JfaPush {
            tiles: tiles.push(radius),
            axis,
            ..JfaPush::zeroed()
        };

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("highlight dilate"),
            ..RenderPassDescriptor::new(&[ColorAttachment::clear_store(dest, TRANSPARENT)])
        })?;

        pass.set_pipeline(&self.coverage_dilate)?;
        pass.set_push_constants(ShaderStage::FRAGMENT, 0, bytemuck::bytes_of(&push))?;
        pass.bind_texture("source", source)?;
        pass.draw(0..FULLSCREEN_VERTICES, 0..1)
    }

    fn seed_view(&self, field: SeedField) -> Option<&TextureView> {
        match field {
            SeedField::Ping => self.jfa_ping.as_ref(),
            SeedField::Pong => self.jfa_pong.as_ref(),
        }
        .map(|target| &target.view)
    }

    fn run_jfa(
        &self,
        encoder: &mut CommandEncoder<'_>,
        culling: Culling<'_>,
        extent: [u32; 2],
        width: f32,
    ) -> Result<Option<SeedField>, Error> {
        let (Some(mask_copy), Some(ping)) = (&self.mask_copy, self.seed_view(SeedField::Ping))
        else {
            return Ok(None);
        };

        let jump_steps = (width.log2().ceil() as i32).max(1);
        let mut distance = (width - width.ln()).max(1.0);
        let mut field = SeedField::Ping;

        self.draw_seed_pass(
            encoder,
            culling,
            extent,
            SeedPass {
                pipeline: &self.jfa_mask,
                source: Some(&mask_copy.view),
                mask: None,
                dest: ping,
                jump_distance: distance,
                width,
                label: "jfa mask",
            },
        )?;

        for _ in 1..jump_steps {
            distance = (distance * 0.5).max(1.0);

            let (Some(source), Some(dest)) =
                (self.seed_view(field), self.seed_view(field.flipped()))
            else {
                return Ok(None);
            };

            self.draw_seed_pass(
                encoder,
                culling,
                extent,
                SeedPass {
                    pipeline: &self.jfa_jump,
                    source: Some(source),
                    mask: None,
                    dest,
                    jump_distance: distance,
                    width,
                    label: "jfa jump",
                },
            )?;

            field = field.flipped();
        }

        Ok(Some(field))
    }

    fn draw_shape(
        &self,
        encoder: &mut CommandEncoder<'_>,
        culling: Culling<'_>,
        extent: [u32; 2],
        shape: ShapePass<'_>,
    ) -> Result<(), Error> {
        let (Some(mask_copy), Some(dest)) = (&self.mask_copy, shape.dest) else {
            return Ok(());
        };

        let source = shape.field.and_then(|field| self.seed_view(field));

        self.draw_seed_pass(
            encoder,
            culling,
            extent,
            SeedPass {
                pipeline: if source.is_some() {
                    shape.jump
                } else {
                    shape.thin
                },
                source,
                mask: Some(&mask_copy.view),
                dest: &dest.view,
                jump_distance: 1.0,
                width: shape.width,
                label: "highlight shape",
            },
        )
    }

    fn draw_seed_pass(
        &self,
        encoder: &mut CommandEncoder<'_>,
        culling: Culling<'_>,
        extent: [u32; 2],
        config: SeedPass<'_>,
    ) -> Result<(), Error> {
        let push = JfaPush {
            tiles: culling.tiles.push(culling.radius),
            resolution: extent.map(|size| size as f32),
            jump_distance: config.jump_distance,
            outline_width: config.width,
            axis: [0; 2],
        };

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some(config.label),
            ..RenderPassDescriptor::new(&[ColorAttachment::clear_store(config.dest, TRANSPARENT)])
        })?;

        pass.set_pipeline(config.pipeline)?;
        pass.set_push_constants(
            ShaderStage::VERTEX | ShaderStage::FRAGMENT,
            0,
            bytemuck::bytes_of(&push),
        )?;

        if let Some(source) = config.source {
            pass.bind_texture("source", source)?;
        }

        if let Some(mask) = config.mask {
            pass.bind_texture("mask", mask)?;
        }

        pass.bind_texture("coverage", culling.coverage)?;
        pass.bind_sampler("nearest_sampler", &self.nearest_sampler)?;
        pass.draw(0..culling.tiles.vertices(), 0..1)
    }

    fn bloom_levels(config: HighlightConfig) -> usize {
        let level_boost = if config.glow_offset >= 4.0 { 3 } else { 2 };

        ((config.glow_iterations as usize) + level_boost).clamp(3, MAX_BLOOM_LEVELS)
    }

    fn ensure_bloom_targets(
        &mut self,
        device: &Device,
        tiles: Tiles,
        extent: [u32; 2],
        config: HighlightConfig,
    ) -> Result<usize, Error> {
        let mut levels: usize = 0;

        for (i, slot) in self
            .down
            .iter_mut()
            .take(Self::bloom_levels(config))
            .enumerate()
        {
            let shift = i + 1;
            let mip_w = ((extent[0] + (1 << shift) - 1) >> shift).max(1);
            let mip_h = ((extent[1] + (1 << shift) - 1) >> shift).max(1);

            ensure_target(device, slot, "bloom down", BLOOM_FORMAT, [mip_w, mip_h])?;

            levels += 1;

            if mip_w == 1 && mip_h == 1 {
                break;
            }
        }

        for i in 0..levels.saturating_sub(1) {
            if let Some(detail) = &self.down[i] {
                let detail_extent = detail.extent;

                ensure_target(
                    device,
                    &mut self.up[i],
                    "bloom up",
                    BLOOM_FORMAT,
                    detail_extent,
                )?;
            }
        }

        for slot in &mut self.down[levels..] {
            *slot = None;
        }

        for slot in &mut self.up[levels.saturating_sub(1)..] {
            *slot = None;
        }

        ensure_target(
            device,
            &mut self.emission,
            "highlight emission",
            BLOOM_FORMAT,
            extent,
        )?;
        ensure_target(
            device,
            &mut self.coverage_scratch,
            "highlight coverage scratch",
            COVERAGE_FORMAT,
            tiles.grid,
        )?;
        ensure_target(
            device,
            &mut self.bloom_coverage,
            "bloom coverage",
            COVERAGE_FORMAT,
            tiles.grid,
        )?;

        Ok(levels)
    }

    fn run_bloom(
        &self,
        encoder: &mut CommandEncoder<'_>,
        scene_target: &TextureView,
        tiles: Tiles,
        extent: [u32; 2],
        levels: usize,
        config: HighlightConfig,
    ) -> Result<(), Error> {
        let normalized_width = ((config.glow_width - 1.0) / 49.0).clamp(0.0, 1.0);
        let scatter_boost = if config.glow_offset >= 4.0 { 0.04 } else { 0.0 };

        let scatter = (0.56 + 0.28 * normalized_width.powf(0.65) + scatter_boost).clamp(0.50, 0.88);
        let filter_radius = 1.0 + 0.35 * normalized_width;
        let core_intensity = 6.5;
        let bloom_intensity = 4.5 + 7.5 * normalized_width.powf(0.6);

        let (Some(emission), Some(mask_copy), Some(coverage), Some(scratch), Some(bloom_coverage)) = (
            &self.emission,
            &self.mask_copy,
            &self.coverage,
            &self.coverage_scratch,
            &self.bloom_coverage,
        ) else {
            return Ok(());
        };

        let radius = tiles.radius(bloom_reach(config.core_width(), levels));

        self.dilate_coverage(
            encoder,
            tiles,
            &coverage.view,
            &scratch.view,
            radius,
            [1, 0],
        )?;
        self.dilate_coverage(
            encoder,
            tiles,
            &scratch.view,
            &bloom_coverage.view,
            radius,
            [0, 1],
        )?;

        let culling = Culling {
            tiles,
            coverage: &bloom_coverage.view,
            radius: 0,
        };
        let push = |texel: [f32; 2], dest_extent: [u32; 2], cutout: f32| GlowPush {
            tiles: tiles.push(culling.radius),
            texel,
            inv_resolution: dest_extent.map(|size| 1.0 / size as f32),
            scatter,
            core_intensity,
            bloom_intensity,
            cutout,
        };

        for i in 0..levels {
            let source = if i == 0 {
                emission
            } else {
                let Some(prev) = &self.down[i - 1] else {
                    return Ok(());
                };

                prev
            };

            let Some(dest) = &self.down[i] else {
                return Ok(());
            };

            run_bloom_pass(
                encoder,
                &self.linear_sampler,
                culling,
                BloomPass {
                    pipeline: &self.bloom_downsample,
                    source: &source.view,
                    detail: None,
                    mask: None,
                    dest: &dest.view,
                    preserve_dest: false,
                    push: push(
                        source.extent.map(|size| 1.0 / size as f32),
                        dest.extent,
                        0.0,
                    ),
                    label: "bloom downsample",
                },
            )?;
        }

        for i in (0..levels.saturating_sub(1)).rev() {
            let Some(source) = (if i == levels - 2 {
                &self.down[levels - 1]
            } else {
                &self.up[i + 1]
            }) else {
                return Ok(());
            };

            let (Some(detail), Some(dest)) = (&self.down[i], &self.up[i]) else {
                return Ok(());
            };

            run_bloom_pass(
                encoder,
                &self.linear_sampler,
                culling,
                BloomPass {
                    pipeline: &self.bloom_upsample,
                    source: &source.view,
                    detail: Some(&detail.view),
                    mask: None,
                    dest: &dest.view,
                    preserve_dest: false,
                    push: push(
                        source.extent.map(|size| filter_radius / size as f32),
                        dest.extent,
                        0.0,
                    ),
                    label: "bloom upsample",
                },
            )?;
        }

        let Some(final_bloom) = (if levels > 1 {
            &self.up[0]
        } else {
            &self.down[0]
        }) else {
            return Ok(());
        };

        run_bloom_pass(
            encoder,
            &self.linear_sampler,
            culling,
            BloomPass {
                pipeline: &self.bloom_resolve,
                source: &final_bloom.view,
                detail: Some(&emission.view),
                mask: Some(&mask_copy.view),
                dest: scene_target,
                preserve_dest: true,
                push: push(
                    final_bloom.extent.map(|size| filter_radius / size as f32),
                    extent,
                    if config.glow_cutout { 1.0 } else { 0.0 },
                ),
                label: "bloom resolve",
            },
        )
    }

    fn draw_composite(
        &self,
        encoder: &mut CommandEncoder<'_>,
        culling: Culling<'_>,
        source: &TextureView,
        target: &TextureView,
        extent: [u32; 2],
    ) -> Result<(), Error> {
        let push = GlowPush {
            tiles: culling.tiles.push(culling.radius),
            texel: [0.0; 2],
            inv_resolution: extent.map(|size| 1.0 / size as f32),
            scatter: 0.0,
            core_intensity: 1.0,
            bloom_intensity: 0.0,
            cutout: 0.0,
        };

        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("highlight composite"),
            ..RenderPassDescriptor::new(&[ColorAttachment::load_store(target)])
        })?;

        pass.set_pipeline(&self.composite)?;
        pass.set_push_constants(
            ShaderStage::VERTEX | ShaderStage::FRAGMENT,
            0,
            bytemuck::bytes_of(&push),
        )?;
        pass.bind_texture("source", source)?;
        pass.bind_texture("coverage", culling.coverage)?;
        pass.bind_sampler("linear_sampler", &self.linear_sampler)?;
        pass.draw(0..culling.tiles.vertices(), 0..1)
    }
}

fn bloom_reach(core_width: f32, levels: usize) -> f32 {
    const DOWNSAMPLE_TEXELS: f32 = 4.0;
    const UPSAMPLE_TEXELS: f32 = 5.0;
    const RESOLVE_PIXELS: f32 = 5.0;

    let downsampled: f32 = (0..levels)
        .map(|level| DOWNSAMPLE_TEXELS * (1u32 << level) as f32)
        .sum();
    let upsampled: f32 = (0..levels.saturating_sub(1))
        .map(|level| UPSAMPLE_TEXELS * (2u32 << level) as f32)
        .sum();

    core_width + SEED_MARGIN + downsampled + upsampled + RESOLVE_PIXELS
}

fn run_bloom_pass(
    encoder: &mut CommandEncoder<'_>,
    sampler: &Sampler,
    culling: Culling<'_>,
    config: BloomPass<'_>,
) -> Result<(), Error> {
    let attachment = if config.preserve_dest {
        ColorAttachment::load_store(config.dest)
    } else {
        ColorAttachment::clear_store(config.dest, TRANSPARENT)
    };

    let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
        label: Some(config.label),
        ..RenderPassDescriptor::new(&[attachment])
    })?;

    pass.set_pipeline(config.pipeline)?;
    pass.set_push_constants(
        ShaderStage::VERTEX | ShaderStage::FRAGMENT,
        0,
        bytemuck::bytes_of(&config.push),
    )?;
    pass.bind_texture("source", config.source)?;

    if let Some(detail) = config.detail {
        pass.bind_texture("detail", detail)?;
    }

    if let Some(mask) = config.mask {
        pass.bind_texture("mask", mask)?;
    }

    pass.bind_texture("coverage", culling.coverage)?;
    pass.bind_sampler("linear_sampler", sampler)?;
    pass.draw(0..culling.tiles.vertices(), 0..1)
}

fn ensure_target(
    device: &Device,
    slot: &mut Option<Target>,
    label: &str,
    format: TextureFormat,
    extent: [u32; 2],
) -> Result<(), Error> {
    if slot.as_ref().is_some_and(|target| target.extent == extent) {
        return Ok(());
    }

    *slot = Some(create_target(device, label, format, extent)?);

    Ok(())
}

fn create_target(
    device: &Device,
    label: &str,
    format: TextureFormat,
    extent: [u32; 2],
) -> Result<Target, Error> {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some(label),
        ..TextureDescriptor::new(
            Extent3d::d2(extent[0], extent[1]),
            format,
            TextureUsage::TEXTURE_BINDING
                | TextureUsage::RENDER_ATTACHMENT
                | TextureUsage::COPY_DST,
        )
    })?;
    let view = texture.create_default_view()?;

    Ok(Target {
        texture,
        view,
        extent,
    })
}

fn build_pipeline(
    device: &Device,
    label: &str,
    vertex: &ShaderModule,
    fragment: &ShaderModule,
    format: TextureFormat,
    blend: Option<BlendState>,
) -> Result<RenderPipeline, Error> {
    let target = match blend {
        Some(blend) => ColorTargetState::blended(format, blend),
        None => ColorTargetState::new(format),
    };

    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(label),
        color_targets: &[target],
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: CullMode::None,
            ..PrimitiveState::default()
        },
        ..RenderPipelineDescriptor::new(vertex, Some(fragment))
    })
}
