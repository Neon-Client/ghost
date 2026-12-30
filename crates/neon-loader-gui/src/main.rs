#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod font;
mod ui;

use std::{
    num::NonZeroU32,
    time::{Duration, Instant},
};

use glutin::{
    config::ConfigTemplateBuilder,
    context::{ContextApi, ContextAttributesBuilder, PossiblyCurrentContext, Version},
    display::GetGlDisplay,
    prelude::*,
    surface::{Surface, SurfaceAttributesBuilder, SwapInterval, WindowSurface},
};
use glutin_winit::{DisplayBuilder, GlWindow};
use neon_render::{
    ColorAttachment, Device, DeviceDescriptor, Orientation, RenderPassDescriptor, TextureFormat,
    external::{
        ExternalContext, ExternalLayout, ExternalRenderTarget, ExternalRenderTargetDescriptor,
        GlLoader, OpenGlContext,
    },
};
use neon_render_opengl::OpenGlBackend;
use neon_ui::{Area, Context, Id, Order, Rect, pos2, vec2};
use neon_ui_render::{BlurConfig, UiRenderer};
use raw_window_handle::HasWindowHandle;
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalSize, PhysicalPosition},
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

use crate::ui::{LoaderUi, WINDOW_HEIGHT, WINDOW_WIDTH, WindowAction};

const FORMAT: TextureFormat = TextureFormat::Rgba8Unorm;

struct GpuState {
    window: Window,
    gl_surface: Surface<WindowSurface>,
    gl_context: PossiblyCurrentContext,
    device: Device,
    renderer: UiRenderer,
    ui_context: Context,
    start: Instant,
    surface_size: [u32; 2],
}

struct App {
    gpu: Option<GpuState>,
    ui: LoaderUi,
    window_height: f32,
    resize_requested: Instant,
}

impl App {
    fn new() -> Self {
        Self {
            gpu: None,
            ui: LoaderUi::new(),
            window_height: WINDOW_HEIGHT,
            resize_requested: Instant::now(),
        }
    }

    fn init(&mut self, event_loop: &ActiveEventLoop) -> Result<(), String> {
        let window_attrs = Window::default_attributes()
            .with_title("Neon")
            .with_inner_size(LogicalSize::new(WINDOW_WIDTH, WINDOW_HEIGHT))
            .with_resizable(false)
            .with_decorations(false)
            .with_transparent(true)
            .with_visible(false);

        #[cfg(windows)]
        let window_attrs = {
            use winit::{
                dpi::PhysicalSize,
                platform::windows::{IconExtWindows, WindowAttributesExtWindows},
                window::Icon,
            };

            const ICON_RESOURCE: u16 = 1;

            let window_icon =
                Icon::from_resource(ICON_RESOURCE, None).map_err(|err| err.to_string())?;
            let taskbar_icon =
                Icon::from_resource(ICON_RESOURCE, Some(PhysicalSize::new(256, 256)))
                    .map_err(|err| err.to_string())?;

            window_attrs
                .with_window_icon(Some(window_icon))
                .with_taskbar_icon(Some(taskbar_icon))
        };

        let template = ConfigTemplateBuilder::new()
            .with_alpha_size(8)
            .with_transparency(true);
        let display_builder = DisplayBuilder::new().with_window_attributes(Some(window_attrs));

        let (window, gl_config) = display_builder
            .build(event_loop, template, |configs| {
                configs
                    .reduce(|accum, config| {
                        let transparent = config.supports_transparency().unwrap_or(false)
                            && !accum.supports_transparency().unwrap_or(false);
                        let same_transparency = config.supports_transparency().unwrap_or(false)
                            == accum.supports_transparency().unwrap_or(false);

                        if transparent
                            || (same_transparency && config.num_samples() < accum.num_samples())
                        {
                            config
                        } else {
                            accum
                        }
                    })
                    .unwrap()
            })
            .map_err(|error| format!("failed to build window: {error}"))?;

        let window = window.ok_or_else(|| "window was not created".to_owned())?;

        if let Some(monitor) = window
            .current_monitor()
            .or_else(|| event_loop.primary_monitor())
        {
            let origin = monitor.position();
            let screen = monitor.size();
            let size = window.outer_size();

            window.set_outer_position(PhysicalPosition::new(
                origin.x + (screen.width as i32 - size.width as i32) / 2,
                origin.y + (screen.height as i32 - size.height as i32) / 2,
            ));
        }

        let raw_handle = window
            .window_handle()
            .map_err(|error| format!("missing window handle: {error}"))?
            .as_raw();

        let gl_display = gl_config.display();
        let context_attrs = ContextAttributesBuilder::new()
            .with_context_api(ContextApi::OpenGl(Some(Version::new(3, 3))))
            .build(Some(raw_handle));

        let not_current = unsafe { gl_display.create_context(&gl_config, &context_attrs) }
            .map_err(|error| format!("failed to create OpenGL context: {error}"))?;
        let attrs = window
            .build_surface_attributes(SurfaceAttributesBuilder::new())
            .map_err(|error| format!("failed to build surface attributes: {error}"))?;

        let gl_surface = unsafe { gl_display.create_window_surface(&gl_config, &attrs) }
            .map_err(|error| format!("failed to create window surface: {error}"))?;

        let gl_context = not_current
            .make_current(&gl_surface)
            .map_err(|error| format!("failed to make OpenGL context current: {error}"))?;

        let _ = gl_surface
            .set_swap_interval(&gl_context, SwapInterval::Wait(NonZeroU32::new(1).unwrap()));

        let loader: GlLoader = Box::new(move |name| gl_display.get_proc_address(name));

        let device = Device::new::<OpenGlBackend>(
            ExternalContext::OpenGl(OpenGlContext { loader }),
            &DeviceDescriptor::default(),
        )
        .map_err(|error| format!("failed to create neon-render device: {error}"))?;

        let renderer = UiRenderer::new(&device, FORMAT)
            .map_err(|error| format!("failed to create UiRenderer: {error}"))?;
        let fonts = font::load().map_err(|error| format!("failed to load fonts: {error}"))?;

        let initial_size = window.inner_size();

        self.gpu = Some(GpuState {
            window,
            gl_surface,
            gl_context,
            device,
            renderer,
            ui_context: Context::new(fonts),
            start: Instant::now(),
            surface_size: [initial_size.width, initial_size.height],
        });

        Ok(())
    }

