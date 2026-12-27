//! Field controllers and placement for the supported game executable.
pub use mido::camera::looking_down;
use mido::{camera::Rig, camera_hook};
use zakuro_aot::OverrideFn;
/// Controls in the field and dungeons, those of the smaller character
/// controller, and the placing of the camera that follows either. First in
/// the original USA executable, then in the layout shared by the USA
/// update and the Russian v1.0 translation.
const CONTROL: [u32; 2] = [0x2d1da0, 0x2d1e4c];
const WALK: [u32; 2] = [0x264368, 0x26413c];
const PLACE: [u32; 2] = [0x276cac, 0x276a3c];
pub const HOOKS: &[(u32, OverrideFn)] =
    &[(CONTROL[0], control), (WALK[0], walk), (PLACE[0], place)];
pub const UPDATE_HOOKS: &[(u32, OverrideFn)] = &[
    (CONTROL[1], updated_control),
    (WALK[1], updated_walk),
    (PLACE[1], updated_place),
];

const WALKER: u32 = 0x447060;
const RIG: Rig = Rig {
    follow: 0x4474f0,
    scene: 0x49f91c,
    lock: 0x49fc64,
    options: 0x43e2a8,
    zoom: 0xa8dd,
    extension: 0,
};
camera_hook!(RIG, control, control_step, CONTROL[0]);
camera_hook!(RIG, walk, walk_step, WALK[0], WALKER);
camera_hook!(RIG, place, place_step, PLACE[0]);
camera_hook!(RIG, updated_control, control_step, CONTROL[1]);
camera_hook!(RIG, updated_walk, walk_step, WALK[1], WALKER);
camera_hook!(RIG, updated_place, place_step, PLACE[1]);
