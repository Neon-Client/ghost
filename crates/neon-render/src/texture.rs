use std::ops::Range;

use bitflags::bitflags;

use crate::{
    backend::Backend,
    error::{Error, Label, ResourceError, TextureError},
};

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Extent3d {
    pub width: u32,
    pub height: u32,
    pub depth_or_array_layers: u32,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub struct Origin3d {
    pub x: u32,
    pub y: u32,
    pub z: u32,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum TextureDimension {
    D1,
    #[default]
    D2,
    D3,
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum TextureAspect {
    #[default]
    Color,
    Depth,
}

bitflags! {
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
    pub struct TextureUsage: u32 {
        const COPY_SRC = 1 << 0;
        const COPY_DST = 1 << 1;
        const TEXTURE_BINDING = 1 << 2;
        const STORAGE_BINDING = 1 << 3;
        const RENDER_ATTACHMENT = 1 << 4;
    }
}

#[derive(Clone, Copy, Debug, Hash, PartialEq, Eq)]
pub enum TextureFormat {
    R8Unorm,
    R8Snorm,
    R8Uint,
    R8Sint,
    R16Uint,
    R16Sint,
    R16Float,
    Rg8Unorm,
    Rg8Snorm,
    Rg8Uint,
    Rg8Sint,
    R32Uint,
    R32Sint,
    R32Float,
    Rg16Unorm,
    Rg16Uint,
    Rg16Sint,
    Rg16Float,
    Rgba8Unorm,
    Rgba8UnormSrgb,
    Rgba8Snorm,
    Rgba8Uint,
    Rgba8Sint,
    Bgra8Unorm,
    Bgra8UnormSrgb,
    Rg32Uint,
    Rg32Sint,
    Rg32Float,
    Rgba16Uint,
    Rgba16Sint,
    Rgba16Float,
    Rgba32Uint,
    Rgba32Sint,
    Rgba32Float,
    Depth16Unorm,
    Depth24Plus,
    Depth32Float,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureDescriptor<'a> {
    pub label: Option<&'a str>,
    pub size: Extent3d,
    pub mip_levels: u32,
    pub format: TextureFormat,
    pub dimension: TextureDimension,
    pub usage: TextureUsage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureViewDescriptor<'a> {
    pub label: Option<&'a str>,
    pub format: Option<TextureFormat>,
    pub dimension: Option<TextureDimension>,
    pub aspect: TextureAspect,
    pub base_mip_level: u32,
    pub mip_level_count: u32,
    pub base_array_layer: u32,
    pub array_layer_count: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTextureView<'a> {
    pub label: Option<&'a str>,
    pub format: TextureFormat,
    pub dimension: TextureDimension,
    pub aspect: TextureAspect,
    pub mip_levels: Range<u32>,
    pub array_layers: Range<u32>,
}

#[derive(Debug)]
pub struct Texture<B: Backend> {
    raw: B::Texture,
    label: Label,
    size: Extent3d,
    mip_levels: u32,
    format: TextureFormat,
    dimension: TextureDimension,
    usage: TextureUsage,
}

#[derive(Debug)]
pub struct TextureView<B: Backend> {
    raw: B::TextureView,
    label: Label,
    format: TextureFormat,
    dimension: TextureDimension,
    aspect: TextureAspect,
    size: Extent3d,
    usage: TextureUsage,
}

impl Extent3d {
    pub const fn new(width: u32, height: u32, depth_or_array_layers: u32) -> Self {
        Self {
            width,
            height,
            depth_or_array_layers,
        }
    }

    pub const fn d2(width: u32, height: u32) -> Self {
        Self::new(width, height, 1)
    }

    pub const fn is_empty(&self) -> bool {
        self.width == 0 || self.height == 0 || self.depth_or_array_layers == 0
    }

    pub const fn mip_level(&self, level: u32, dimension: TextureDimension) -> Self {
        let depth = match dimension {
            TextureDimension::D3 => shrink(self.depth_or_array_layers, level),
            TextureDimension::D1 | TextureDimension::D2 => self.depth_or_array_layers,
        };

        Self::new(shrink(self.width, level), shrink(self.height, level), depth)
    }

    pub const fn max_mip_levels(&self, dimension: TextureDimension) -> u32 {
        let largest = match dimension {
            TextureDimension::D1 => self.width,
            TextureDimension::D2 => max(self.width, self.height),
            TextureDimension::D3 => max(max(self.width, self.height), self.depth_or_array_layers),
        };

        u32::BITS - largest.leading_zeros()
    }
}

impl Origin3d {
    pub const ZERO: Self = Self::new(0, 0, 0);

    pub const fn new(x: u32, y: u32, z: u32) -> Self {
        Self { x, y, z }
    }
}

impl TextureFormat {
    pub const ALL: [Self; 37] = [
        Self::R8Unorm,
        Self::R8Snorm,
        Self::R8Uint,
        Self::R8Sint,
        Self::R16Uint,
        Self::R16Sint,
        Self::R16Float,
        Self::Rg8Unorm,
        Self::Rg8Snorm,
        Self::Rg8Uint,
        Self::Rg8Sint,
        Self::R32Uint,
        Self::R32Sint,
        Self::R32Float,
        Self::Rg16Unorm,
        Self::Rg16Uint,
        Self::Rg16Sint,
        Self::Rg16Float,
        Self::Rgba8Unorm,
        Self::Rgba8UnormSrgb,
        Self::Rgba8Snorm,
        Self::Rgba8Uint,
        Self::Rgba8Sint,
        Self::Bgra8Unorm,
        Self::Bgra8UnormSrgb,
        Self::Rg32Uint,
        Self::Rg32Sint,
        Self::Rg32Float,
        Self::Rgba16Uint,
        Self::Rgba16Sint,
        Self::Rgba16Float,
        Self::Rgba32Uint,
        Self::Rgba32Sint,
        Self::Rgba32Float,
        Self::Depth16Unorm,
        Self::Depth24Plus,
        Self::Depth32Float,
    ];

    pub const fn bytes_per_block(self) -> u32 {
        match self {
            Self::R8Unorm | Self::R8Snorm | Self::R8Uint | Self::R8Sint => 1,
            Self::R16Uint
            | Self::R16Sint
            | Self::R16Float
            | Self::Rg8Unorm
            | Self::Rg8Snorm
            | Self::Rg8Uint
            | Self::Rg8Sint
            | Self::Depth16Unorm => 2,
            Self::R32Uint
            | Self::R32Sint
            | Self::R32Float
            | Self::Rg16Unorm
            | Self::Rg16Uint
            | Self::Rg16Sint
            | Self::Rg16Float
            | Self::Rgba8Unorm
            | Self::Rgba8UnormSrgb
            | Self::Rgba8Snorm
            | Self::Rgba8Uint
            | Self::Rgba8Sint
            | Self::Bgra8Unorm
            | Self::Bgra8UnormSrgb
            | Self::Depth24Plus
            | Self::Depth32Float => 4,
            Self::Rg32Uint
            | Self::Rg32Sint
            | Self::Rg32Float
            | Self::Rgba16Uint
            | Self::Rgba16Sint
            | Self::Rgba16Float => 8,
            Self::Rgba32Uint | Self::Rgba32Sint | Self::Rgba32Float => 16,
        }
    }

    pub const fn is_depth(self) -> bool {
        matches!(
            self,
            Self::Depth16Unorm | Self::Depth24Plus | Self::Depth32Float
        )
    }

    pub const fn is_color(self) -> bool {
        !self.is_depth()
    }

    pub const fn is_srgb(self) -> bool {
        matches!(self, Self::Rgba8UnormSrgb | Self::Bgra8UnormSrgb)
    }

    pub const fn aspect(self) -> TextureAspect {
        if self.is_depth() {
            TextureAspect::Depth
        } else {
            TextureAspect::Color
        }
    }
}

impl<'a> TextureDescriptor<'a> {
    pub const fn new(size: Extent3d, format: TextureFormat, usage: TextureUsage) -> Self {
        Self {
            label: None,
            size,
            mip_levels: 1,
            format,
            dimension: TextureDimension::D2,
            usage,
        }
    }
}

impl Default for TextureViewDescriptor<'_> {
    fn default() -> Self {
        Self {
            label: None,
            format: None,
            dimension: None,
            aspect: TextureAspect::Color,
            base_mip_level: 0,
            mip_level_count: 1,
            base_array_layer: 0,
            array_layer_count: 1,
        }
    }
}

impl<B: Backend> Texture<B> {
    pub(crate) fn new(raw: B::Texture, descriptor: &TextureDescriptor<'_>) -> Self {
        Self {
            raw,
            label: descriptor.label.map(str::to_owned),
            size: descriptor.size,
            mip_levels: descriptor.mip_levels,
            format: descriptor.format,
            dimension: descriptor.dimension,
            usage: descriptor.usage,
        }
    }

    pub fn raw(&self) -> &B::Texture {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn size(&self) -> Extent3d {
        self.size
    }

    pub fn mip_levels(&self) -> u32 {
        self.mip_levels
    }

    pub fn format(&self) -> TextureFormat {
        self.format
    }

    pub fn dimension(&self) -> TextureDimension {
        self.dimension
    }

    pub fn usage(&self) -> TextureUsage {
        self.usage
    }

    pub fn array_layers(&self) -> u32 {
        match self.dimension {
            TextureDimension::D3 => 1,
            TextureDimension::D1 | TextureDimension::D2 => self.size.depth_or_array_layers,
        }
    }

    pub(crate) fn require_usage(&self, required: TextureUsage) -> Result<(), Error<B>> {
        if self.usage.contains(required) {
            return Ok(());
        }

        Err(ResourceError::MissingTextureUsage {
            required,
            label: self.label.clone(),
        }
        .into())
    }

    pub fn create_view(
        &self,
        descriptor: &TextureViewDescriptor<'_>,
    ) -> Result<TextureView<B>, Error<B>> {
        let format = descriptor.format.unwrap_or(self.format);
        let dimension = descriptor.dimension.unwrap_or(self.dimension);
        let mip_levels = range(descriptor.base_mip_level, descriptor.mip_level_count);
        let array_layers = range(descriptor.base_array_layer, descriptor.array_layer_count);

        let mips_fit = mip_levels
            .as_ref()
            .is_some_and(|mips| !mips.is_empty() && mips.end <= self.mip_levels);

        if !mips_fit {
            return Err(TextureError::MipRangeOutOfBounds {
                base: descriptor.base_mip_level,
                count: descriptor.mip_level_count,
                mip_levels: self.mip_levels,
            }
            .into());
        }

        let layers_fit = array_layers
            .as_ref()
            .is_some_and(|layers| !layers.is_empty() && layers.end <= self.array_layers());

        if !layers_fit {
            return Err(TextureError::LayerRangeOutOfBounds {
                base: descriptor.base_array_layer,
                count: descriptor.array_layer_count,
                array_layers: self.array_layers(),
            }
            .into());
        }

        if descriptor.aspect != format.aspect() {
            return Err(TextureError::AspectMismatch {
                format,
                aspect: descriptor.aspect,
            }
            .into());
        }

        let resolved = ResolvedTextureView {
            label: descriptor.label,
            format,
            dimension,
            aspect: descriptor.aspect,
            mip_levels: mip_levels.unwrap_or_default(),
            array_layers: array_layers.unwrap_or_default(),
        };

        let raw = B::create_texture_view(&self.raw, &resolved).map_err(Error::Backend)?;
        let size = self
            .size
            .mip_level(resolved.mip_levels.start, self.dimension);

        Ok(TextureView {
            raw,
            label: descriptor.label.map(str::to_owned),
            format,
            dimension,
            aspect: descriptor.aspect,
            size,
            usage: self.usage,
        })
    }

    pub fn create_default_view(&self) -> Result<TextureView<B>, Error<B>> {
        let label = self
            .label
            .as_ref()
            .map(|label| format!("{label}_default_view"));

        let descriptor = TextureViewDescriptor {
            label: label.as_deref(),
            format: Some(self.format),
            dimension: Some(self.dimension),
            aspect: self.format.aspect(),
            base_mip_level: 0,
            mip_level_count: self.mip_levels,
            base_array_layer: 0,
            array_layer_count: self.array_layers(),
        };

        self.create_view(&descriptor)
    }
}

impl<B: Backend> TextureView<B> {
    pub(crate) fn external(
        raw: B::TextureView,
        label: Option<&str>,
        format: TextureFormat,
        size: Extent3d,
    ) -> Self {
        Self {
            raw,
            label: label.map(str::to_owned),
            format,
            dimension: TextureDimension::D2,
            aspect: format.aspect(),
            size,
            usage: TextureUsage::RENDER_ATTACHMENT,
        }
    }

    pub fn raw(&self) -> &B::TextureView {
        &self.raw
    }

    pub fn label(&self) -> Option<&str> {
        self.label.as_deref()
    }

    pub fn format(&self) -> TextureFormat {
        self.format
    }

    pub fn dimension(&self) -> TextureDimension {
        self.dimension
    }

    pub fn aspect(&self) -> TextureAspect {
        self.aspect
    }

    pub fn size(&self) -> Extent3d {
        self.size
    }

    pub fn usage(&self) -> TextureUsage {
        self.usage
    }

    pub(crate) fn require_usage(&self, required: TextureUsage) -> Result<(), Error<B>> {
        if self.usage.contains(required) {
            return Ok(());
        }

        Err(ResourceError::MissingTextureUsage {
            required,
            label: self.label.clone(),
        }
        .into())
    }
}

const fn shrink(value: u32, level: u32) -> u32 {
    let shifted = value.checked_shr(level);

    match shifted {
        Some(0) | None => 1,
        Some(size) => size,
    }
}

const fn max(left: u32, right: u32) -> u32 {
    if left > right { left } else { right }
}

fn range(base: u32, count: u32) -> Option<Range<u32>> {
    let end = base.checked_add(count)?;

    Some(base..end)
}
