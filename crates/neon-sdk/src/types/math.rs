use std::ops::{Add, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec3 {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Aabb {
    pub min: Vec3,
    pub max: Vec3,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rotation {
    pub yaw: f32,
    pub pitch: f32,
}

impl Vec3 {
    pub const ZERO: Self = Self {
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    pub fn length(self) -> f64 {
        self.length_squared().sqrt()
    }

    pub fn length_squared(self) -> f64 {
        self.x * self.x + self.y * self.y + self.z * self.z
    }

    pub fn horizontal_length(self) -> f64 {
        self.horizontal_length_squared().sqrt()
    }

    pub fn horizontal_length_squared(self) -> f64 {
        self.x * self.x + self.z * self.z
    }

    pub fn distance(self, other: Self) -> f64 {
        self.distance_squared(other).sqrt()
    }

    pub fn distance_squared(self, other: Self) -> f64 {
        (other - self).length_squared()
    }

    pub fn horizontal_distance(self, other: Self) -> f64 {
        (other - self).horizontal_length()
    }

    pub fn horizontal_distance_squared(self, other: Self) -> f64 {
        (other - self).horizontal_length_squared()
    }

    pub fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y + self.z * other.z
    }

    pub fn scale(self, factor: f64) -> Self {
        Self {
            x: self.x * factor,
            y: self.y * factor,
            z: self.z * factor,
        }
    }

    pub fn normalized(self) -> Self {
        let len = self.length();

        if len <= 1e-12 {
            Self::ZERO
        } else {
            self.scale(1.0 / len)
        }
    }

    pub fn with_y(self, y: f64) -> Self {
        Self { y, ..self }
    }

    pub fn lerp(self, other: Self, progress: f64) -> Self {
        Self {
            x: self.x + (other.x - self.x) * progress,
            y: self.y + (other.y - self.y) * progress,
            z: self.z + (other.z - self.z) * progress,
        }
    }
}

impl Add for Vec3 {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self {
            x: self.x + other.x,
            y: self.y + other.y,
            z: self.z + other.z,
        }
    }
}

impl Sub for Vec3 {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self {
            x: self.x - other.x,
            y: self.y - other.y,
            z: self.z - other.z,
        }
    }
}

impl Neg for Vec3 {
    type Output = Self;

    fn neg(self) -> Self {
        Self {
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }
}

impl Mul<f64> for Vec3 {
    type Output = Self;

    fn mul(self, factor: f64) -> Self {
        self.scale(factor)
    }
}

impl Rotation {
    pub const ZERO: Self = Self {
        yaw: 0.0,
        pitch: 0.0,
    };

    pub const fn new(yaw: f32, pitch: f32) -> Self {
        Self { yaw, pitch }
    }

    pub fn to(from: Vec3, to: Vec3) -> Self {
        let delta = to - from;
        let horizontal = delta.horizontal_length();

        Self {
            yaw: (-delta.x).atan2(delta.z).to_degrees() as f32,
            pitch: (-delta.y).atan2(horizontal).to_degrees() as f32,
        }
    }

    pub fn look_vector(self) -> Vec3 {
        let (yaw_sin, yaw_cos) = f64::from(self.yaw).to_radians().sin_cos();
        let (pitch_sin, pitch_cos) = f64::from(self.pitch).to_radians().sin_cos();

        Vec3 {
            x: -yaw_sin * pitch_cos,
            y: -pitch_sin,
            z: yaw_cos * pitch_cos,
        }
    }

    pub fn delta_to(self, target: Self) -> Self {
        Self {
            yaw: wrap_degrees(target.yaw - self.yaw),
            pitch: (target.pitch - self.pitch).clamp(-180.0, 180.0),
        }
    }

    pub fn fov_to(self, target: Self) -> f32 {
        let delta = self.delta_to(target);

        delta.yaw.hypot(delta.pitch)
    }

    pub fn clamp_pitch(self) -> Self {
        Self {
            yaw: self.yaw,
            pitch: self.pitch.clamp(-90.0, 90.0),
        }
    }
}

impl Aabb {
    pub fn around(feet: Vec3, size: Size) -> Self {
        let half = f64::from(size.width) / 2.0;

        Self {
            min: Vec3 {
                x: feet.x - half,
                y: feet.y,
                z: feet.z - half,
            },
            max: Vec3 {
                x: feet.x + half,
                y: feet.y + f64::from(size.height),
                z: feet.z + half,
            },
        }
    }

    pub fn offset(self, by: Vec3) -> Self {
        Self {
            min: self.min + by,
            max: self.max + by,
        }
    }

    pub fn inflate(self, amount: f64) -> Self {
        let delta = Vec3 {
            x: amount,
            y: amount,
            z: amount,
        };

        Self {
            min: self.min - delta,
            max: self.max + delta,
        }
    }

    pub fn stretch(self, by: Vec3) -> Self {
        let stretched = self.offset(by);

        self.union(stretched)
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            min: Vec3 {
                x: self.min.x.min(other.min.x),
                y: self.min.y.min(other.min.y),
                z: self.min.z.min(other.min.z),
            },
            max: Vec3 {
                x: self.max.x.max(other.max.x),
                y: self.max.y.max(other.max.y),
                z: self.max.z.max(other.max.z),
            },
        }
    }

    pub fn center(self) -> Vec3 {
        self.min.lerp(self.max, 0.5)
    }

    pub fn intersects(self, other: Self) -> bool {
        self.min.x < other.max.x
            && self.max.x > other.min.x
            && self.min.y < other.max.y
            && self.max.y > other.min.y
            && self.min.z < other.max.z
            && self.max.z > other.min.z
    }

    pub fn closest_point(self, point: Vec3) -> Vec3 {
        Vec3 {
            x: point.x.clamp(self.min.x, self.max.x),
            y: point.y.clamp(self.min.y, self.max.y),
            z: point.z.clamp(self.min.z, self.max.z),
        }
    }

    pub fn distance_squared(self, point: Vec3) -> f64 {
        point.distance_squared(self.closest_point(point))
    }

    pub fn ray_entry(self, from: Vec3, to: Vec3) -> Option<f64> {
        let mut near = 0.0_f64;
        let mut far = 1.0_f64;

        for (start, end, low, high) in [
            (from.x, to.x, self.min.x, self.max.x),
            (from.y, to.y, self.min.y, self.max.y),
            (from.z, to.z, self.min.z, self.max.z),
        ] {
            let delta = end - start;

            if delta == 0.0 {
                if start < low || start > high {
                    return None;
                }

                continue;
            }

            let (entry, exit) = ((low - start) / delta, (high - start) / delta);

            near = near.max(entry.min(exit));
            far = far.min(entry.max(exit));

            if near > far {
                return None;
            }
        }

        Some(near)
    }
}

pub fn wrap_degrees(mut degrees: f32) -> f32 {
    degrees %= 360.0;

    if degrees >= 180.0 {
        degrees -= 360.0;
    }

    if degrees < -180.0 {
        degrees += 360.0;
    }

    degrees
}

pub fn mouse_gcd(sensitivity: f32) -> f32 {
    let f = sensitivity.clamp(0.0, 1.0) * 0.6 + 0.2;

    f * f * f * 8.0 * 0.15
}

pub fn horizontal_basis(yaw_degrees: f32) -> (f64, f64) {
    f64::from(yaw_degrees).to_radians().sin_cos()
}
