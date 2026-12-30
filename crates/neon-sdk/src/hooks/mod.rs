mod camera;
mod player;
mod rotation;
mod velocity;

pub use camera::{
    CameraOverride, FreecamInput, disables_camera_clipping, freecam_active, freecam_input,
    freecam_rotation, freecam_turn, hides_hurt_effect, install_camera_hooks, install_freecam_hooks,
    set_camera_override, set_freecam_active, set_freecam_input, set_freecam_rotation,
};
pub use player::{
    ItemUseMovement, MovementInputOverride, has_block_animation, install_player_hooks,
    item_use_movement, movement_input_override, set_block_animation, set_item_use_movement,
    set_movement_input_override,
};
pub use rotation::{
    SilentRotation, correct_movement_input, correct_movement_keys, has_silent_rotation,
    set_silent_rotation, silent_rotation,
};
pub use velocity::{
    has_ignore_horizontal_velocity, install_velocity_hook, set_ignore_horizontal_velocity,
    take_ignore_horizontal_velocity,
};