    fn render(&mut self) {
        self.ui.tick();

        let Some(gpu) = &mut self.gpu else {
            return;
        };

        const RESIZE_RETRY: Duration = Duration::from_millis(250);

        let target_h = self.ui.desired_height();
        let current_h = gpu.window.inner_size().height as f32 / gpu.window.scale_factor() as f32;
        let target_changed = (target_h - self.window_height).abs() > 0.5;

        let size_mismatch = (target_h - current_h).abs() > 0.5;

        if target_changed || (size_mismatch && self.resize_requested.elapsed() >= RESIZE_RETRY) {
            self.window_height = target_h;
            self.resize_requested = Instant::now();

            let new_size = LogicalSize::new(WINDOW_WIDTH, target_h);

            if target_h > current_h {
                gpu.window.set_max_inner_size(Some(new_size));
                gpu.window.set_min_inner_size(Some(new_size));
            } else {
                gpu.window.set_min_inner_size(Some(new_size));
                gpu.window.set_max_inner_size(Some(new_size));
            }

            if let Some(physical) = gpu.window.request_inner_size(new_size)
                && let (Some(w), Some(h)) = (
                    NonZeroU32::new(physical.width),
                    NonZeroU32::new(physical.height),
                )
            {
                gpu.gl_surface.resize(&gpu.gl_context, w, h);
                gpu.surface_size = [physical.width, physical.height];
            }
        }

        let size = gpu.window.inner_size();

        if size.width == 0 || size.height == 0 {
            return;
        }

        if [size.width, size.height] != gpu.surface_size
            && let (Some(w), Some(h)) = (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
        {
            gpu.gl_surface.resize(&gpu.gl_context, w, h);
            gpu.surface_size = [size.width, size.height];
        }

        let scale = gpu.window.scale_factor() as f32;
        let logical_w = size.width as f32 / scale;
        let logical_h = size.height as f32 / scale;
        let screen =
            Rect::from_min_size(pos2(0.0, 0.0), vec2(size.width as f32, size.height as f32));

        gpu.ui_context
            .begin_frame(screen, gpu.start.elapsed().as_secs_f64(), Vec::new());

        Area::new(Id::new("neon loader gui"))
            .order(Order::Foreground)
            .interactable(false)
            .fixed_pos(screen.min)
            .show(&mut gpu.ui_context, |ui| {
                let mut painter = ui.painter();

                self.ui.render(&mut painter, logical_w, logical_h, scale);
            });

        gpu.ui_context.end_frame();

        let extent = [size.width, size.height];

        let _ = gpu.renderer.ensure_format(&gpu.device, FORMAT);

        let _ = gpu
            .renderer
            .upload_glyphs(&gpu.device, gpu.ui_context.glyph_store());

        let _ = gpu.renderer.prepare(
            &gpu.device,
            extent,
            Orientation::Upright,
            gpu.ui_context.draw_list(),
        );

        if let Ok(target) =
            gpu.device
                .wrap_external_render_target(&ExternalRenderTargetDescriptor {
                    initial_layout: ExternalLayout::General,
                    final_layout: ExternalLayout::General,
                    ..ExternalRenderTargetDescriptor::new(
                        ExternalRenderTarget::OpenGl { framebuffer: 0 },
                        size.width,
                        size.height,
                        FORMAT,
                    )
                })
            && let Ok(mut encoder) = gpu.device.create_command_encoder()
        {
            if let Ok(pass) = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("clear transparent"),
                ..RenderPassDescriptor::new(&[ColorAttachment::clear_store(
                    &target,
                    [0.0, 0.0, 0.0, 0.0],
                )])
            }) {
                drop(pass);
            }

            let _ = gpu.renderer.raster_pending(&gpu.device);

            let _ = gpu.renderer.render(
                &gpu.device,
                &mut encoder,
                &target,
                extent,
                BlurConfig::default(),
            );

            let _ = encoder.submit();
        }

