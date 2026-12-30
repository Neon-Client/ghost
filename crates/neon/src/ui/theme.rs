use std::sync::LazyLock;

use neon_ui::Color;
use neon_ui_render::{BlurConfig, BlurKind};
use parking_lot::Mutex;

use crate::{
    feature::{
        self,
        visual::{
            interface::{ColorScheme, GradientStyle, InterfaceFeature},
            post_process::PostProcessFeature,
        },
    },
    ui::{
        animation,
        color::{Oklab, Rgba, hsb_i, rgb},
    },
};

const NEON_FIRST: Color = rgb(252, 73, 190);
const NEON_SECOND: Color = rgb(73, 151, 252);

pub static ACCENTS: LazyLock<Accents> = LazyLock::new(|| Accents {
    emerald: hsb_i(113, 232, 185),
    mint: hsb_i(135, 200, 220),
    violet: hsb_i(183, 160, 246),
    indigo: hsb_i(195, 210, 200),
    rose: hsb_i(248, 189, 244),
    coral: hsb_i(5, 190, 255),
    amber: hsb_i(27, 244, 245),
    saffron: hsb_i(15, 255, 230),
    blue: hsb_i(154, 194, 246),
    cyan: hsb_i(140, 160, 255),
    white: Color::WHITE,
});

static THEME: LazyLock<Mutex<Theme>> = LazyLock::new(|| {
    Mutex::new(Theme {
        accent: ACCENTS.blue,
        selected: ACCENTS.blue,
        first: NEON_FIRST,
        second: NEON_SECOND,
        global_second: NEON_SECOND,
        classic: false,
        blur: BlurConfig::default(),
        shadow_enabled: true,
        shadow_radius: 10.0,
        shadow_strength: 1.0,
        last_tick: 0,
    })
});

pub struct Accents {
    pub emerald: Color,
    pub mint: Color,
    pub violet: Color,
    pub indigo: Color,
    pub rose: Color,
    pub coral: Color,
    pub amber: Color,
    pub saffron: Color,
    pub blue: Color,
    pub cyan: Color,
    pub white: Color,
}

struct Theme {
    accent: Color,
    selected: Color,
    first: Color,
    second: Color,
    global_second: Color,
    classic: bool,
    blur: BlurConfig,
    shadow_enabled: bool,
    shadow_radius: f32,
    shadow_strength: f32,
    last_tick: u64,
}

impl Theme {
    fn tick(&mut self) {
        let interface = feature::with::<InterfaceFeature, _>(|interface| {
            (
                interface.color_scheme.get(),
                interface.gradient_style.get() == GradientStyle::Classic,
                interface.first_color.get(),
                interface.second_color.get(),
                interface.rainbow_saturation.get(),
                interface.rainbow_speed.get(),
            )
        });
        let scheme = interface.map_or(ColorScheme::GlobalAccent, |(scheme, ..)| scheme);

        self.classic = interface.is_some_and(|(_, classic, ..)| classic);
        self.global_second = self
            .global_second
            .mix(accent_second(self.selected), 0.35)
            .multiply(1.3);

        match (scheme, interface) {
            (ColorScheme::Custom, Some((_, _, first, second, ..))) => {
                self.first = first;
                self.second = second;
            }

            (ColorScheme::Rainbow, Some((_, _, _, _, saturation, speed))) => {
                let time = animation::wall_millis() as f64 * speed;

                self.first = rainbow(time, 0, saturation);
                self.second = rainbow(time, 1000, saturation);
            }

            (ColorScheme::Neon, _) => {
                self.first = NEON_FIRST;
                self.second = NEON_SECOND;
            }

            _ => {
                self.first = self.accent;
                self.second = self.global_second;
            }
        }

        if let Some((blur, shadow_enabled, shadow_radius, shadow_strength)) =
            feature::with_enabled::<PostProcessFeature, _>(|post| {
                let blur_radius = post.blur_radius.get();
                let shadow_radius = post.shadow_radius.get();

                (
                    BlurConfig {
                        enabled: post.blur_enabled.get() && blur_radius > 0.0,
                        kind: post.blur_mode.get().kind(),
                        radius: blur_radius,
                    },
                    post.shadow_enabled.get() && shadow_radius > 0.0,
                    shadow_radius,
                    post.shadow_strength.get(),
                )
            })
        {
            self.blur = blur;
            self.shadow_enabled = shadow_enabled;
            self.shadow_radius = shadow_radius;
            self.shadow_strength = shadow_strength;
        } else {
            self.blur = BlurConfig {
                enabled: false,
                kind: BlurKind::Gaussian,
                radius: 0.0,
            };
            self.shadow_enabled = false;
            self.shadow_radius = 0.0;
            self.shadow_strength = 1.0;
        }

        if self.accent != self.selected {
            let next = self.accent.mix(self.selected, 0.35);

            self.accent = if next == self.accent {
                self.selected
            } else {
                next
            };
        }
    }
}

pub fn update() {
    let now = animation::millis();
    let mut theme = THEME.lock();

    const TICK_MS: u64 = 50;

    if theme.last_tick == 0 || now.saturating_sub(theme.last_tick) > TICK_MS * 20 {
        theme.last_tick = now;
        theme.tick();

        return;
    }

    while now - theme.last_tick >= TICK_MS {
        theme.last_tick += TICK_MS;
        theme.tick();
    }
}

pub fn accent() -> Color {
    THEME.lock().accent
}

pub fn selected_accent() -> Color {
    THEME.lock().selected
}

pub fn select_accent(color: Color) {
    THEME.lock().selected = color.with_alpha(255);
}

pub fn first() -> Color {
    THEME.lock().first
}

pub fn second() -> Color {
    THEME.lock().second
}

pub fn classic_gradient() -> bool {
    THEME.lock().classic
}

pub fn blur_config() -> BlurConfig {
    THEME.lock().blur
}

pub fn blur_enabled() -> bool {
    THEME.lock().blur.enabled
}

pub fn shadow_enabled() -> bool {
    THEME.lock().shadow_enabled
}

pub fn shadow_radius() -> f32 {
    THEME.lock().shadow_radius
}

pub fn shadow_strength() -> f32 {
    THEME.lock().shadow_strength
}

pub fn accent_second(selected: Color) -> Color {
    let accents = &*ACCENTS;

    if selected == accents.emerald {
        accents.mint
    } else if selected == accents.violet {
        accents.indigo
    } else if selected == accents.rose {
        accents.coral
    } else if selected == accents.amber {
        accents.saffron
    } else if selected == accents.white || selected == rgb(251, 251, 251) {
        rgb(35, 35, 35)
    } else {
        accents.cyan
    }
}

pub fn rainbow(scaled_time: f64, delay: i32, saturation: f32) -> Color {
    let hue = (((scaled_time - f64::from(delay)) / 20.0).ceil() % 360.0).to_radians();
    let saturation = f64::from(saturation);
    let chroma = 0.19 * saturation;

    Oklab {
        lightness: 0.9 - 0.2 * saturation,
        a: chroma * hue.cos(),
        b: chroma * hue.sin(),
    }
    .color(255)
}
