use neon_render::{
    ColorAttachment, Device, RenderPassDescriptor, TextureFormat,
    external::ExternalRenderTargetDescriptor,
};
use neon_ui::Event;

use crate::render::{
    RenderError,
    gpu::Surface,
    overlay::Overlay,
    world::{HighlightRenderer, World, WorldRenderer},
};

pub struct Renderer {
    highlight: HighlightRenderer,
    world: WorldRenderer,
    hud: Overlay,
    overlay: Overlay,
    device: Device,
}

impl Renderer {
    pub fn new(device: Device, format: TextureFormat) -> Result<Self, RenderError> {
        Ok(Self {
            highlight: HighlightRenderer::new(&device, format)?,
            world: WorldRenderer::new(&device, format)?,
            hud: Overlay::new(&device)?,
            overlay: Overlay::new(&device)?,
            device,
        })
    }

    pub fn render_world(
        &mut self,
        surface: Surface,
        mask: Option<Surface>,
        world: &World,
    ) -> Result<(), RenderError> {
        let has_highlight = world.highlight.is_active() && mask.is_some();
        let has_world = !world.scene.is_empty();

        if !has_highlight && !has_world {
            return Ok(());
        }

        if has_world {
            self.world.prepare(
                &self.device,
                &world.view,
                surface.orientation,
                surface.extent,
                &world.scene,
            )?;
        }

        let [width, height] = surface.extent;

        let target = self
            .device
            .wrap_external_render_target(&ExternalRenderTargetDescriptor {
                initial_layout: surface.layout,
                final_layout: surface.layout,
                ..ExternalRenderTargetDescriptor::new(surface.target, width, height, surface.format)
            })?;
        let mut encoder = self.device.create_command_encoder()?;

        if has_highlight && let Some(mask) = mask {
            let [mask_w, mask_h] = mask.extent;

            if mask_w > 0 && mask_h > 0 {
                let mask_target =
                    self.device
                        .wrap_external_render_target(&ExternalRenderTargetDescriptor {
                            initial_layout: mask.layout,
                            final_layout: mask.layout,
                            ..ExternalRenderTargetDescriptor::new(
                                mask.target,
                                mask_w,
                                mask_h,
                                mask.format,
                            )
                        })?;

                self.highlight.render(
                    &self.device,
                    &mut encoder,
                    &mask_target,
                    &target,
                    surface.extent,
                    world.highlight,
                )?;
            }
        }

        if has_world {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("neon world"),
                ..RenderPassDescriptor::new(&[ColorAttachment::load_store(&target)])
            })?;

            self.world.draw(&mut pass)?;
        }

        encoder.submit()?;

        Ok(())
    }

    pub fn render_hud(&mut self, surface: Surface) -> Result<(), RenderError> {
        if !self.hud.prepare_hud(&self.device, surface)? {
            return Ok(());
        }

        Self::draw_overlay(&self.device, &mut self.hud, surface)
    }

    pub fn render_overlay(
        &mut self,
        surface: Surface,
        events: Vec<Event>,
    ) -> Result<(), RenderError> {
        if !self.overlay.prepare(&self.device, surface, events)? {
            return Ok(());
        }

        Self::draw_overlay(&self.device, &mut self.overlay, surface)
    }

    fn draw_overlay(
        device: &Device,
        overlay: &mut Overlay,
        surface: Surface,
    ) -> Result<(), RenderError> {
        let [width, height] = surface.extent;

        let target = device.wrap_external_render_target(&ExternalRenderTargetDescriptor {
            initial_layout: surface.layout,
            final_layout: surface.layout,
            ..ExternalRenderTargetDescriptor::new(surface.target, width, height, surface.format)
        })?;
        let mut encoder = device.create_command_encoder()?;

        overlay.render(device, &mut encoder, &target, surface.extent)?;

        encoder.submit()?;

        Ok(())
    }
}
