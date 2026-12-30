use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{Options, Select, Setting, Widget};

pub struct Choice<T> {
    id: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    selected: Mutex<T>,
}

impl<T: Options> Choice<T> {
    pub const fn new(id: &'static str, name: &'static str, selected: T) -> Self {
        Self {
            id,
            name,
            description: None,
            selected: Mutex::new(selected),
        }
    }

    pub const fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    pub fn get(&self) -> T {
        *self.selected.lock()
    }

    pub fn set(&self, option: T) {
        *self.selected.lock() = option;
    }
}

impl<T: Options> Select for Choice<T> {
    fn labels(&self) -> Vec<&'static str> {
        T::ALL.iter().map(|option| option.label()).collect()
    }

    fn is_selected(&self, index: usize) -> bool {
        T::ALL.get(index) == Some(&self.get())
    }

    fn select(&self, index: usize) {
        if let Some(&option) = T::ALL.get(index) {
            self.set(option);
        }
    }

    fn display(&self) -> String {
        self.get().label().to_owned()
    }
}

impl<T: Options> Setting for Choice<T> {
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
        Widget::Choice(self)
    }

    fn save(&self) -> Value {
        json!(self.get().id())
    }

    fn load(&self, saved: &Value) -> bool {
        saved
            .as_str()
            .and_then(T::from_id)
            .map(|option| self.set(option))
            .is_some()
    }
}
