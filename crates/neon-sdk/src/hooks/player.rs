use jni::Env;
use parking_lot::Mutex;

use crate::{SdkError, backend};

static INPUT_OVERRIDE: Mutex<MovementInputOverride> = Mutex::new(MovementInputOverride {
    force_forward: false,
    force_jump: false,
});
static ITEM_USE_MOVEMENT: Mutex<Option<ItemUseMovement>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MovementInputOverride {
    pub force_forward: bool,
    pub force_jump: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ItemUseMovement {
    pub input_scale: f32,
    pub allow_sprint: bool,
}

impl MovementInputOverride {
    pub fn is_active(self) -> bool {
        self.force_forward || self.force_jump
    }
}

pub fn set_movement_input_override(override_input: MovementInputOverride) {
    *INPUT_OVERRIDE.lock() = override_input;
}

pub fn movement_input_override() -> MovementInputOverride {
    *INPUT_OVERRIDE.lock()
}

pub fn set_item_use_movement(movement: Option<ItemUseMovement>) {
    *ITEM_USE_MOVEMENT.lock() = movement;
}

pub fn item_use_movement() -> Option<ItemUseMovement> {
    *ITEM_USE_MOVEMENT.lock()
}

pub fn install_player_hooks(env: &mut Env) -> Result<(), SdkError> {
    backend()?.install_player_hooks(env)
}
