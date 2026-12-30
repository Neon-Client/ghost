use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{Options, Select, Setting, Widget};

pub struct MultiChoice<T: 'static> {
    id: &'static str,
    name: &'static str,
    description: Option<&'static str>,
    initial: &'static [T],
    required: bool,
    changed: Mutex<Option<Vec<T>>>,
}

impl<T: Options> MultiChoice<T> {
    pub const fn new(id: &'static str, name: &'static str, initial: &'static [T]) -> Self {
        Self {
            id,
            name,
            description: None,
            initial,
            required: false,
            changed: Mutex::new(None),
        }
    }

    pub const fn description(mut self, description: &'static str) -> Self {
        self.description = Some(description);
        self
    }

    pub const fn required(mut self) -> Self {
        self.required = true;
        self
    }

    pub fn contains(&self, option: T) -> bool {
        self.changed
            .lock()
            .as_deref()
            .unwrap_or(self.initial)
            .contains(&option)
    }

    pub fn selected(&self) -> Vec<T> {
        let changed = self.changed.lock();

        changed.as_deref().unwrap_or(self.initial).to_vec()
    }

    fn set_selected(&self, options: Vec<T>) {
        *self.changed.lock() = Some(options);
    }
}

impl<T: Options> Select for MultiChoice<T> {
    fn labels(&self) -> Vec<&'static str> {
        T::ALL.iter().map(|option| option.label()).collect()
    }

    fn is_selected(&self, index: usize) -> bool {
        T::ALL
            .get(index)
            .is_some_and(|&option| self.contains(option))
    }

    fn select(&self, index: usize) {
        let Some(&option) = T::ALL.get(index) else {
            return;
        };
        let mut selected = self.selected();

        if selected.contains(&option) {
            if self.required && selected.len() == 1 {
                return;
            }

            selected.retain(|&other| other != option);
        } else {
            selected.push(option);
        }

        self.set_selected(selected);
    }

    fn display(&self) -> String {
        let selected = self.selected();

        if selected.is_empty() {
            return "None".to_owned();
        }

        selected
            .iter()
            .map(|option| option.label())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

impl<T: Options> Setting for MultiChoice<T> {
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
        Widget::Multi(self)
    }

    fn save(&self) -> Value {
        let ids: Vec<_> = self.selected().into_iter().map(T::id).collect();

        json!(ids)
    }

    fn load(&self, saved: &Value) -> bool {
        let Some(ids) = saved.as_array() else {
            return false;
        };

        let selected: Vec<T> = ids
            .iter()
            .filter_map(|id| id.as_str().and_then(T::from_id))
            .collect();

        if self.required && selected.is_empty() {
            return false;
        }

        self.set_selected(selected);

        true
    }
}
