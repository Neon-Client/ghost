use std::{collections::HashSet, sync::Arc};

use neon_ui::Image;

use crate::{
    feature::ItemSelector,
    game::items::{self, CatalogItem},
    menu::dropdown::Choices,
    ui::animation,
};

#[derive(Default)]
pub(super) struct ItemList {
    catalog: Option<Arc<[CatalogItem]>>,
    sorted: Vec<usize>,
    visible: Vec<usize>,
    query: Option<String>,
    revision: Option<u32>,
    display: String,
}

pub(super) struct ItemChoices<'a> {
    selector: &'a ItemSelector,
    list: &'a ItemList,
    tick: u64,
}

impl ItemList {
    pub(super) fn refresh(&mut self, selector: &ItemSelector, query: String) {
        let catalog = items::catalog();
        let reloaded = self
            .catalog
            .as_ref()
            .is_none_or(|current| !Arc::ptr_eq(current, &catalog));

        if reloaded {
            let mut sorted: Vec<usize> = (0..catalog.len())
                .filter(|&index| selector.accepts(&catalog[index].info))
                .collect();

            sorted.sort_by_cached_key(|&index| {
                let item = &catalog[index].info;

                (item.name.to_lowercase(), item.id.to_lowercase())
            });

            self.sorted = sorted;
            self.catalog = Some(catalog);
            self.query = None;
            self.revision = None;
        }

        let Some(catalog) = &self.catalog else {
            return;
        };

        let revision = selector.revision();
        let revised = self.revision != Some(revision);

        if !revised && self.query.as_deref() == Some(query.as_str()) {
            return;
        }

        let selected: HashSet<String> = selector.selected().into_iter().collect();

        self.visible = self
            .sorted
            .iter()
            .copied()
            .filter(|&index| {
                let item = &catalog[index].info;

                query.is_empty()
                    || item.name.to_lowercase().contains(&query)
                    || item.id.to_lowercase().contains(&query)
            })
            .collect();
        self.visible
            .sort_by_key(|&index| !selected.contains(&catalog[index].info.id));
        self.query = Some(query);

        if revised {
            let names: Vec<&str> = self
                .sorted
                .iter()
                .map(|&index| &catalog[index].info)
                .filter(|item| selected.contains(&item.id))
                .map(|item| item.name.as_str())
                .collect();

            self.display = if names.is_empty() {
                "None".to_owned()
            } else {
                names.join(", ")
            };
            self.revision = Some(revision);
        }
    }

    pub(super) fn choices<'a>(&'a self, selector: &'a ItemSelector) -> ItemChoices<'a> {
        ItemChoices {
            selector,
            list: self,
            tick: animation::millis() / 50,
        }
    }

    fn item(&self, index: usize) -> Option<&CatalogItem> {
        let catalog = self.catalog.as_ref()?;

        self.visible.get(index).map(|&index| &catalog[index])
    }
}

impl Choices for ItemChoices<'_> {
    fn labels(&self) -> Vec<&str> {
        (0..self.list.visible.len())
            .filter_map(|index| self.list.item(index))
            .map(|item| item.info.name.as_str())
            .collect()
    }

    fn is_selected(&self, index: usize) -> bool {
        self.list
            .item(index)
            .is_some_and(|item| self.selector.contains(&item.info.id))
    }

    fn select(&self, index: usize) {
        if let Some(item) = self.list.item(index) {
            self.selector.toggle(&item.info.id);
        }
    }

    fn display(&self) -> String {
        self.list.display.clone()
    }

    fn icon(&self, index: usize) -> Option<&Image> {
        self.list
            .item(index)?
            .icon
            .as_ref()
            .map(|icon| icon.frame(self.tick))
    }
}
