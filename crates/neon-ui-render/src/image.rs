use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

use neon_render::{
    Device, Error, ImageCopyTexture, Texture, TextureFormat, TextureUsage, TextureView,
    command::TextureDataLayout,
    texture::{Extent3d, Origin3d, TextureDescriptor, TextureDimension},
};

use crate::atlas::ShelfAllocator;

const IMAGE_ATLAS_SIZE: u32 = 1024;

#[derive(Clone, Debug)]
pub struct Image(Arc<ImageData>);

#[derive(Debug)]
struct ImageData {
    id: u64,
    width: u32,
    height: u32,
    rgba: Box<[u8]>,
}

pub(crate) struct ImageAtlas {
    texture: Texture,
    view: TextureView,
    slots: HashMap<u64, [f32; 4]>,
    shelves: ShelfAllocator,
}

impl Image {
    pub fn from_argb(width: u32, height: u32, pixels: &[u32]) -> Option<Self> {
        static NEXT_ID: AtomicU64 = AtomicU64::new(0);

        if width == 0
            || height == 0
            || width >= IMAGE_ATLAS_SIZE
            || height >= IMAGE_ATLAS_SIZE
            || pixels.len() != width as usize * height as usize
        {
            return None;
        }

        let rgba = pixels
            .iter()
            .flat_map(|pixel| {
                let [blue, green, red, alpha] = pixel.to_le_bytes();

                [red, green, blue, alpha]
            })
            .collect();

        Some(Self(Arc::new(ImageData {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            width,
            height,
            rgba,
        })))
    }

    pub fn width(&self) -> u32 {
        self.0.width
    }

    pub fn height(&self) -> u32 {
        self.0.height
    }
}

impl ImageAtlas {
    pub(crate) fn new(device: &Device) -> Result<Self, Error> {
        let texture = device.create_texture(&TextureDescriptor {
            label: Some("image atlas"),
            size: Extent3d::d2(IMAGE_ATLAS_SIZE, IMAGE_ATLAS_SIZE),
            mip_levels: 1,
            format: TextureFormat::Rgba8Unorm,
            dimension: TextureDimension::D2,
            usage: TextureUsage::TEXTURE_BINDING | TextureUsage::COPY_DST,
        })?;
        let view = texture.create_default_view()?;

        device.write_texture(
            &ImageCopyTexture::new(&texture),
            &vec![0; IMAGE_ATLAS_SIZE as usize * IMAGE_ATLAS_SIZE as usize * 4],
            &TextureDataLayout {
                offset: 0,
                bytes_per_row: IMAGE_ATLAS_SIZE * 4,
                rows_per_image: IMAGE_ATLAS_SIZE,
            },
            Extent3d::d2(IMAGE_ATLAS_SIZE, IMAGE_ATLAS_SIZE),
        )?;

        Ok(Self {
            texture,
            view,
            slots: HashMap::new(),
            shelves: ShelfAllocator::default(),
        })
    }

    pub(crate) fn view(&self) -> &TextureView {
        &self.view
    }

    pub(crate) fn slot(&self, image: &Image) -> Option<[f32; 4]> {
        self.slots.get(&image.0.id).copied()
    }

    pub(crate) fn upload(&mut self, device: &Device, images: &[Image]) -> Result<(), Error> {
        if self.place(device, images)? {
            return Ok(());
        }

        self.slots.clear();
        self.shelves.clear();
        self.place(device, images)?;

        Ok(())
    }

    fn place(&mut self, device: &Device, images: &[Image]) -> Result<bool, Error> {
        for image in images {
            let ImageData {
                id,
                width,
                height,
                rgba,
            } = &*image.0;

            if self.slots.contains_key(id) {
                continue;
            }

            let Some([x, y]) = self
                .shelves
                .allocate(width + 1, height + 1, IMAGE_ATLAS_SIZE)
            else {
                return Ok(false);
            };

            device.write_texture(
                &ImageCopyTexture {
                    origin: Origin3d { x, y, z: 0 },
                    ..ImageCopyTexture::new(&self.texture)
                },
                rgba,
                &TextureDataLayout {
                    offset: 0,
                    bytes_per_row: width * 4,
                    rows_per_image: *height,
                },
                Extent3d::d2(*width, *height),
            )?;

            self.slots
                .insert(*id, [x as f32, y as f32, *width as f32, *height as f32]);
        }

        Ok(true)
    }
}
