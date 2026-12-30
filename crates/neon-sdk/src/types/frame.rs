use super::Vec3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    pub position: Vec3,
    pub view_projection: [f32; 16],
    pub partial_tick: f32,
    pub third_person: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimerStep {
    pub ticks: i32,
    pub partial_tick: f32,
}

impl Camera {
    pub fn project(&self, point: Vec3) -> Option<[f32; 2]> {
        let x = (point.x - self.position.x) as f32;
        let y = (point.y - self.position.y) as f32;
        let z = (point.z - self.position.z) as f32;
        let matrix = &self.view_projection;

        let cx = matrix[0] * x + matrix[4] * y + matrix[8] * z + matrix[12];
        let cy = matrix[1] * x + matrix[5] * y + matrix[9] * z + matrix[13];
        let cw = matrix[3] * x + matrix[7] * y + matrix[11] * z + matrix[15];

        if cw <= 0.001 {
            return None;
        }

        Some([cx / cw, cy / cw])
    }
}
