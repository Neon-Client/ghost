use neon_ui_render::pack_color;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hsva {
    pub h: f32,
    pub s: f32,
    pub v: f32,
    pub a: f32,
}

impl Color {
    pub const TRANSPARENT: Self = Self::rgba(0, 0, 0, 0);
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(red: u8, green: u8, blue: u8) -> Self {
        Self([red, green, blue, 255])
    }

    pub const fn rgba(red: u8, green: u8, blue: u8, alpha: u8) -> Self {
        Self([red, green, blue, alpha])
    }

    pub fn from_hex(text: &str) -> Option<Self> {
        let hex = text.trim().trim_start_matches('#');

        if hex.len() != 6 {
            return None;
        }

        let red = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let green = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let blue = u8::from_str_radix(&hex[4..6], 16).ok()?;

        Some(Self::rgb(red, green, blue))
    }

    pub const fn from_black_alpha(alpha: u8) -> Self {
        Self([0, 0, 0, alpha])
    }

    pub const fn from_array(array: [u8; 4]) -> Self {
        Self(array)
    }

    pub const fn to_array(self) -> [u8; 4] {
        self.0
    }

    pub const fn alpha(self) -> u8 {
        self.0[3]
    }

    pub fn packed(self) -> u32 {
        pack_color(self.0)
    }

    pub fn gamma_multiply(self, factor: f32) -> Self {
        let [red, green, blue, alpha] = self.0;

        Self([
            red,
            green,
            blue,
            (f32::from(alpha) * factor.clamp(0.0, 1.0)).round() as u8,
        ])
    }

    pub fn lerp_to_gamma(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let mut result = [0; 4];

        for (index, channel) in result.iter_mut().enumerate() {
            let from = f32::from(self.0[index]);
            let to = f32::from(other.0[index]);

            *channel = (from + (to - from) * amount).round() as u8;
        }

        Self(result)
    }
}

impl Hsva {
    pub fn new(h: f32, s: f32, v: f32, a: f32) -> Self {
        Self { h, s, v, a }
    }
}

impl From<Color> for Hsva {
    fn from(color: Color) -> Self {
        let [red, green, blue, alpha] = color.0.map(|channel| f32::from(channel) / 255.0);

        let max = red.max(green).max(blue);
        let min = red.min(green).min(blue);

        let delta = max - min;

        let hue = if delta <= f32::EPSILON {
            0.0
        } else if max == red {
            ((green - blue) / delta).rem_euclid(6.0) / 6.0
        } else if max == green {
            ((blue - red) / delta + 2.0) / 6.0
        } else {
            ((red - green) / delta + 4.0) / 6.0
        };
        let saturation = if max <= f32::EPSILON {
            0.0
        } else {
            delta / max
        };

        Self::new(hue, saturation, max, alpha)
    }
}

impl From<Hsva> for Color {
    fn from(hsva: Hsva) -> Self {
        let hue = hsva.h.rem_euclid(1.0) * 6.0;
        let chroma = hsva.v * hsva.s;

        let secondary = chroma * (1.0 - (hue % 2.0 - 1.0).abs());
        let offset = hsva.v - chroma;
        let (red, green, blue) = match hue as u32 {
            0 => (chroma, secondary, 0.0),
            1 => (secondary, chroma, 0.0),
            2 => (0.0, chroma, secondary),
            3 => (0.0, secondary, chroma),
            4 => (secondary, 0.0, chroma),
            _ => (chroma, 0.0, secondary),
        };
        let byte = |value: f32| ((value + offset).clamp(0.0, 1.0) * 255.0).round() as u8;

        Self([
            byte(red),
            byte(green),
            byte(blue),
            (hsva.a.clamp(0.0, 1.0) * 255.0).round() as u8,
        ])
    }
}