        let _ = gpu.gl_surface.swap_buffers(&gpu.gl_context);
    }
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.gpu.is_none() {
            if let Err(error) = self.init(event_loop) {
                log::error!("{error}");
                event_loop.exit();

                return;
            }

            self.render();

            if let Some(gpu) = &self.gpu {
                gpu.window.set_visible(true);
            }
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),

            WindowEvent::Resized(size) => {
                if let Some(gpu) = &mut self.gpu
                    && let (Some(w), Some(h)) =
                        (NonZeroU32::new(size.width), NonZeroU32::new(size.height))
                {
                    gpu.gl_surface.resize(&gpu.gl_context, w, h);
                    gpu.surface_size = [size.width, size.height];
                }
            }

            WindowEvent::CursorMoved { position, .. } => {
                if let Some(gpu) = &self.gpu {
                    let scale = gpu.window.scale_factor() as f32;

                    self.ui
                        .update_mouse(position.x as f32 / scale, position.y as f32 / scale);
                    gpu.window.request_redraw();
                }
            }

            WindowEvent::CursorLeft { .. } => {
                self.ui.update_mouse(-1.0, -1.0);

                if let Some(gpu) = &self.gpu {
                    gpu.window.request_redraw();
                }
            }

            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                if let Some(gpu) = &self.gpu {
                    let size = gpu.window.inner_size();
                    let scale = gpu.window.scale_factor() as f32;

                    let w = size.width as f32 / scale;
                    let h = size.height as f32 / scale;
                    let mouse = self.ui.mouse();

                    let action = self.ui.on_mouse_down(mouse[0], mouse[1], w, h);

                    match action {
                        WindowAction::None => {}

                        WindowAction::Drag => {
                            let _ = gpu.window.drag_window();
                        }

                        WindowAction::Minimize => gpu.window.set_minimized(true),
                        WindowAction::Close => event_loop.exit(),
                    }

                    gpu.window.request_redraw();
                }
            }

            WindowEvent::MouseInput {
                state: ElementState::Released,
                button: MouseButton::Left,
                ..
            } => {
                self.ui.on_mouse_up();
            }

            WindowEvent::RedrawRequested => {
                self.render();
            }

            _ => {}
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        let interval = if self.ui.is_animating() {
            Duration::from_millis(16)
        } else {
            Duration::from_millis(50)
        };

        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + interval));

        if let Some(gpu) = &self.gpu {
            gpu.window.request_redraw();
        }
    }
}

fn main() {
    env_logger::Builder::new()
        .filter_level(if cfg!(debug_assertions) {
            log::LevelFilter::Debug
        } else {
            log::LevelFilter::Info
        })
        .filter_module("sctk_adwaita", log::LevelFilter::Off)
        .init();

    let Ok(event_loop) = EventLoop::new() else {
        log::error!("Failed to create event loop");
        return;
    };

    let mut app = App::new();

    if let Err(error) = event_loop.run_app(&mut app) {
        log::error!("Loader GUI error: {error}");
    }
}
