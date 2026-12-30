use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{Setting, Widget};

pub struct Text {
    id: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    value: Mutex<String>,
}

#[expect(dead_code, reason = "no feature uses a text setting yet")]
impl Text {
    pub const fn new(id: &'static str, name: &'static str) -> Self {
        Self {
            id,
            name,
            description: None,
            value: Mutex::new(String::new()),
        }
    }

    pub const fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    pub fn get(&self) -> String {
        self.value.lock().clone()
    }

    pub fn set(&self, value: String) {
        *self.value.lock() = value;
    }
}

impl Setting for Text {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn description(&self) -> Option<&'static str> {
        self.description
    }

    fn widget(&self) -> Widget<'_> {
        Widget::Text(self)
    }

    fn save(&self) -> Value {
        json!(self.get())
    }

    fn load(&self, saved: &Value) -> bool {
        saved
            .as_str()
            .map(|value| self.set(value.to_owned()))
            .is_some()
    }
}
