use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use crate::feature::{Setting, Widget};

pub struct Toggle {
    id: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    value: AtomicBool,
}

impl Toggle {
    pub const fn new(id: &'static str, name: &'static str, value: bool) -> Self {
        Self {
            id,
            name,
            description: None,
            value: AtomicBool::new(value),
        }
    }

    pub const fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    pub fn get(&self) -> bool {
        self.value.load(Ordering::SeqCst)
    }

    pub fn set(&self, value: bool) {
        self.value.store(value, Ordering::SeqCst);
    }
}

impl Setting for Toggle {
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
        Widget::Toggle(self)
    }

    fn save(&self) -> Value {
        json!(self.get())
    }

    fn load(&self, saved: &Value) -> bool {
        saved.as_bool().map(|value| self.set(value)).is_some()
    }
}
