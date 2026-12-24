//! Free camera on the right stick.
//!
//! The game orbits the player at a yaw angle, tests that position against
//! the walls and eases the view towards it. L and R add three degrees to the
//! yaw for each logic step. This adds an analogue rate at the same point, and
//! a pitch through the height the game already adds on sloping ground. Orbit,
//! collision, easing and the direction of walking stay the game's own.
use std::cell::Cell;
use zakuro_aot::{
    runtime::{mem_read32, mem_read8, mem_write32, mem_write8},
    AotExecContext, OverrideFn,
};
use zakuro_core::services::hid::{InputState, PadState};

type Cpu = recomp_abi::Context;

/// Controls in the field and dungeons, those of the smaller character
/// controller, and the placing of the camera that follows either. First in
/// the USA executable, then in the Russian v1.0, which has the same code and
/// data but moves the functions.
const CONTROL: [u32; 2] = [0x2d1da0, 0x2d1e4c];
const WALK: [u32; 2] = [0x264368, 0x26413c];
const PLACE: [u32; 2] = [0x276cac, 0x276a3c];
pub const HOOKS: &[(u32, OverrideFn)] =
    &[(CONTROL[0], control), (WALK[0], walk), (PLACE[0], place)];
pub const RU_HOOKS: &[(u32, OverrideFn)] = &[
    (CONTROL[1], ru_control),
    (WALK[1], ru_walk),
    (PLACE[1], ru_place),
];

const FOLLOW: u32 = 0x4474f0; // active flag, camera pointer, speed
const WALKER: u32 = 0x447060; // its object keeps a copy of the yaw at 0x50
const SCENE: u32 = 0x49f91c;
const OPTIONS: u32 = 0x43e2a8; // the chosen distance is at 0xa8dd
const LOCK: u32 = 0x49fc64;

const YAW: u32 = 0x18;
const EYE: u32 = 0x4c;
const TARGET: u32 = 0x58;
const CENTERING: u32 = 0xb0;
const PRESET: u32 = 0xc4;
const TARGET_HEIGHT: u32 = 0xc8;
const EYE_HEIGHT: u32 = 0x108;
const DISTANCE: u32 = 0x188;
const SPECIAL: u32 = 0x208;
const L_R_SPEED: u32 = 0x20c;
const RAISE: u32 = 0x214;

/// Degrees a second at full deflection.
const TURN: f32 = 165.;
const TILT: f32 = 85.;
/// Vertical blanks the camera keeps its direction after the stick returns.
const REST: u32 = 120;
const DEAD: f32 = 0.18;

#[derive(Clone, Copy, Default)]
struct Request {
    /// Degrees to turn and to look up that no logic step has used yet.
    turn: f32,
    tilt: f32,
    /// The player directs the camera, so the game must not.
    held: bool,
    pitch: f32,
    level: bool,
    /// Applied in this step, for the eased view.
    turned: f32,
}
impl Request {
    /// Without a request the hooks must not write guest memory, so that
    /// recordings and the shoulder mode play exactly as before.
    fn idle(&self) -> bool {
        !self.held && self.turn == 0. && self.tilt == 0. && self.pitch == 0.
    }
    fn settle(&mut self) {
        if self.level {
            self.pitch *= 0.75;
            if self.pitch.abs() < 0.05 {
                self.pitch = 0.;
            }
        }
    }
}
thread_local! {
    static REQUEST: Cell<Request> = const { Cell::new(Request {
        turn: 0., tilt: 0., held: false, pitch: 0., level: false, turned: 0.,
    }) };
}

pub(crate) fn looking_down() -> bool {
    REQUEST.get().pitch > 0.
}

