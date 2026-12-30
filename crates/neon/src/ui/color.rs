use neon_ui::Color;

pub trait Rgba: Sized {
    fn red(self) -> i32;

    fn green(self) -> i32;

    fn blue(self) -> i32;

    fn alpha_i(self) -> i32;

    fn with_alpha(self, alpha: i32) -> Self;

    fn multiply(self, factor: f32) -> Self;

    fn add_rgb(self, value: f32) -> Self;

    fn mix(self, other: Self, weight: f32) -> Self;

    fn luma(self) -> i32;

    fn hex(self) -> String;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Oklab {
    pub lightness: f64,
    pub a: f64,
    pub b: f64,
}

impl Rgba for Color {
    fn red(self) -> i32 {
        i32::from(self.0[0])
    }

    fn green(self) -> i32 {
        i32::from(self.0[1])
    }

    fn blue(self) -> i32 {
        i32::from(self.0[2])
    }

    fn alpha_i(self) -> i32 {
        i32::from(self.0[3])
    }

    fn with_alpha(self, alpha: i32) -> Self {
        let [red, green, blue, _] = self.0;

        Color::rgba(red, green, blue, channel(alpha))
    }

    fn multiply(self, factor: f32) -> Self {
        let scale = |value: u8| channel((f32::from(value) * factor) as i32);
        let [red, green, blue, alpha] = self.0;

        Color::rgba(scale(red), scale(green), scale(blue), alpha)
    }

    fn add_rgb(self, value: f32) -> Self {
        let add = |channel_value: u8| channel((f32::from(channel_value) + value) as i32);
        let [red, green, blue, alpha] = self.0;

        Color::rgba(add(red), add(green), add(blue), alpha)
    }

    fn mix(self, other: Self, weight: f32) -> Self {
        if weight <= 0.0 {
            return self;
        }

        if weight >= 1.0 {
            return other;
        }

        let alpha = (self.alpha_i() as f32 + (other.alpha_i() - self.alpha_i()) as f32 * weight)
            .round() as i32;

        Oklab::from(self)
            .mix(Oklab::from(other), f64::from(weight))
            .color(alpha)
    }

    fn luma(self) -> i32 {
        self.red() * 299 + self.green() * 587 + self.blue() * 114
    }

    fn hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.0[0], self.0[1], self.0[2])
    }
}

impl Oklab {
    pub fn color(self, alpha: i32) -> Color {
        let l = self.lightness + 0.3963377774 * self.a + 0.2158037573 * self.b;
        let m = self.lightness - 0.1055613458 * self.a - 0.0638541728 * self.b;
        let s = self.lightness - 0.0894841775 * self.a - 1.2914855480 * self.b;

        let (l, m, s) = (l * l * l, m * m * m, s * s * s);

        Color::rgba(
            to_srgb(4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s),
            to_srgb(-1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s),
            to_srgb(-0.0041960863 * l - 0.7034186147 * m + 1.7076147010 * s),
            channel(alpha),
        )
    }

    fn mix(self, other: Self, weight: f64) -> Self {
        let t = weight.clamp(0.0, 1.0);

        Self {
            lightness: self.lightness + (other.lightness - self.lightness) * t,
            a: self.a + (other.a - self.a) * t,
            b: self.b + (other.b - self.b) * t,
        }
    }
}

impl From<Color> for Oklab {
    fn from(color: Color) -> Self {
        let r = to_linear(f64::from(color.0[0]) / 255.0);
        let g = to_linear(f64::from(color.0[1]) / 255.0);
        let b = to_linear(f64::from(color.0[2]) / 255.0);

        let l = (0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b).cbrt();
        let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
        let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();

        Self {
            lightness: 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
            a: 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
            b: 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
        }
    }
}

pub const fn rgb(red: i32, green: i32, blue: i32) -> Color {
    Color::rgb(red as u8, green as u8, blue as u8)
}

pub const fn rgba(red: i32, green: i32, blue: i32, alpha: i32) -> Color {
    Color::rgba(red as u8, green as u8, blue as u8, clamp_alpha(alpha))
}

pub fn hsb(hue: f32, saturation: f32, brightness: f32) -> Color {
    let byte = |value: f32| (value * 255.0 + 0.5) as i32;

    if saturation == 0.0 {
        let value = channel(byte(brightness));

        return Color::rgb(value, value, value);
    }

    let h = (hue - hue.floor()) * 6.0;
    let f = h - h.floor();
    let p = brightness * (1.0 - saturation);
    let q = brightness * (1.0 - saturation * f);
    let t = brightness * (1.0 - saturation * (1.0 - f));

    let (red, green, blue) = match h as i32 {
        0 => (brightness, t, p),
        1 => (q, brightness, p),
        2 => (p, brightness, t),
        3 => (p, q, brightness),
        4 => (t, p, brightness),
        5 => (brightness, p, q),
        _ => (0.0, 0.0, 0.0),
    };

    Color::rgb(
        channel(byte(red)),
        channel(byte(green)),
        channel(byte(blue)),
    )
}

pub fn hsb_i(hue: i32, saturation: i32, brightness: i32) -> Color {
    hsb(
        hue as f32 / 255.0,
        saturation as f32 / 255.0,
        brightness as f32 / 255.0,
    )
}

pub fn hsba_i(hue: i32, saturation: i32, brightness: i32, alpha: i32) -> Color {
    hsb_i(hue, saturation, brightness).with_alpha(alpha)
}

pub fn to_hsb(color: Color) -> [f32; 3] {
    let [red, green, blue] = [color.red(), color.green(), color.blue()];

    let max = red.max(green).max(blue);
    let min = red.min(green).min(blue);
    let brightness = max as f32 / 255.0;

    let saturation = if max != 0 {
        (max - min) as f32 / max as f32
    } else {
        0.0
    };

    if saturation == 0.0 {
        return [0.0, saturation, brightness];
    }

    let span = (max - min) as f32;
    let red_c = (max - red) as f32 / span;
    let green_c = (max - green) as f32 / span;
    let blue_c = (max - blue) as f32 / span;

    let hue = if red == max {
        blue_c - green_c
    } else if green == max {
        2.0 + red_c - blue_c
    } else {
        4.0 + green_c - red_c
    } / 6.0;

    [
        if hue < 0.0 { hue + 1.0 } else { hue },
        saturation,
        brightness,
    ]
}

pub fn parse_hex(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#')?;
    let nibble = |index: usize| {
        digits[index..=index]
            .chars()
            .next()
            .and_then(|digit| digit.to_digit(16))
    };

    match digits.len() {
        3 => Some(Color::rgb(
            (nibble(0)? * 17) as u8,
            (nibble(1)? * 17) as u8,
            (nibble(2)? * 17) as u8,
        )),

        6 => {
            let value = u32::from_str_radix(digits, 16).ok()?;

            Some(Color::rgb(
                (value >> 16) as u8,
                (value >> 8) as u8,
                value as u8,
            ))
        }

        _ => None,
    }
}

const fn clamp_alpha(alpha: i32) -> u8 {
    if alpha < 0 {
        0
    } else if alpha > 255 {
        255
    } else {
        alpha as u8
    }
}

fn channel(value: i32) -> u8 {
    value.clamp(0, 255) as u8
}

fn to_linear(value: f64) -> f64 {
    if value <= 0.04045 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}

fn to_srgb(value: f64) -> u8 {
    let value = value.clamp(0.0, 1.0);
    let srgb = if value <= 0.0031308 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    };

    (srgb * 255.0).round() as u8
}
