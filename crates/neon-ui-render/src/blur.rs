use bytemuck::{Pod, Zeroable};
use neon_render::{
    ColorAttachment, CommandEncoder, Device, Error, GraphicsApi, RenderPassDescriptor,
    RenderPipeline, RenderPipelineDescriptor, Sampler, ShaderStage, Texture, TextureFormat,
    TextureUsage, TextureView,
    pipeline::{ColorTargetState, CullMode, PrimitiveState, PrimitiveTopology},
    sampler::{AddressMode, FilterMode, SamplerDescriptor},
    texture::{Extent3d, TextureDescriptor},
};

use crate::shaders;

const MAX_KAWASE_LEVELS: usize = 5;
const HALF_RESOLUTION_SIGMA: f32 = 3.0;
const QUARTER_RESOLUTION_SIGMA: f32 = 8.0;
const MAX_GAUSSIAN_TAPS: usize = 8;
const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BlurKind {
    #[default]
    Gaussian,
    Kawase,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlurConfig {
    pub enabled: bool,
    pub kind: BlurKind,
    pub radius: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BlurPush {
    param: [f32; 2],
    direction: [f32; 2],
    taps: [[f32; 2]; MAX_GAUSSIAN_TAPS],
    count: i32,
    flip: f32,
    center_weight: f32,
    padding: f32,
}

#[derive(Clone, Copy)]
struct GaussianKernel {
    taps: [[f32; 2]; MAX_GAUSSIAN_TAPS],
    count: i32,
    center_weight: f32,
}

struct Level {
    texture: Texture,
    view: TextureView,
    extent: [u32; 2],
}

pub(crate) struct BackdropBlur {
    downsample: RenderPipeline,
    upsample: RenderPipeline,
    gaussian: RenderPipeline,
    sampler: Sampler,
    flip: f32,
    capture: Option<Level>,
    half: Option<Level>,
    quarter: Option<Level>,
    horizontal: Option<Level>,
    vertical: Option<Level>,
    pyramid: Vec<Level>,
    fallback: Level,
    use_vertical: bool,
}

impl Default for BlurConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: BlurKind::Gaussian,
            radius: 10.0,
        }
    }
}

impl GaussianKernel {
    fn new(sigma: f32) -> Self {
        let radius = ((sigma * 3.0).ceil() as usize).min(MAX_GAUSSIAN_TAPS * 2);
        let inverse_variance = 0.5 / (sigma * sigma);
        let weight_at =
            |distance: usize| (-((distance * distance) as f32) * inverse_variance).exp();

        let mut taps = [[0.0; 2]; MAX_GAUSSIAN_TAPS];
        let mut count = 0;
        let mut weight_sum = 1.0;

        for (tap, near) in taps.iter_mut().zip((1..=radius).step_by(2)) {
            let near_weight = weight_at(near);
            let far_weight = if near < radius {
                weight_at(near + 1)
            } else {
                0.0
            };

            let weight = near_weight + far_weight;

            *tap = [near as f32 + far_weight / weight, weight];
            weight_sum += 2.0 * weight;
            count += 1;
        }

        for tap in &mut taps {
            tap[1] /= weight_sum;
        }

        Self {
            taps,
            count,
            center_weight: 1.0 / weight_sum,
        }
    }
}

impl BackdropBlur {
    pub fn new(device: &Device) -> Result<Self, Error> {
        let vertex = device.create_shader_module(&shaders::blur::VS_MAIN)?;
        let down_frag = device.create_shader_module(&shaders::blur::FS_DOWNSAMPLE)?;
        let up_frag = device.create_shader_module(&shaders::blur::FS_UPSAMPLE)?;
        let gauss_frag = device.create_shader_module(&shaders::blur::FS_GAUSSIAN)?;

        let downsample = build_pipeline(device, "blur downsample", &vertex, &down_frag)?;
        let upsample = build_pipeline(device, "blur upsample", &vertex, &up_frag)?;
        let gaussian = build_pipeline(device, "blur gaussian", &vertex, &gauss_frag)?;
        let sampler = device.create_sampler(&SamplerDescriptor {
            label: Some("blur linear"),
            min_filter: FilterMode::Linear,
            mag_filter: FilterMode::Linear,
            address_mode_u: AddressMode::ClampToEdge,
            address_mode_v: AddressMode::ClampToEdge,
            ..SamplerDescriptor::default()
        })?;
        let fallback = create_level(device, "blur fallback", [1, 1])?;

        Ok(Self {
            downsample,
            upsample,
            gaussian,
            sampler,
            flip: match device.info().api {
                GraphicsApi::Vulkan => 1.0,
                GraphicsApi::OpenGl => 0.0,
            },
            capture: None,
            half: None,
            quarter: None,
            horizontal: None,
            vertical: None,
            pyramid: Vec::new(),
            fallback,
            use_vertical: false,
        })
    }