#[derive(Default)]
pub struct Stick {
    turn: f32,
    tilt: f32,
    rest: u32,
    back_down: bool,
}
impl Stick {
    /// The hooks keep their request for the whole process. A restarted game
    /// must not begin with the pitch of the one before.
    pub fn new() -> Self {
        REQUEST.set(Request::default());
        Self::default()
    }
    /// Once for each vertical blank, whether or not the game runs a step.
    pub fn update(&mut self, enabled: bool, field: bool, input: &InputState) {
        let mut request = REQUEST.get();
        // IV can finish centring within a single step when yaw is already
        // aligned. Catch the field press itself, excluding Back held across
        // a menu exit. Discard stick inertia so it cannot cancel levelling.
        let back = input.buttons.contains(PadState::B);
        request.level |= !enabled || (field && back && !self.back_down);
        if !enabled || !field || back {
            *self = Self {
                back_down: back,
                ..Self::default()
            };
            (request.turn, request.tilt, request.held) = (0., 0., false);
            REQUEST.set(request);
            return;
        }
        self.back_down = false;
        let (x, y) = (input.c_stick_x, input.c_stick_y);
        let len = x.hypot(y);
        let gain = if len.is_finite() && len > DEAD {
            (len.min(1.) - DEAD) / (1. - DEAD) / len
        } else {
            0.
        };
        let (x, y) = if gain > 0. {
            (x * gain, y * gain)
        } else {
            (0., 0.)
        };
        // A short ramp takes the edge off a flick and off the release.
        self.turn = ease(self.turn, curve(x) * TURN);
        self.tilt = ease(self.tilt, curve(y) * TILT);
        let busy = self.turn != 0. || self.tilt != 0.;
        self.rest = if busy {
            REST
        } else {
            self.rest.saturating_sub(1)
        };
        // Four blanks without a step mean the field is not under control.
        let limit = |v: f32, rate: f32| v.clamp(-rate / 15., rate / 15.);
        request.turn = limit(request.turn + self.turn / 60., TURN);
        request.tilt = limit(request.tilt + self.tilt / 60., TILT);
        request.held = self.rest > 0;
        REQUEST.set(request);
    }
}
/// Fine control near the centre, full speed at the rim.
fn curve(v: f32) -> f32 {
    let v = v.clamp(-1., 1.);
    v * (0.35 + 0.65 * v.abs())
}
fn ease(now: f32, goal: f32) -> f32 {
    let next = now + (goal - now) * 0.3;
    if (goal - next).abs() < 0.5 {
        goal
    } else {
        next
    }
}
fn wrap(degrees: f32) -> f32 {
    degrees.rem_euclid(360.)
}

unsafe fn float(cpu: &mut Cpu, at: u32) -> f32 {
    f32::from_bits(mem_read32(cpu, at))
}
unsafe fn store(cpu: &mut Cpu, at: u32, value: f32) {
    if value.is_finite() {
        mem_write32(cpu, at, value.to_bits());
    }
}
fn guest(pointer: u32) -> Option<u32> {
    (pointer & 3 == 0 && (0x100000..0x40000000).contains(&pointer)).then_some(pointer)
}
/// The game's own body of the hooked function. False if it unwound. A body
/// that only ran out of budget goes on later. Skipping the turn for it would
/// make the view stutter.
unsafe fn original(ec: *mut AotExecContext, body: *const u8, pc: u32) -> bool {
    let cpu = &mut (*ec).ctx;
    cpu.r[15] = pc;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return false;
    }
    let enter: OverrideFn = std::mem::transmute((*ec).aot_enter_ptr);
    cpu.depth += 1;
    enter(ec, body);
    (*ec).ctx.depth -= 1;
    (*ec).ctx.exit != recomp_abi::EXIT_UNWIND
}

unsafe fn control_step(ec: *mut AotExecContext, body: *const u8, pc: u32) {
    let cpu = &mut (*ec).ctx;
    let camera = guest(mem_read32(cpu, FOLLOW + 4));
    let before = camera.map(|c| float(cpu, c + YAW));
    if !original(ec, body, pc) {
        return;
    }
    let cpu = &mut (*ec).ctx;
    let (Some(camera), Some(before)) = (camera, before) else {
        return;
    };
    let mut request = REQUEST.get();
    if request.idle() {
        return;
    }
    let (turn, tilt) = (request.turn, request.tilt);
    (request.turn, request.tilt, request.turned) = (0., 0., 0.);
    let centering = mem_read8(cpu, camera + CENTERING) != 0;
    // Centring brings the view back level too.
    request.level = (request.level || centering) && tilt == 0.;
    request.settle();
    // The states in which the game reads L and R itself.
    let free = mem_read8(cpu, LOCK) == 0
        && mem_read8(cpu, SCENE + 0x18) == 0
        && mem_read32(cpu, SCENE + 0x1c) == 0;
    if free && !centering {
        let mut yaw = float(cpu, camera + YAW);
        if request.held && float(cpu, camera + L_R_SPEED) == 0. {
            // Drop the turn towards the way the player is walking.
            yaw = before;
            mem_write8(cpu, FOLLOW, 0);
            mem_write32(cpu, FOLLOW + 8, 0);
        }
        request.turned = -turn;
        request.pitch = (request.pitch - tilt).clamp(-60., 60.);
        store(cpu, camera + YAW, wrap(yaw - turn));
    }
    REQUEST.set(request);
}

