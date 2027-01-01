//! Light the orange grid across an exit as soon as the player comes near it.
//!
//! The game looks through its exits every step. It lights the grid of one only
//! while Flynn stands within 400 units of it and faces it, so the grid pops in
//! late and the open end of the passage shows until then. This runs the game's
//! own check first. When that lights nothing, it fills in the same record for
//! the nearest exit in reach. Only the grid reads the record. The stairs keep
//! their own trigger.
use recomp_abi::Context;
use zakuro_aot::{
    runtime::{mem_read32, mem_read8, mem_write32, mem_write8},
    AotExecContext, OverrideFn,
};

/// The check, first in the original USA executable, then in the USA update.
const CHECK: [u32; 2] = [0x280f3c, 0x280ccc];
pub const HOOKS: &[(u32, OverrideFn)] = &[(CHECK[0], check)];
pub const UPDATE_HOOKS: &[(u32, OverrideFn)] = &[(CHECK[1], updated_check)];

/// How near Flynn has to be, along the floor and above or below the exit.
const REACH: f32 = 1200.;
const BELOW: f32 = 200.;
const ABOVE: f32 = 500.;

const COUNT: u32 = 0x447a28;
const TRIGGERS: u32 = 0x4a0fe4;
const DETAILS: u32 = 0x4a1264;
const DETAIL: u32 = 0x178;
const LIMIT: u32 = 160;
/// The record of the lit exit: a flag, its place, its direction and its look.
const LIT: u32 = 0x49fb49;
const PLACE: u32 = 0x49fb4c;
/// The triggers that light a grid. The others are the exits themselves.
const GRID: u32 = 3;
const BOX: u32 = 2;

fn guest(at: u32) -> Option<u32> {
    (0x10_0000..0x1000_0000).contains(&at).then_some(at)
}

/// The square of the distance along the floor to an exit in reach.
fn near(player: [f32; 3], exit: [f32; 3]) -> Option<f32> {
    let [x, y, z] = [0, 1, 2].map(|i| player[i] - exit[i]);
    let far = x * x + z * z;
    (far <= REACH * REACH && (-BELOW..=ABOVE).contains(&y)).then_some(far)
}

/// The place, direction and look of the nearest exit in reach.
unsafe fn nearest(cpu: &mut Context, player: [f32; 3]) -> Option<[u32; 5]> {
    let mut best: Option<(f32, [u32; 5])> = None;
    for i in 0..mem_read32(cpu, COUNT).min(LIMIT) {
        let detail = DETAILS + i * DETAIL;
        if mem_read8(cpu, detail + 0x164) != 0 || mem_read32(cpu, detail + 0x12c) != GRID {
            continue;
        }
        let Some(trigger) = guest(mem_read32(cpu, TRIGGERS + i * 4)) else {
            continue;
        };
        let (Some(place), Some(info)) = (
            guest(mem_read32(cpu, trigger + 12)),
            guest(mem_read32(cpu, trigger + 20)),
        ) else {
            continue;
        };
        let Some(shape) = guest(mem_read32(cpu, info + 28)) else {
            continue;
        };
        if mem_read32(cpu, shape) != BOX || (mem_read32(cpu, info + 4) as i32) < 0 {
            continue;
        }
        let at = [0, 4, 8].map(|n| mem_read32(cpu, place + n));
        let Some(far) = near(player, at.map(f32::from_bits)) else {
            continue;
        };
        if best.is_none_or(|(closest, _)| far < closest) {
            let direction = mem_read32(cpu, detail + 0x78);
            let look = mem_read32(cpu, info + 8);
            best = Some((far, [at[0], at[1], at[2], direction, look]));
        }
    }
    best.map(|(_, record)| record)
}

/// The AOT entry expects the original PC, ARM state, and one live guest call.
unsafe fn run(ec: *mut AotExecContext, body: *const u8, pc: u32) {
    let cpu = &mut (*ec).ctx;
    let player = [0, 1, 2].map(|i| f32::from_bits(*cpu.vfp.add(i)));
    cpu.r[15] = pc;
    cpu.thumb = 0;
    if cpu.depth >= 2048 {
        cpu.exit = recomp_abi::EXIT_UNWIND;
        return;
    }
    let enter: OverrideFn = std::mem::transmute((*ec).aot_enter_ptr);
    cpu.depth += 1;
    enter(ec, body);
    let cpu = &mut (*ec).ctx;
    cpu.depth -= 1;
    if cpu.exit == recomp_abi::EXIT_UNWIND || mem_read8(cpu, LIT) != 0 {
        return;
    }
    if let Some(record) = nearest(cpu, player) {
        for (at, word) in (PLACE..).step_by(4).zip(record) {
            mem_write32(cpu, at, word);
        }
        mem_write8(cpu, LIT, 1);
    }
}
macro_rules! export {
    ($name:ident, $pc:expr) => {
        #[cfg(target_arch = "x86_64")]
        unsafe extern "sysv64" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run(ec, body, $pc)
        }
        #[cfg(target_arch = "aarch64")]
        unsafe extern "C" fn $name(ec: *mut AotExecContext, body: *const u8) {
            run(ec, body, $pc)
        }
    };
}
export!(check, CHECK[0]);
export!(updated_check, CHECK[1]);

#[cfg(test)]
mod tests {
    use super::*;

    /// The stairs down from the 2nd Stratum of Naraku.
    const DOWN: [f32; 3] = [-445., -817., -2400.];

    #[test]
    fn an_exit_lights_before_the_game_would_light_it() {
        let beside = |x: f32, y: f32| near([DOWN[0] + x, DOWN[1] + y, DOWN[2]], DOWN);
        assert!(beside(399., 0.).is_some());
        assert!(beside(900., 40.).is_some());
        assert!(beside(900., 0.) > beside(-600., 0.));
        assert!(beside(1300., 0.).is_none());
    }

    #[test]
    fn an_exit_on_another_floor_stays_dark() {
        assert!(near([DOWN[0], DOWN[1] + 800., DOWN[2]], DOWN).is_none());
        assert!(near([DOWN[0], DOWN[1] - 400., DOWN[2]], DOWN).is_none());
        assert!(near([f32::NAN; 3], DOWN).is_none());
    }
}
