use std::sync::atomic::{AtomicU32, Ordering};

use neon_sdk::ItemInfo;
use parking_lot::Mutex;
use serde_json::{Value, json};

use crate::feature::{Setting, Widget};

pub struct ItemSelector {
    id: &'static str,
    name: &'static str,
    filter: fn(&ItemInfo) -> bool,
    initial: Vec<&'static str>,
    changed: Mutex<Option<Vec<String>>>,
    revision: AtomicU32,
}

impl ItemSelector {
    pub fn new(id: &'static str, name: &'static str, initial: Vec<&'static str>) -> Self {
        Self {
            id,
            name,
            filter: |_| true,
            initial,
            changed: Mutex::new(None),
            revision: AtomicU32::new(0),
        }
    }

    pub fn filter(mut self, filter: fn(&ItemInfo) -> bool) -> Self {
        self.filter = filter;
        self
    }

    pub fn accepts(&self, item: &ItemInfo) -> bool {
        (self.filter)(item)
    }

    pub fn contains(&self, id: &str) -> bool {
        match &*self.changed.lock() {
            Some(selected) => selected.iter().any(|selected| selected == id),
            None => self.initial.contains(&id),
        }
    }

    pub fn selected(&self) -> Vec<String> {
        match &*self.changed.lock() {
            Some(selected) => selected.clone(),
            None => self.initial.iter().map(|&id| id.to_owned()).collect(),
        }
    }

    pub fn revision(&self) -> u32 {
        self.revision.load(Ordering::Acquire)
    }

    pub fn toggle(&self, id: &str) {
        let mut selected = self.selected();

        match selected.iter().position(|selected| selected == id) {
            Some(index) => {
                selected.remove(index);
            }

            None => selected.push(id.to_owned()),
        }

        self.set_selected(selected);
    }

    fn set_selected(&self, selected: Vec<String>) {
        *self.changed.lock() = Some(selected);
        self.revision.fetch_add(1, Ordering::AcqRel);
    }
}

impl Setting for ItemSelector {
    fn id(&self) -> &'static str {
        self.id
    }

    fn name(&self) -> &'static str {
        self.name
    }

    fn widget(&self) -> Widget<'_> {
        Widget::Items(self)
    }

    fn save(&self) -> Value {
        json!(self.selected())
    }

    fn load(&self, saved: &Value) -> bool {
        let Some(ids) = saved.as_array() else {
            return false;
        };

        let mut selected: Vec<String> = Vec::new();

        for id in ids.iter().filter_map(Value::as_str) {
            if !selected.iter().any(|existing| existing == id) {
                selected.push(id.to_owned());
            }
        }

        self.set_selected(selected);

        true
    }
}