unsafe fn walk_step(ec: *mut AotExecContext, body: *const u8, pc: u32) {
    if !original(ec, body, pc) {
        return;
    }
    let cpu = &mut (*ec).ctx;
    let (Some(camera), Some(walker)) = (
        guest(mem_read32(cpu, FOLLOW + 4)),
        guest(mem_read32(cpu, WALKER)),
    ) else {
        return;
    };
    let mut request = REQUEST.get();
    if request.idle() {
        return;
    }
    let (turn, tilt) = (request.turn, request.tilt);
    (request.turn, request.tilt, request.turned) = (0., 0., 0.);
    request.level &= tilt == 0.;
    request.settle();
    let free = mem_read8(cpu, SCENE + 0x18) == 0 && mem_read32(cpu, SCENE + 0x1c) == 0;
    if free && mem_read8(cpu, camera + CENTERING) == 0 {
        let yaw = wrap(float(cpu, camera + YAW) - turn);
        request.turned = -turn;
        request.pitch = (request.pitch - tilt).clamp(-60., 60.);
        store(cpu, camera + YAW, yaw);
        store(cpu, walker + 0x50, yaw);
    }
    REQUEST.set(request);
}

/// The height that gives the wanted pitch, and the pitch after the limits of
/// the game's own clamp on the height of the camera.
fn raise(pitch: f32, distance: f32, target: f32, eye: f32, slope: f32) -> (f32, f32) {
    let rest = (eye + slope - target).atan2(distance).to_degrees();
    let low = (10. - target).atan2(distance).to_degrees().max(-40.);
    let high = (345. - target).atan2(distance).to_degrees().min(55.);
    let angle = (rest + pitch).clamp(low.min(rest), high.max(rest));
    (
        distance * angle.to_radians().tan() - (eye - target),
        angle - rest,
    )
}

unsafe fn place_step(ec: *mut AotExecContext, body: *const u8, pc: u32) {
    let cpu = &mut (*ec).ctx;
    let mut request = REQUEST.get();
    if let Some(camera) = guest(mem_read32(cpu, FOLLOW + 4)) {
        let ordinary = mem_read32(cpu, camera) == 0
            && mem_read32(cpu, camera + SPECIAL) == u32::MAX
            && mem_read32(cpu, camera + 0xac) == 0;
        if ordinary && request.pitch != 0. {
            // One of three distances, as chosen with the directional buttons.
            let options = mem_read32(cpu, OPTIONS + 4).wrapping_add(0x8000 + 0x28c0);
            let zoom = u32::from(mem_read8(cpu, options + 0x1d));
            let index = (mem_read32(cpu, camera + PRESET) + zoom).min(10);
            let at = camera + index * 4;
            let (target, eye, distance) = (
                float(cpu, at + TARGET_HEIGHT),
                float(cpu, at + EYE_HEIGHT),
                float(cpu, at + DISTANCE),
            );
            if distance > 1. {
                let slope = float(cpu, camera + RAISE);
                let (height, pitch) = raise(request.pitch, distance, target, eye, slope);
                request.pitch = pitch;
                store(cpu, camera + RAISE, height);
            }
        }
        if ordinary && request.turned != 0. {
            // Carry the eased view round at once: easing is for the walls
            // and the player's steps, and would make the stick feel late.
            let (x, z) = (
                float(cpu, camera + EYE) - float(cpu, camera + TARGET),
                float(cpu, camera + EYE + 8) - float(cpu, camera + TARGET + 8),
            );
            let (sin, cos) = request.turned.to_radians().sin_cos();
            let (cx, cz) = (float(cpu, camera + TARGET), float(cpu, camera + TARGET + 8));
            // The eye lies at -(sin yaw, cos yaw) from the player.
            store(cpu, camera + EYE, cx + x * cos + z * sin);
            store(cpu, camera + EYE + 8, cz + z * cos - x * sin);
        }
    }
    request.turned = 0.;
    REQUEST.set(request);
    original(ec, body, pc);
}

macro_rules! export {
    ($name:ident, $step:ident, $pc:expr) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name(ec: *mut AotExecContext, body: *const u8) {
            $step(ec, body, $pc)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe extern "C" fn $name(ec: *mut AotExecContext, body: *const u8) {
            $step(ec, body, $pc)
        }
    };
}
export!(control, control_step, CONTROL[0]);
export!(walk, walk_step, WALK[0]);
export!(place, place_step, PLACE[0]);
export!(ru_control, control_step, CONTROL[1]);
export!(ru_walk, walk_step, WALK[1]);
export!(ru_place, place_step, PLACE[1]);

#[cfg(test)]
mod tests {
    use super::*;

