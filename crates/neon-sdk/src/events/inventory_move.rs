use jni::Env;
use neon_jvm::DetourError;

use super::{Event, Registry, sealed::Subscribable};
use crate::{SdkError, backend};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScreenKind {
    None,
    Container,
    Chat,
    Other,
}

#[derive(Debug)]
pub struct InventoryMove {
    pub screen: ScreenKind,
    pub allow: bool,
}

impl Event for InventoryMove {}

impl Subscribable for InventoryMove {
    fn registry() -> &'static Registry<Self> {
        static REGISTRY: Registry<InventoryMove> = Registry::new();

        &REGISTRY
    }

    fn install(env: &mut Env) -> Result<(), SdkError> {
        backend()?.install_player_hooks(env)
    }
}

pub fn has_inventory_move() -> bool {
    InventoryMove::registry().has_handlers()
}

pub fn dispatch_inventory_move(env: &mut Env, screen: ScreenKind) -> Result<bool, DetourError> {
    let mut event = InventoryMove {
        screen,
        allow: false,
    };

    InventoryMove::registry().dispatch(env, &mut event, |_| false)?;

    Ok(event.allow)
}
