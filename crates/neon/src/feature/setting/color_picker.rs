use neon_ui::Color;
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{Setting, Widget};

pub struct ColorPicker {
    id: &'static str,
    name: &'static str,
    value: Mutex<Color>,
}

impl ColorPicker {
    pub const fn new(id: &'static str, name: &'static str, value: Color) -> Self {
        Self {
            id,
            name,
            value: Mutex::new(value),
        }
    }

    pub fn get(&self) -> Color {
        *self.value.lock()
    }

    pub fn set(&self, color: Color) {
        *self.value.lock() = color;
    }
}

impl Setting for ColorPicker {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn widget(&self) -> Widget<'_> {
        Widget::Color(self)
    }

    fn save(&self) -> Value {
        json!(self.get().to_array())
    }

    fn load(&self, saved: &Value) -> bool {
        serde_json::from_value::<[u8; 4]>(saved.clone())
            .ok()
            .map(|[red, green, blue, alpha]| self.set(Color::rgba(red, green, blue, alpha)))
            .is_some()
    }
}