    fn axes(x: f32, y: f32) -> InputState {
        InputState {
            c_stick_x: x,
            c_stick_y: y,
            ..Default::default()
        }
    }

    fn turned(x: f32, y: f32) -> (f32, f32) {
        REQUEST.set(Request::default());
        let mut stick = Stick::default();
        let mut sum = (0., 0.);
        for _ in 0..90 {
            // One logic step for two blanks.
            for _ in 0..2 {
                stick.update(true, true, &axes(x, y));
            }
            let mut request = REQUEST.get();
            sum = (sum.0 + request.turn, sum.1 + request.tilt);
            (request.turn, request.tilt) = (0., 0.);
            REQUEST.set(request);
        }
        sum
    }
    #[test]
    fn speed_follows_the_stick() {
        let full = (turned(1., 0.).0, turned(0., 1.).1);
        assert!((full.0 / 3. - TURN).abs() < 5. && (full.1 / 3. - TILT).abs() < 5.);
        let half = turned(0.5, 0.);
        assert!(half.0 > 0.1 * full.0 && half.0 < 0.5 * full.0 && half.1 == 0.);
        assert_eq!(turned(0.1, -0.1), (0., 0.));
        assert!(REQUEST.get().idle());
    }
    #[test]
    fn the_player_keeps_the_view_for_a_while() {
        REQUEST.set(Request::default());
        let mut stick = Stick::default();
        for _ in 0..30 {
            stick.update(true, true, &axes(1., 0.));
        }
        let mut blanks = 0;
        loop {
            stick.update(true, true, &axes(0., 0.));
            if !REQUEST.get().held {
                break;
            }
            blanks += 1;
        }
        assert!((REST..REST + 40).contains(&blanks));
        // Nothing piles up while the game takes no step.
        assert!(REQUEST.get().turn <= TURN / 15.);
    }
    #[test]
    fn a_new_session_starts_level() {
        REQUEST.set(Request {
            pitch: 30.,
            held: true,
            ..Default::default()
        });
        Stick::new();
        assert!(REQUEST.get().idle());
    }
    #[test]
    fn switching_off_levels_the_view_and_then_leaves_the_guest_alone() {
        REQUEST.set(Request {
            pitch: 30.,
            ..Default::default()
        });
        let mut stick = Stick::default();
        // A menu keeps the pitch for the return to the field.
        stick.update(true, false, &axes(0., 0.));
        assert!(!REQUEST.get().level && !REQUEST.get().idle());
        stick.update(false, true, &axes(1., 1.));
        let mut request = REQUEST.get();
        for _ in 0..40 {
            request.settle();
        }
        assert!(request.idle());
    }
    #[test]
    fn field_press_levels_pitch_without_a_yaw_step_or_stick_tail() {
        let mut stick = Stick::new();
        for pitch in [-28., 30.] {
            REQUEST.set(Request {
                pitch,
                ..Default::default()
            });
            stick.update(true, true, &axes(0., 1.));
            let press = InputState {
                buttons: PadState::B,
                ..Default::default()
            };
            stick.update(true, true, &press);
            stick.update(true, true, &InputState::default());
            let mut r = REQUEST.get();
            assert!(r.level && !r.held && r.tilt == 0.);
            r.settle();
            assert!(r.pitch.abs() < pitch.abs() && r.pitch != 0.);
            for _ in 0..30 {
                r.settle();
            }
            assert!(r.idle());
        }
    }

    #[test]
    fn holding_back_from_a_menu_does_not_level_the_field() {
        let mut stick = Stick::new();
        REQUEST.set(Request {
            pitch: 24.,
            ..Default::default()
        });
        let press = InputState {
            buttons: PadState::B,
            ..Default::default()
        };
        stick.update(true, false, &press);
        stick.update(true, true, &press);
        assert!(!REQUEST.get().level);
        stick.update(true, true, &InputState::default());
        stick.update(true, true, &press);
        assert!(REQUEST.get().level);
    }

    #[test]
    fn pitch_stays_within_the_range_of_the_game() {
        for distance in [420., 380., 150.] {
            assert!(raise(0., distance, 150., 170., 0.).0.abs() < 0.01);
            let (up, high) = raise(90., distance, 150., 170., 0.);
            let (down, low) = raise(-90., distance, 150., 170., 0.);
            assert!(150. + 20. + up <= 350. && 150. + 20. + down >= 5.);
            assert!(high > 20. && low < -20.);
            // A stored pitch gives itself back.
            assert!((raise(high, distance, 150., 170., 0.).1 - high).abs() < 0.01);
        }
    }
}