    pub fn view(&self) -> &TextureView {
        if self.use_vertical {
            self.vertical
                .as_ref()
                .map_or(&self.fallback.view, |level| &level.view)
        } else {
            self.pyramid
                .first()
                .map_or(&self.fallback.view, |level| &level.view)
        }
    }

    pub fn capture_and_blur(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder<'_>,
        target: &TextureView,
        extent: [u32; 2],
        config: BlurConfig,
    ) -> Result<(), Error> {
        if extent[0] == 0 || extent[1] == 0 || !config.enabled || config.radius <= 0.0 {
            return Ok(());
        }

        ensure_level(device, &mut self.capture, "blur capture", extent)?;

        let Some(capture) = &self.capture else {
            return Ok(());
        };

        encoder.copy_render_target_to_texture(target, &capture.texture)?;

        match config.kind {
            BlurKind::Gaussian => self.run_gaussian(device, encoder, extent, config.radius),
            BlurKind::Kawase => self.run_kawase(device, encoder, extent, config.radius),
        }
    }

    fn run_gaussian(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder<'_>,
        extent: [u32; 2],
        sigma: f32,
    ) -> Result<(), Error> {
        let safe_sigma = sigma.clamp(0.25, 20.0);
        let scale: u32 = if safe_sigma >= QUARTER_RESOLUTION_SIGMA {
            4
        } else if safe_sigma >= HALF_RESOLUTION_SIGMA {
            2
        } else {
            1
        };
        let work_extent = [(extent[0] / scale).max(1), (extent[1] / scale).max(1)];

        ensure_level(device, &mut self.horizontal, "gaussian h", work_extent)?;
        ensure_level(device, &mut self.vertical, "gaussian v", work_extent)?;

        if scale >= 2 {
            let half_extent = [(extent[0] / 2).max(1), (extent[1] / 2).max(1)];

            ensure_level(device, &mut self.half, "gaussian half", half_extent)?;

            if let (Some(capture), Some(half)) = (&self.capture, &self.half) {
                self.resample(encoder, &self.downsample, &capture.view, half, 0.5)?;
            }
        }

        if scale == 4 {
            ensure_level(device, &mut self.quarter, "gaussian quarter", work_extent)?;

            if let (Some(half), Some(quarter)) = (&self.half, &self.quarter) {
                self.resample(encoder, &self.downsample, &half.view, quarter, 0.5)?;
            }
        }

        let kernel = GaussianKernel::new(safe_sigma / scale as f32);
        let source_view = match scale {
            4 => self.quarter.as_ref().map(|level| &level.view),
            2 => self.half.as_ref().map(|level| &level.view),
            _ => self.capture.as_ref().map(|level| &level.view),
        };

        if let (Some(source), Some(horizontal), Some(vertical)) =
            (source_view, &self.horizontal, &self.vertical)
        {
            self.blur_axis(encoder, source, horizontal, kernel, true)?;
            self.blur_axis(encoder, &horizontal.view, vertical, kernel, false)?;
        }

        self.use_vertical = true;

        Ok(())
    }

    fn run_kawase(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder<'_>,
        extent: [u32; 2],
        radius: f32,
    ) -> Result<(), Error> {
        let levels = ((radius * 0.2 + 1.5).round() as usize).clamp(1, MAX_KAWASE_LEVELS);
        let offset = if radius >= 14.0 { 3.0 } else { 2.0 };
        let needs_resize = self.pyramid.len() != levels
            || self.pyramid.first().is_none_or(|first| {
                first.extent != [(extent[0] >> 1).max(1), (extent[1] >> 1).max(1)]
            });

        if needs_resize {
            self.pyramid.clear();

            for level in 1..=levels {
                let width = (extent[0] >> level).max(1);
                let height = (extent[1] >> level).max(1);

                self.pyramid
                    .push(create_level(device, "blur pyramid", [width, height])?);
            }
        }

        let Some(capture) = &self.capture else {
            return Ok(());
        };

        for index in 0..levels {
            let source = if index == 0 {
                &capture.view
            } else {
                &self.pyramid[index - 1].view
            };
            let dest = &self.pyramid[index];

            self.resample(encoder, &self.downsample, source, dest, offset)?;
        }

        for index in (0..levels - 1).rev() {
            let source = &self.pyramid[index + 1].view;
            let dest = &self.pyramid[index];

            self.resample(encoder, &self.upsample, source, dest, offset)?;
        }

        self.use_vertical = false;

        Ok(())
    }

