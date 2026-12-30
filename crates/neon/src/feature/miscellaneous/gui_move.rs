use jni::Env;
use neon_sdk::{InventoryMove, ScreenKind, SdkError};

use crate::feature::{Category, Feature, Metadata};

pub struct GuiMove;

impl Feature for GuiMove {
    fn metadata(&self) -> Metadata {
        Metadata {
            id: "gui_move",
            name: "Gui Move",
            category: Category::Miscellaneous,
            description: "Allows you to move in GUIs",
        }
    }

    fn on_inventory_move(
        &mut self,
        _env: &mut Env,
        event: &mut InventoryMove,
    ) -> Result<(), SdkError> {
        event.allow = match event.screen {
            ScreenKind::Container => true,
            ScreenKind::Chat | ScreenKind::None => false,
            ScreenKind::Other => true,
        };

        Ok(())
    }
}
