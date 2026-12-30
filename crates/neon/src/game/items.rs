use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use jni::Env;
use neon_sdk::{IconFrame, ItemIcon, ItemInfo, Minecraft, SdkError};
use neon_ui::Image;
use parking_lot::RwLock;

static CATALOG: RwLock<Option<Arc<[CatalogItem]>>> = RwLock::new(None);
static ICONS_PENDING: AtomicBool = AtomicBool::new(false);

pub struct CatalogItem {
    pub info: ItemInfo,
    pub icon: Option<Icon>,
}

pub struct Icon {
    frames: Vec<Image>,
    sequence: Vec<IconFrame>,
    period: u64,
}

impl Icon {
    fn new(icon: &ItemIcon) -> Option<Self> {
        let frames = icon
            .frames
            .iter()
            .map(|pixels| Image::from_argb(icon.width, icon.height, pixels))
            .collect::<Option<Vec<_>>>()?;
        let period = icon.sequence.iter().map(|step| u64::from(step.ticks)).sum();

        (!frames.is_empty()).then(|| Self {
            frames,
            sequence: icon.sequence.clone(),
            period,
        })
    }

    pub fn frame(&self, tick: u64) -> &Image {
        if self.period == 0 {
            return &self.frames[0];
        }

        let mut remaining = tick % self.period;

        for step in &self.sequence {
            if remaining < u64::from(step.ticks) {
                return &self.frames[step.frame];
            }

            remaining -= u64::from(step.ticks);
        }

        &self.frames[self.sequence[0].frame]
    }
}

pub fn load(env: &mut Env) -> Result<(), SdkError> {
    let items: Arc<[CatalogItem]> = Minecraft::get(env)?
        .items(env)?
        .into_iter()
        .map(|info| CatalogItem { info, icon: None })
        .collect();

    log::debug!("Loaded {} items into the catalog", items.len());
    *CATALOG.write() = Some(items);
    ICONS_PENDING.store(true, Ordering::SeqCst);

    Ok(())
}

pub fn render_icons(env: &mut Env) -> Result<(), SdkError> {
    if !ICONS_PENDING.swap(false, Ordering::SeqCst) {
        return Ok(());
    }

    let current = catalog();
    let ids: Vec<String> = current.iter().map(|item| item.info.id.clone()).collect();
    let icons = Minecraft::get(env)?.item_icons(env, &ids)?;

    let items: Arc<[CatalogItem]> = current
        .iter()
        .zip(icons)
        .map(|(item, icon)| CatalogItem {
            info: item.info.clone(),
            icon: icon.as_ref().and_then(Icon::new),
        })
        .collect();
    let rendered = items.iter().filter(|item| item.icon.is_some()).count();

    log::debug!("Rendered {rendered} of {} item icons", items.len());
    *CATALOG.write() = Some(items);

    Ok(())
}

pub fn catalog() -> Arc<[CatalogItem]> {
    CATALOG.read().clone().unwrap_or_else(|| Arc::from([]))
}

pub fn release() {
    let catalog = CATALOG.write().take();

    drop(catalog);
}