    fn resample(
        &self,
        encoder: &mut CommandEncoder<'_>,
        pipeline: &RenderPipeline,
        source: &TextureView,
        dest: &Level,
        offset: f32,
    ) -> Result<(), Error> {
        let push = BlurPush {
            param: [
                offset / dest.extent[0] as f32,
                offset / dest.extent[1] as f32,
            ],
            direction: [0.0; 2],
            taps: [[0.0; 2]; MAX_GAUSSIAN_TAPS],
            count: 0,
            flip: self.flip,
            center_weight: 1.0,
            padding: 0.0,
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("blur resample"),
            ..RenderPassDescriptor::new(&[ColorAttachment::new(&dest.view)])
        })?;

        pass.set_pipeline(pipeline)?;
        pass.set_push_constants(ShaderStage::FRAGMENT, 0, bytemuck::bytes_of(&push))?;
        pass.bind_texture("source", source)?;
        pass.bind_sampler("linear_sampler", &self.sampler)?;
        pass.draw(0..3, 0..1)
    }

    fn blur_axis(
        &self,
        encoder: &mut CommandEncoder<'_>,
        source: &TextureView,
        dest: &Level,
        kernel: GaussianKernel,
        horizontal: bool,
    ) -> Result<(), Error> {
        let direction = if horizontal {
            [1.0 / dest.extent[0] as f32, 0.0]
        } else {
            [0.0, 1.0 / dest.extent[1] as f32]
        };
        let push = BlurPush {
            param: [0.0; 2],
            direction,
            taps: kernel.taps,
            count: kernel.count,
            flip: self.flip,
            center_weight: kernel.center_weight,
            padding: 0.0,
        };
        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
            label: Some("blur gaussian"),
            ..RenderPassDescriptor::new(&[ColorAttachment::new(&dest.view)])
        })?;

        pass.set_pipeline(&self.gaussian)?;
        pass.set_push_constants(ShaderStage::FRAGMENT, 0, bytemuck::bytes_of(&push))?;
        pass.bind_texture("source", source)?;
        pass.bind_sampler("linear_sampler", &self.sampler)?;
        pass.draw(0..3, 0..1)
    }
}

fn ensure_level(
    device: &Device,
    slot: &mut Option<Level>,
    label: &str,
    extent: [u32; 2],
) -> Result<(), Error> {
    if slot.as_ref().is_some_and(|level| level.extent == extent) {
        return Ok(());
    }

    *slot = Some(create_level(device, label, extent)?);

    Ok(())
}

fn create_level(device: &Device, label: &str, extent: [u32; 2]) -> Result<Level, Error> {
    let texture = device.create_texture(&TextureDescriptor {
        label: Some(label),
        ..TextureDescriptor::new(
            Extent3d::d2(extent[0], extent[1]),
            FORMAT,
            TextureUsage::TEXTURE_BINDING
                | TextureUsage::RENDER_ATTACHMENT
                | TextureUsage::COPY_DST,
        )
    })?;
    let view = texture.create_default_view()?;

    Ok(Level {
        texture,
        view,
        extent,
    })
}

fn build_pipeline(
    device: &Device,
    label: &str,
    vertex: &neon_render::ShaderModule,
    fragment: &neon_render::ShaderModule,
) -> Result<RenderPipeline, Error> {
    device.create_render_pipeline(&RenderPipelineDescriptor {
        label: Some(label),
        color_targets: &[ColorTargetState::new(FORMAT)],
        primitive: PrimitiveState {
            topology: PrimitiveTopology::TriangleList,
            cull_mode: CullMode::None,
            ..PrimitiveState::default()
        },
        ..RenderPipelineDescriptor::new(vertex, Some(fragment))
    })
}
