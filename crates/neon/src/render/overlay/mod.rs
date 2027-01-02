use std::time::Instant;

use neon_render::{CommandEncoder, Device, TextureView};
use neon_ui::{Area, Context, Event, Id, Order, Rect, pos2, vec2};
use neon_ui_render::UiRenderer;

use crate::{
    feature, menu,
    render::{
        RenderError,
        gpu::{FORMAT, Surface},
    },
    ui::{animation, font, notifications, theme},
};

pub(super) struct Overlay {
    renderer: UiRenderer,
    context: Context,
    start: Instant,
    last_frame: Instant,
}

impl Overlay {
    pub fn new(device: &Device) -> Result<Self, RenderError> {
        let now = Instant::now();

        Ok(Self {
            renderer: UiRenderer::new(device, FORMAT)?,
            context: Context::new(font::load()?),
            start: now,
            last_frame: now,
        })
    }

    pub fn prepare(
        &mut self,
        device: &Device,
        surface: Surface,
        events: Vec<Event>,
    ) -> Result<bool, RenderError> {
        let now = Instant::now();
        let delta_ms = now.duration_since(self.last_frame).as_secs_f32() * 1000.0;

        self.last_frame = now;
        animation::set_delta(delta_ms);
        theme::update();

        let [width, height] = surface.extent;

        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width as f32, height as f32));

        self.context
            .begin_frame(screen, self.start.elapsed().as_secs_f64(), Vec::new());

        Area::new(Id::new("neon hud"))
            .order(Order::Background)
            .interactable(false)
            .fixed_pos(screen.min)
            .show(&mut self.context, feature::overlay);

        Area::new(Id::new("neon menu"))
            .order(Order::Foreground)
            .interactable(false)
            .fixed_pos(screen.min)
            .show(&mut self.context, |ui| menu::show(ui.painter(), &events));

        Area::new(Id::new("neon notifications"))
            .order(Order::Foreground)
            .interactable(false)
            .fixed_pos(screen.min)
            .show(&mut self.context, |ui| notifications::render(ui.painter()));

        if !menu::is_open() {
            self.context.surrender_focus();
        }

        menu::INPUT.set_wants_text(menu::wants_text());

        self.context.end_frame();

        if self.context.draw_list().primitives.is_empty() {
            return Ok(false);
        }

        self.renderer.ensure_format(device, surface.format)?;
        self.renderer
            .upload_glyphs(device, self.context.glyph_store())?;
        self.renderer.prepare(
            device,
            surface.extent,
            surface.orientation,
            self.context.draw_list(),
        )?;
        self.renderer.raster_pending(device)?;

        Ok(true)
    }

    pub fn prepare_hud(&mut self, device: &Device, surface: Surface) -> Result<bool, RenderError> {
        let [width, height] = surface.extent;

        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(width as f32, height as f32));

        self.context
            .begin_frame(screen, self.start.elapsed().as_secs_f64(), Vec::new());

        Area::new(Id::new("neon game hud"))
            .order(Order::Background)
            .interactable(false)
            .fixed_pos(screen.min)
            .show(&mut self.context, feature::hud);

        self.context.end_frame();

        if self.context.draw_list().primitives.is_empty() {
            return Ok(false);
        }

        self.renderer.ensure_format(device, surface.format)?;
        self.renderer
            .upload_glyphs(device, self.context.glyph_store())?;
        self.renderer.prepare(
            device,
            surface.extent,
            surface.orientation,
            self.context.draw_list(),
        )?;
        self.renderer.raster_pending(device)?;

        Ok(true)
    }

    pub fn render(
        &mut self,
        device: &Device,
        encoder: &mut CommandEncoder<'_>,
        target: &TextureView,
        extent: [u32; 2],
    ) -> Result<(), RenderError> {
        Ok(self
            .renderer
            .render(device, encoder, target, extent, theme::blur_config())?)
    }
}
