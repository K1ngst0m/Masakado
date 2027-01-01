//! Anchor party, turn badges and effects to slots throughout a turn.
use super::*;
use crate::{battle::Battle, targets::Targets};
const EDGE: i32 = 1230;
const FOOT: i32 = 708;
/// Where the commands and their help end, above the keys.
const REST: i32 = FOOT - strip::ROOM;
pub(super) const COMMANDS: i32 = REST - 181;

/// The help box under `n` battle commands, as wide as the row at least.
fn command_width(n: usize) -> i32 {
    528.max(88 * n as i32)
}

/// Where a row of `n` battle commands starts, centered over its help.
pub(super) fn command_left(n: usize) -> i32 {
    EDGE - (command_width(n) + 88 * n as i32) / 2
}

// Observe the plate itself. Hordes with one logical target can skip it. A
// target left of centre has its plate on the right, clear of the party.
// Immediate draws run synchronously on the guest thread.
thread_local! {
    static ACTION_LABEL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static INFO: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
    static PLAYER_RIBBON: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LEADER: std::cell::Cell<Leader> = const { std::cell::Cell::new(Leader::Idle) };
    static LEFT_PLATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
// IV submits a diagonal, a horizontal tail, the plate and its glyphs
// in order. Keep the diagonal and the enemy marker exactly where drawn.
// Only the left-hand plate competes with the party.
#[derive(Clone, Copy)]
enum Leader {
    Idle,
    Tail,
    Text(f32),
}

/// The caps of a turn's ribbon reach two pixels into the title from both sides.
/// All three are see-through while they come and go, so that shows as a dark
/// line. The enemies can talk during theirs, so it is not always a battle page.
pub(super) fn join_ribbon(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]]) {
    if vertices.len() != 4 {
        return;
    }
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    let (from, to) = match (x, right) {
        (-24., 92.) => (92., 90.),
        (308., 424.) => (308., 310.),
        _ => return,
    };
    if z == 185. / 256. && y == 104. && bottom == 136. {
        for vertex in vertices {
            if vertex[0][0] == from {
                vertex[0][0] = to;
            }
        }
    }
}

pub fn observe_battle(
    label_y: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_gpu::registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG};
    let leader = LEADER.replace(Leader::Idle);
    if vertices.len() != 4 {
        return;
    }
    // IV scales the frame, letters and element icon around a common
    // pivot (95,13) at (200,197). Place that pivot to the right of the
    // formation, below the turn ribbon and above Auto and the ticker.
    if crate::projection::action_matrix(vs) {
        let sx = vs.float_uniforms[1][0];
        let sy = vs.float_uniforms[0][1];
        ACTION_LABEL.set(true);
        // Cancel the guest scale only for this translation. The entrance
        // pulse still scales the entire label as one piece.
        for vertex in vertices {
            vertex[0][0] -= (72. / 200.) / sx;
            vertex[0][1] += ((197. - label_y) / 120.) / sy;
        }
        return;
    }
    // The animated stripe precedes two solid end caps and the central
    // title. Both turns reuse the caps. The first half of the stripe
    // uses U=0 for Player and U=188/256 for Enemy, even as it expands.
    let [x, y, z, ..] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    if z == 195. / 256.
        && [x, y, right, bottom] == [106., 88., 200., 152.]
        && regs[REG_TEXTURE0_DIMENSIONS] == 0x01000100
    {
        let [u, v, ..] = vertices[0][2];
        PLAYER_RIBBON.set(u == 0. && v == 0.5);
        return;
    }
    if vs.float_uniforms[1] != [-0.005, 0., 0., 1.] {
        return;
    }
    let dim = regs[REG_TEXTURE0_DIMENSIONS];
    let [u, v, ..] = vertices[0][2];
    // The left-hand tail runs back to x176 from the elbow at y202.
    // Turn it down into the top border, preserving the one-pixel width
    // and winding. The bottom of the translated plate (219) stays clear
    // of the Info strip at 220 and the enemy selection controls.
    if MOVE_LEFT_PLATE
        && z == 191. / 256.
        && dim == 0x01000100
        && [u, v] == [0., 0.]
        && [y, right, bottom] == [202., 176., 203.]
        && vertices[1][0][..2] == [176., 202.]
        && vertices[2][0][..2] == [x, 203.]
        && (173. ..=329.).contains(&x)
    {
        for (i, vertex) in vertices.iter_mut().enumerate() {
            vertex[0][0] = x + if i < 2 { -0.5 } else { 0.5 };
            vertex[0][1] = if i % 2 == 0 { 202. } else { 206. };
        }
        LEADER.set(Leader::Tail);
        return;
    }
    if let Leader::Text(top) = leader {
        // Level digits and proportional type use different atlases.
        if z == 190. / 256.
            && matches!(dim, 0x00400020 | 0x01000100)
            && x >= 24.
            && right <= 189.
            && y >= top
            && bottom <= top + 14.
        {
            shift_plate(vertices, top);
            return;
        }
    }
    // Skill input goes live before PLAYER TURN fades. Centre its native
    // lettering over the free space left of the list. Keep the ribbon at
    // full width by moving only the inner edges of its two solid caps.
    if z == 185. / 256.
        && y == 104.
        && bottom == 136.
        && PLAYER_RIBBON.get()
        && matches!((x, right), (-24., 90.) | (90., 310.) | (310., 424.))
    {
        for vertex in vertices {
            if (0. ..400.).contains(&vertex[0][0]) {
                vertex[0][0] -= 54.;
            }
        }
        return;
    }
    // The full-width Info band slides up while Auto starts, and can
    // return after B has restored manual controls. Only its top-screen
    // background quad, not the battle mode, follows the actual message.
    if z == 235. / 256.
        && x == -20.
        && right == 420.
        && (220. ..=244.).contains(&y)
        && bottom - y == 16.
    {
        INFO.set(Some(y));
        return;
    }
    if regs[REG_TEXTURE_CONFIG] & 1 == 0 || regs[REG_TEXTURE0_DIMENSIONS] != 0x01000100 {
        return;
    }
    if z == 191. / 256.
        && x < 160.
        && (192.0..=195.0).contains(&y)
        && right - x == 165.
        && bottom - y == 14.
        && u == 0.
        && v == 193. / 256.
    {
        if x == 24. && matches!(leader, Leader::Tail) {
            shift_plate(vertices, y);
        } else {
            // Keep the original clearance motion for other layouts.
            LEFT_PLATE.set(true);
        }
    }
}

// The guest only shows the left-hand enemy plate as far as the target marker,
// so moving it right cuts the name off. Leave it in place and lift the cards.
const MOVE_LEFT_PLATE: bool = false;

fn shift_plate(vertices: &mut [[zakuro_gpu::shader::Vec4; 16]], top: f32) {
    for vertex in vertices {
        vertex[0][0] += 168. - 24.;
        vertex[0][1] += 205. - top;
    }
    LEADER.set(Leader::Text(top));
}

#[derive(Default)]
pub(super) struct Clearance {
    auto_label: u8,
    plate: u8,
    offset: i32,
    info: u8,
    info_lift: i32,
    /// How many lines of the strip with a message there are, for this tick
    /// and the next two: it is on the screen that long after it was drawn.
    strip: [f32; 3],
    /// It is drawn every other tick.
    drawn: bool,
}
impl Clearance {
    pub(super) fn sample(&mut self, view: &View, height: i32) -> bool {
        LEADER.set(Leader::Idle);
        PLAYER_RIBBON.set(false);
        let plate = LEFT_PLATE.replace(false);
        let drawn = INFO.replace(None);
        let info = drawn.is_some();
        let label = ACTION_LABEL.replace(false);
        let View::Battle(b) = view else {
            let changed = self.offset != 0 || self.info_lift != 0;
            *self = Self::default();
            return changed;
        };
        let [_, next, last] = self.strip;
        let lines = match drawn {
            Some(y) => (240. - y).max(0.),
            None if self.drawn => last,
            None => 0.,
        };
        self.strip = [next, last, lines];
        self.drawn = info;
        // B can stop Auto in the middle of an attack. Keep its label in
        // the same place until both original and interpolated draws finish.
        if b.auto || info || (label && self.auto_label > 0) {
            self.auto_label = 4;
        } else {
            self.auto_label = self.auto_label.saturating_sub(1);
        }
        let previous = self.info_lift;
        self.info = if info { 6 } else { self.info.saturating_sub(1) };
        self.advance(plate, height) || self.info_lift != previous
    }
    fn advance(&mut self, plate: bool, height: i32) -> bool {
        // Allow for the top screen's presentation delay after the last plate.
        self.plate = if plate {
            4
        } else {
            self.plate.saturating_sub(1)
        };
        let lift = |top: i32| FOOT - (720 - height + height * top / 240 - 12);
        let info = if self.info > 0 { lift(220).max(0) } else { 0 };
        self.info_lift += (info - self.info_lift).clamp(-20, 22);
        let target = if self.plate > 0 {
            lift(192)
        } else {
            self.info_lift
        };
        let old = self.offset;
        // Three ticks to clear the plate, slightly longer to settle back.
        self.offset += (target - old).clamp(-20, (lift(192) + 2) / 3);
        old != self.offset
    }
    pub(super) fn info_lift(&self) -> i32 {
        self.info_lift
    }
    /// Where the strip with a message begins now, or the screen ends.
    pub(super) fn message_top(&self, height: i32) -> i32 {
        720 - (height as f32 * self.strip[0] / 240.).ceil() as i32
    }
    fn bottom(&self) -> i32 {
        FOOT - self.offset
    }
}

// Some localized messages put the range after an effect in the
// middle of the second line. Keep trailing status effects with it.
fn target_help(help: &str, show_effect: bool) -> Option<(&str, &str)> {
    let (detail, range) = help.split_at(help.find("Target:")?);
    let header = if show_effect {
        detail.lines().next()?.trim()
    } else {
        ""
    };
    Some((header, range.lines().next()?.trim_end()))
}

impl Ui {
    /// A tick with the strip of a message on the screen.
    #[cfg(test)]
    pub(super) fn show_info(&mut self) {
        self.clearance.info = 6;
        self.clearance.strip = [20.; 3];
        self.hints_changed |= self.clearance.advance(false, self.viewport[1]);
    }
    pub(crate) fn action_label_y(&self) -> f32 {
        if self.clearance.auto_label > 0 {
            179.
        } else {
            212.
        }
    }
    pub(super) fn show_targets(&self, t: &Targets) -> bool {
        // A horde is a single command target even when drawn as five
        // enemies. Only expand a list for a real selection or on demand.
        self.hints.held
            || (t.single().is_some()
                && t.species.len() > 1
                && (self.gamepad.is_none()
                    || t.species
                        .iter()
                        .enumerate()
                        .any(|(i, id)| t.selectable(i) && t.species[..i].contains(id))))
    }
    pub(super) fn target_strip(&mut self, targets: &Targets) {
        let y = 666 - self.clearance.info_lift();
        // The keys are to the right, from 966 on.
        let room = if targets.horde.is_some() { 324 } else { 436 };
        let step = (room / targets.cells() as i32).min(80);
        let w = step - 12;
        let horde = targets.horde.is_some();
        let left = (642 - step * targets.cells() as i32 / 2).max(if horde { 632 } else { 518 });
        if horde {
            self.rect([left - 106, y, 98, 42], INK, 235);
            if !self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                291,
                [left - 99, y, 84, 42],
                1.,
            ) {
                self.text([left - 106, y, 98, 42], GOLD, 26., "Horde");
            }
        }
        for cell in 0..targets.cells() {
            let Some(slot) = targets.draw(&self.art, &mut self.eye, cell, self.glow) else {
                continue;
            };
            let x = left + step * cell as i32;
            let area = [x, y, step - 4, w / 2 + 8];
            let marked = targets.marks & (1 << slot) != 0;
            self.rect(area, if marked { LIME } else { 0x596673 }, 255);
            self.rect([x + 2, y + 2, w + 4, w / 2 + 4], INK, 255);
            crate::iv_art::blit(&mut self.canvas, &self.eye, [x + 4, y + 4, w, w / 2], 1.);
            if targets.single().is_some() {
                self.hits.push((area, Intent::Enemy(slot)));
            }
        }
    }

    // The game draws an effect column for each occupied slot. Keep the
    // original columns clear, including the leftmost enemy and party names.
    // The top 48 pixels remain free for the temporary Auto and Back hints.
    fn effect_vitals(&mut self, battle: &Battle) {
        let y = 50;
        for slot in 0..5 {
            let x = 24 + slot as i32 * 246;
            let actor = battle.actor == slot;
            let member = battle
                .members
                .iter()
                .find(|(i, _)| *i == slot)
                .map(|(_, h)| h);
            let (name, hp, max_hp, mp) = if let Some(h) = member {
                (h.name.as_str(), h.hp, h.max_hp, Some(h.mp))
            } else if let Some(p) = battle.partner.as_ref().filter(|_| slot == 4) {
                (p.name.as_str(), p.hp, p.max_hp, None)
            } else {
                continue;
            };
            self.rect([x, y, 242, 48], if actor { LIME } else { 0xbababa }, 244);
            self.rect([x + 2, y + 2, 238, 44], 0x080808, 255);
            let eye = [x + 4, y + 8, 64, 32];
            if let Some(h) = member {
                self.unit_eye(h, eye);
            } else if let Some(p) = &battle.partner {
                if p.escort {
                    self.art.eye(&mut self.canvas, p.id, eye, 1.);
                } else {
                    self.art
                        .eye_key(&mut self.canvas, self.art.guest_key(p.id), eye, 1.);
                }
            }
            self.iv_name(
                [x + 72, y + 2, 165, 21],
                if actor { LIME } else { 0xffffff },
                name,
                0.,
            );
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                6,
                [x + 72, y + 28, 24, 14],
                1.,
            );
            self.iv_number(
                [x + 98, y + 24, 52, 21],
                if crate::pages::low_hp(hp, max_hp) {
                    0xff3931
                } else {
                    0xffffff
                },
                &hp.to_string(),
                1.,
            );
            if let Some(mp) = mp {
                self.art.sprite(
                    &mut self.canvas,
                    "battlelow",
                    0,
                    7,
                    [x + 157, y + 28, 24, 14],
                    1.,
                );
                self.iv_number([x + 183, y + 24, 53, 21], 0xffffff, &mp.to_string(), 1.);
            }
        }
    }

    pub(super) fn escort_strip(&mut self, p: &crate::battle::Partner, x: i32, y: i32) {
        self.rect([x, y, 314, 30], 0x060608, 246);
        self.art
            .eye(&mut self.canvas, p.id, [x + 2, y + 1, 56, 28], 1.);
        self.art.sprite(
            &mut self.canvas,
            "common",
            0,
            0,
            [x + 60, y + 2, 96, 26],
            1.,
        );
        self.iv_name([x + 64, y + 4, 88, 22], 0, &p.name, 0.);
        self.partner_hp(p, x + 161, y, 87, 56);
    }

    fn partner_hp(&mut self, p: &crate::battle::Partner, x: i32, y: i32, bar: i32, number: i32) {
        let low = crate::pages::low_hp(p.hp, p.max_hp);
        self.art
            .sprite(&mut self.canvas, "battlelow", 0, 6, [x, y + 5, 24, 14], 1.);
        self.art.sprite(
            &mut self.canvas,
            "battlelow",
            0,
            8,
            [x + 4, y + 20, bar, 5],
            1.,
        );
        let width = (bar * i32::from(p.hp) / i32::from(p.max_hp)).max(i32::from(p.hp > 0));
        if width > 0 {
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                if low { 11 } else { 10 },
                [x + 4, y + 20, width, 5],
                1.,
            );
        }
        self.iv_number(
            [x + 5 + bar, y + 3, number, 24],
            if low { 0xff3931 } else { 0xffffff },
            &p.hp.to_string(),
            1.,
        );
    }

    pub(super) fn battle(&mut self, b: &Battle) {
        // Effects already draws one column per party member on the top screen.
        if b.mode == 2 && !b.auto {
            self.effect_vitals(b);
            self.leaving_deck();
            // The effects go down to the foot of the screen.
            self.strip([EDGE - 528, 4, 531], b);
            return;
        }
        if self.effects_tail > 0 || self.entrance.offscreen() {
            self.no_strip();
            return;
        }
        let formation = cards::Formation::new(self.clearance.bottom(), b.partner.is_some())
            .full_length(self.skills_on_portraits);
        self.battle_cards(b, formation);
        if let (Some(p), Some(y)) = (b.partner.as_ref().filter(|p| p.escort), formation.partner_y) {
            self.escort_strip(p, 38, y);
        } else if let (Some(p), Some(y)) = (&b.partner, formation.partner_y) {
            let acting = b.partner_acting();
            let eye = self.art.guest_key(p.id);
            self.rect([38, y, 270, 30], 0, 235);
            let left = if eye != 0
                && self
                    .art
                    .eye_key(&mut self.canvas, eye, [40, y + 2, 52, 26], 1.)
            {
                96
            } else {
                44
            };
            let glow = self.feedback.visible.partner_flash;
            if glow > 0 {
                // Keep the critical HP warning against black at peak brightness.
                let mut light = Paint {
                    blend_mode: tiny_skia::BlendMode::Plus,
                    ..Paint::default()
                };
                light.set_color_rgba8(255, 188, 20, glow * 17);
                let [x, y, w, h] = self.canvas.place([38, y, 140, 30]).map(|v| v as f32);
                self.canvas.fill_rect(
                    Rect::from_xywh(x, y, w, h).unwrap(),
                    &light,
                    Transform::identity(),
                    None,
                );
            }
            self.iv_name([left, y + 4, 178 - left, 22], 0xffffff, &p.name, 0.);
            let digits = if p.max_hp >= 1000 { 56 } else { 41 };
            self.partner_hp(p, 182, y, 117 - digits, digits);
            // Party commands dim the guest row. Leave HP readable, especially
            // the red zero. Only an actual assist earns the green frame.
            if p.hp == 0 || b.command_actor().is_some() {
                self.rect([38, y, 144, 30], 0, if p.hp == 0 { 137 } else { 76 });
            }
            if let Some(label) = self.feedback.visible.labels[8] {
                label.draw(&self.art, &mut self.canvas, 324, y + 15, 110);
            }
            if acting {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    16,
                    [24, y - 4, 299, 38],
                    1.,
                );
            }
        }
        self.entrance.apply(
            &mut self.canvas,
            formation,
            b.partner.as_ref().is_some_and(|p| p.escort),
        );
        let lift = self.clearance.info_lift();
        // Below the help, as on the lower screen.
        self.strip([EDGE - 528, FOOT - 40 - lift, 531], b);
        self.deck(b);
    }

    /// The commands or the chosen move, with their help.
    pub(super) fn battle_side(&mut self, b: &Battle) {
        let lift = self.clearance.info_lift();
        if b.auto {
            return;
        }
        if b.mode == 4 && b.commands.len() == 2 {
            let x = EDGE - 352;
            let y = REST - 175 - lift;
            self.mido_header(x, y, 352, "Status", "");
            for (i, label) in b.commands.iter().enumerate() {
                let cell = [x, y + 36 + 48 * i as i32, 352, 48];
                let on = b.row == i;
                self.mido_row(cell, on);
                self.iv_text(
                    [x + 9, cell[1] + 9, 334, 30],
                    if on { LIME } else { INK },
                    label,
                    0.5,
                );
                if !b.keys.is_empty() {
                    self.hits.push((cell, Intent::Choice(i)));
                }
            }
            self.rect([x, y + 132, 352, 43], INK, 240);
            self.iv_text([x + 8, y + 140, 336, 26], PAPER, &b.help, 0.);
        } else if matches!(b.mode, 18 | 19 | 34 | 35) {
            if let Some(t) = b.enemies.as_ref().filter(|t| self.show_targets(t)) {
                self.target_strip(t);
            }
            // The selected enemy's plate is projected in guest space. Keep
            // the skill, cost and hint strip above it on tall displays.
            // A single Horde has no nameplate. Keep the summary below
            // its front rank and reserve the last 42px for the eye strip.
            let slot = if b.enemies.as_ref().is_some_and(|t| t.horde.is_some()) {
                615 - lift
            } else {
                526 - self.battle_inset()
            };
            if let Some(entry) = b.list.get(b.selected) {
                let basic = matches!(entry.name.as_str(), "Attack" | "Shoot");
                if entry.icon == Some(14) && entry.detail.is_empty() && !b.help.is_empty() {
                    // Talk keeps the selected negotiation's effect during targeting.
                    self.rect([925, slot - 32, 305, 32], INK, 241);
                    self.iv_name([932, slot - 28, 292, 22], PAPER, &b.help, 0.);
                } else if let Some((detail, range)) =
                    target_help(&b.help, basic || b.target.is_some())
                {
                    if !detail.is_empty() {
                        self.rect([925, slot - 58, 305, 26], INK, 241);
                        self.iv_name([932, slot - 54, 292, 22], 0xffffff, detail, 0.);
                    }
                    self.rect([925, slot - 32, 305, 32], INK, 241);
                    self.iv_name([932, slot - 28, 292, 22], 0xffffff, range, 0.);
                }
                let area = [925, slot, 305, 46];
                self.move_row(entry, area, true);
                if b.mode == 19 && b.enemies.is_some()
                    || b.mode == 35 && b.keys.iter().any(|k| k.0 == Pad::A)
                {
                    self.hits.push((area, Intent::Key(Pad::A)));
                }
            }
        } else if !self.skills_on_portraits && matches!(b.mode, 9 | 11 | 13 | 16 | 17) {
            // The list is not there yet, and it comes without the commands.
        } else if !b.menu().is_empty() {
            let waiting = b.commands.is_empty();
            let root = b.mode == 1 || waiting;
            // They stay behind a list, as on the lower screen, where its
            // rows do not need their place.
            let rail = root || self.skills_on_portraits;
            if rail {
                // The new menu has none chosen until all of them are there.
                let none = matches!(b.mode, 16 | 17);
                let row = if none { usize::MAX } else { b.row };
                self.commands(b.menu(), row, true, root && !waiting);
            }
            if !root {
                self.battle_grid(b);
            }
            // What the move does stays here, away from the cards.
            let width = if rail {
                command_width(b.menu().len())
            } else {
                312
            };
            let x = EDGE - width;
            if rail || !b.help.trim().is_empty() {
                self.deck_help(|ui| {
                    ui.art.sprite(
                        &mut ui.canvas,
                        "common",
                        0,
                        0,
                        [x, REST - 64 - lift, width, 64],
                        1.,
                    );
                });
                for (i, line) in b.help.lines().take(2).enumerate() {
                    if root && b.commands.get(b.row).is_some_and(|c| c == "Flee") {
                        if let Some((prefix, rate)) = line
                            .trim_end()
                            .rsplit_once(' ')
                            .filter(|(_, r)| r.ends_with('%'))
                        {
                            let y = REST - 57 - lift + 27 * i as i32;
                            let w = (width - 96)
                                .min(self.iv_font.text_width(prefix, 26).unwrap_or(300));
                            self.iv_text([x + 14, y, w, 26], 0, prefix, 0.);
                            self.iv_text([x + 22 + w, y, 80, 26], 0xe41818, rate, 0.);
                            continue;
                        }
                    }
                    self.iv_text(
                        [x + 14, REST - 57 - lift + 27 * i as i32, width - 28, 26],
                        0,
                        line,
                        0.,
                    );
                }
            }
        }
    }
    pub(super) fn battle_grid(&mut self, b: &Battle) {
        // Keep the item tray at the bottom even with a full inventory.
        // Indices and eligibility still refer to the guest's six-row page.
        // The guest's skill and item lists are already on the portraits.
        if self.skills_on_portraits && matches!(b.mode, 8 | 10) {
            return;
        }
        let items = b.mode == 10;
        let limit = if items { 3 } else { 6 };
        let skip = b
            .selected
            .saturating_sub(limit - 1)
            .min(b.list.len().saturating_sub(limit));
        let rows = b.list.iter().enumerate().skip(skip).take(limit);
        // Above the commands, where those stay.
        let bottom = if self.skills_on_portraits {
            COMMANDS + 6
        } else {
            REST - 70
        } - self.clearance.info_lift();
        let top = bottom - 43 * rows.len() as i32;
        if b.total > rows.len() {
            let first = b.first + skip;
            let height = bottom - top;
            let x = EDGE + 3;
            self.rect([x, top, 30, height], INK, 226);
            self.scroll_track([x, top + 5, 30, height - 10], first, rows.len(), b.total);
            if first > 0 {
                self.hits
                    .push(([x, top, 30, height / 2], Intent::Key(Pad::UP)));
            }
            if first + rows.len() < b.total {
                self.hits.push((
                    [x, top + height / 2, 30, height / 2],
                    Intent::Key(Pad::DOWN),
                ));
            }
            let (nx, ny) = if items {
                (EDGE - 445, bottom - 29)
            } else {
                (EDGE - 110, top - 34)
            };
            self.rect([nx, ny, 110, 29], INK, 239);
            self.iv_number(
                [nx + 6, ny + 3, 98, 24],
                GOLD,
                &format!("{}/{}", b.first + b.selected + 1, b.total),
                0.5,
            );
        }
        for active in [false, true] {
            for (i, entry) in rows.clone().filter(|(i, _)| (*i == b.selected) == active) {
                let lift = self.list_motion.lift(b.first + i);
                let grow = (13. * lift).round() as i32;
                let dy = (3. * lift).round() as i32;
                let y = top + 43 * (i - skip) as i32;
                let area = [EDGE - 312 - grow, y - dy, 312 + grow, 42 + 2 * dy];
                self.move_ink(entry, area, active, b.dimmed & (1 << i) != 0);
                if active {
                    // The PLAYER TURN ribbon crosses the first live row.
                    // Trace the other three edges, retaining IV's red baseline.
                    let [x, y, w, h] = area;
                    self.rect([x, y, w, 2], PAPER, 255);
                    for left in [x, x + w - 2] {
                        self.rect([left, y + 2, 2, h - 5], PAPER, 255);
                    }
                }
                self.hits.push((area, Intent::Move(b.first + i)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_battle_sends_on_the_rows_it_leaves_as_well_as_those_it_takes() {
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let battle = Battle {
            mode: 1,
            commands: ["Skill", "Flee"].map(String::from).to_vec(),
            ..Default::default()
        };
        for zoom in [1., 1.5, 2.] {
            ui.density(zoom);
            // A canvas of a new size goes whole.
            ui.update(&View::Battle(battle.clone()), 1, None);
            assert_eq!(ui.damage, None);
            let mut sent = ui.canvas.data().to_vec();
            for (frame, mode) in [(2, 30), (3, 1), (4, 2), (5, 1)] {
                let mut now = battle.clone();
                now.mode = mode;
                if mode != 1 {
                    now.commands.clear();
                }
                let before = ui.revision;
                ui.update(&View::Battle(now), frame, None);
                assert_eq!(ui.revision, before + 1);
                let [[l, t, r, b]] = ui.damage.unwrap();
                let wide = ui.canvas.width();
                assert_eq!((l, r), (0, wide));
                let part = (t * wide * 4) as usize..(b * wide * 4) as usize;
                sent[part.clone()].copy_from_slice(&ui.canvas.data()[part]);
                assert!(sent == ui.canvas.data());
            }
        }
    }
    #[test]
    fn escort_rail_replaces_four_commands_and_accepts_both_clicks() {
        use crate::controls::Controls;
        use zakuro_core::services::hid::InputState;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut battle = Battle {
            mode: 1,
            actor: 1,
            commands: ["Skill", "Swap", "Flee", "Next"].map(String::from).to_vec(),
            ..Default::default()
        };
        ui.update(&View::Battle(battle.clone()), 1, None);
        assert_eq!(
            ui.hit((834. / 1280., 590. / 720.), false),
            Some(Intent::Battle(0))
        );
        battle.actor = 0;
        battle.commands.drain(0..2);
        for row in [1, 0] {
            battle.row = row;
            let v = View::Battle(battle.clone());
            ui.update(&v, 3 - row as u64, None);
            let click = |x: f32| ui.hit((x / 1280., 590. / 720.), false);
            assert_eq!(click(834.), None);
            assert_eq!(click(1098.), None);
            for (i, x) in [922., 1010.].into_iter().enumerate() {
                assert_eq!(click(x), Some(Intent::Battle(i)));
                let mut state = InputState::default();
                Controls::default().apply(&v, &mut state, click(x));
                assert_eq!(
                    state.buttons,
                    if row == i {
                        Pad::A
                    } else if i == 0 {
                        Pad::LEFT
                    } else {
                        Pad::RIGHT
                    }
                );
            }
            let mut state = InputState {
                buttons: Pad::RIGHT,
                ..Default::default()
            };
            Controls::default().apply(&v, &mut state, None);
            assert_eq!(state.buttons, Pad::RIGHT);
        }
    }

    #[test]
    fn the_chosen_command_pulses_without_repainting_the_screen() {
        use crate::ui::cards::{beat, dip};
        let levels: Vec<u16> = (0..124).map(beat).collect();
        assert_eq!(levels.iter().min(), Some(&0));
        assert_eq!(levels.iter().max(), Some(&205));
        assert!((0..500).all(|n| beat(n).abs_diff(beat(n + 1)) <= 10));

        // Down three pixels and back, never more than one at a time.
        assert_eq!((0..34).map(dip).max(), Some(3));
        assert!((0..500).all(|n| dip(n) == dip(n + 34)));
        assert!((0..500).all(|n| dip(n).abs_diff(dip(n + 1)) <= 1));

        let mut ui = Ui::new(None, 1.6).unwrap();
        let battle = Battle {
            mode: 1,
            commands: ["Skill", "Swap", "Flee", "Next"].map(String::from).to_vec(),
            ..Default::default()
        };
        let view = View::Battle(battle);
        let mut patches = 0;
        for frame in 1..200 {
            let before = ui.revision;
            ui.update(&view, frame, None);
            if ui.damage.is_some() && ui.revision != before {
                patches += 1;
                assert_eq!(ui.damage, Some([[784, 494, 1148, 599]]));
                assert_eq!(ui.beat, (beat(frame), dip(frame)));
            }
            let row = |h: &&(Box2, Intent)| matches!(h.1, Intent::Battle(_));
            assert_eq!(ui.hits.iter().filter(row).count(), 4);
        }
        assert!(patches > 40, "{patches}");
    }

    #[test]
    fn the_commands_stay_still_behind_a_list() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.skills_on_portraits = true;
        let mut b = Battle {
            mode: 1,
            commands: ["Skill", "Swap", "Flee", "Next"].map(String::from).to_vec(),
            help: "Use a skill.".into(),
            ..Default::default()
        };
        // The place of the commands, and a mark of where each is.
        let place = [command_left(4), COMMANDS, 352, 117];
        let marks = |ui: &Ui| ui.canvas.copy(place);
        let empty = marks(&ui);
        ui.battle(&b);
        let root = marks(&ui);
        assert!(root != empty);
        assert!(ui.hits.iter().any(|h| h.1 == Intent::Battle(1)));
        for mode in [8, 10, 12] {
            b.mode = mode;
            let shown: Vec<_> = (0..40)
                .map(|tick| {
                    ui.tick = tick;
                    ui.canvas.wipe([0, 0, 1280, 720]);
                    ui.hits.clear();
                    ui.battle(&b);
                    // The cursor is in the list.
                    assert!(!ui.hits.iter().any(|h| matches!(h.1, Intent::Battle(_))));
                    marks(&ui)
                })
                .collect();
            assert!(shown[0] != empty, "{mode}");
            assert!(shown.iter().all(|s| *s == shown[0]), "{mode}");
        }
        // Rows of a list beside the cards end above them.
        let entry = crate::battle::Entry {
            rank: 0,
            name: "Scout".into(),
            detail: String::new(),
            id: None,
            icon: Some(14),
        };
        b.list = vec![entry; 6];
        ui.hits.clear();
        ui.battle(&b);
        let rows: Vec<_> = ui
            .hits
            .iter()
            .filter(|h| matches!(h.1, Intent::Move(_)))
            .collect();
        assert_eq!(rows.len(), 6);
        assert!(rows
            .iter()
            .all(|(r, _)| r[1] > 160 && r[1] + r[3] <= COMMANDS + 11));
        // The plain layout has its own list there.
        ui.skills_on_portraits = false;
        ui.canvas.wipe([0, 0, 1280, 720]);
        b.list.clear();
        ui.battle(&b);
        assert!(marks(&ui) == empty);
    }

    #[test]
    fn partner_focus_expires_with_the_assist_even_if_actor_is_still_four() {
        let mut b = Battle {
            mode: 31,
            actor: 4,
            ..Default::default()
        };
        assert!(!b.partner_acting());
        b.partner = Some(crate::battle::Partner {
            id: 92,
            escort: false,
            name: String::new(),
            hp: 2500,
            max_hp: 2500,
        });
        assert!(b.partner_acting());
        b.mode = 32;
        assert!(!b.partner_acting());
        b.auto = true;
        assert!(b.partner_acting());
        b.mode = 30;
        assert!(!b.partner_acting());
        b.mode = 31;
        b.partner.as_mut().unwrap().hp = 0;
        assert!(!b.partner_acting());
    }

    #[test]
    fn effect_vitals_leave_guest_columns_and_input_alone() {
        let view = View::Battle(Battle {
            mode: 2,
            actor: 0,
            keys: vec![Action(Pad::R, "Auto"), Action(Pad::B, "Back")],
            partner: Some(crate::battle::Partner {
                id: 4,
                escort: false,
                name: "Walter".into(),
                hp: 0,
                max_hp: 228,
            }),
            members: vec![(
                0,
                crate::pages::Hero {
                    unit: 0,
                    species: 0,
                    name: "Flynn".into(),
                    hp: 29,
                    max_hp: 194,
                    mp: 10,
                    max_mp: 105,
                    level: 19,
                    ailments: 0,
                    smirk: true,
                },
            )],
            ..Default::default()
        });
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            ui.update(&view, 1, None);
            let alpha = |x: usize, y: usize| ui.canvas.data()[4 * (1280 * y + x) + 3];
            assert_eq!(alpha(30, 55), 255);
            assert_eq!(alpha(1020, 55), 255);
            assert_eq!(alpha(320, 55), 0);
            assert!(ui.canvas.data()[1280 * 98 * 4..].iter().all(|&n| n == 0));
            // Its keys are above the columns, also while hints are held up.
            for (tick, held) in [(2, false), (3, true)] {
                ui.inspect(tick, &view, held, Pad::empty());
                ui.update(&view, tick, None);
                assert_eq!(ui.hits.len(), 2);
                assert!(ui.hits.iter().all(|(b, _)| b[0] > 700 && b[1] + b[3] <= 48));
                assert!(ui.hint_hits.is_empty());
                assert_eq!(ui.hit((0.05, 0.1), true), None);
            }
        }
    }

    #[test]
    fn talk_rows_retire_before_target_confirmation() {
        use crate::controls::Controls;
        use zakuro_core::services::hid::InputState;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut b = Battle {
            mode: 12,
            total: 2,
            list: ["Scout", "Fundraise"]
                .map(|name| crate::battle::Entry {
                    rank: 0,
                    name: name.into(),
                    detail: String::new(),
                    id: None,
                    icon: Some(14),
                })
                .to_vec(),
            ..Default::default()
        };
        ui.battle_grid(&b);
        let hit = ui.hit((993. / 1280., 568. / 720.), false);
        assert_eq!(hit, Some(Intent::Move(1)));
        for (mode, row, expected) in [
            (12, 0, Pad::DOWN),
            (12, 1, Pad::A),
            (18, 1, Pad::empty()),
            (19, 1, Pad::empty()),
        ] {
            b.mode = mode;
            b.selected = row;
            let mut state = InputState::default();
            Controls::default().apply(&View::Battle(b.clone()), &mut state, hit);
            assert_eq!(state.buttons, expected);
        }
    }

    #[test]
    fn scrolled_items_use_absolute_hits_and_keep_disabled_rows_inspectable() {
        use crate::controls::Controls;
        use zakuro_core::services::hid::InputState;
        let mut ui = Ui::new(None, 1.6).unwrap();
        let b = Battle {
            actor: 0,
            mode: 10,
            first: 2,
            total: 8,
            selected: 5,
            dimmed: 0b011000,
            list: (0..6)
                .map(|i| crate::battle::Entry {
                    rank: 0,
                    name: i.to_string(),
                    detail: "×1".to_string(),
                    id: None,
                    icon: None,
                })
                .collect(),
            ..Default::default()
        };
        ui.list_motion.advance(1, 5, 1);
        ui.battle_grid(&b);
        let click = |x: f32, y: f32| ui.hit((x / 1280., (y - 44.) / 720.), false);
        assert_eq!(click(1240., 418.), None);
        assert_eq!(click(1240., 532.), Some(Intent::Key(Pad::UP)));
        assert_eq!(click(1240., 600.), None);
        assert_eq!(click(960., 398.), None);
        assert_eq!(click(960., 532.), Some(Intent::Move(5)));
        assert_eq!(click(960., 614.), Some(Intent::Move(7)));
        let grey = click(960., 574.);
        assert_eq!(grey, Some(Intent::Move(6)));
        let mut view = View::Battle(b);
        let input = |v: &View, intent| {
            let mut state = InputState::default();
            Controls::default().apply(v, &mut state, intent);
            state.buttons
        };
        assert_eq!(input(&view, grey), Pad::UP);
        assert_eq!(input(&view, click(960., 614.)), Pad::A);
        assert!(input(&view, Some(Intent::Move(0))).is_empty());
        if let View::Battle(b) = &mut view {
            b.selected = 4;
        }
        assert!(input(&view, grey).is_empty());
    }

    #[test]
    fn action_label_keeps_its_pivot_through_the_turn_change() {
        use zakuro_gpu::shader::ShaderUnit;
        let mut vs = ShaderUnit::new();
        // First frame, maximum overshoot, settled. The frame, glyphs
        // and element icon are submitted separately with the same pivot.
        for (sx, tx, sy, ty) in [
            (-0.004375, 0.41562504, -0.007291667, -0.5468751),
            (-0.0055, 0.52250004, -0.009166667, -0.52250004),
            (-0.005, 0.47500002, -0.008333334, -0.5333334),
        ] {
            vs.float_uniforms[0] = [0., sy, 0., ty];
            vs.float_uniforms[1] = [sx, 0., 0., tx];
            for (x, y, z) in [
                (0., 0., 155.),
                (95., 13., 146.),
                (51., 8., 135.),
                (192., 28., 155.),
            ] {
                let mut quad = [[[0.; 4]; 16]; 4];
                quad[0][0] = [x, y, z / 256., 1.];
                let original = quad;
                for center in [179., 212.] {
                    let mut quad = original;
                    observe_battle(center, &[0; 256], &vs, &mut quad);
                    let [vx, vy, ..] = quad[0][0];
                    let dx = (1. - (sx * vx + tx)) * 200.;
                    let dy = (1. - (sy * vy + ty)) * 120.;
                    assert!((dx - 272. - (x - 95.) * (-200. * sx)).abs() < 0.001);
                    assert!((dy - center - (y - 13.) * (-120. * sy)).abs() < 0.001);
                    for (w, h) in [(1280., 720.), (1280., 800.), (1680., 720.)] {
                        assert!((dx / 400. - 0.5) * w + 640. > 487.);
                        assert!(dy > 152. && dy < 230.);
                        if center == 179. {
                            assert!(dy * h / 240. < 220. * h / 240. - 52.);
                        }
                    }
                    assert!(ACTION_LABEL.replace(false));
                }
                vs.float_uniforms[0][3] += 0.1;
                let mut unrelated = original;
                observe_battle(212., &[0; 256], &vs, &mut unrelated);
                assert_eq!(unrelated, original);
                vs.float_uniforms[0][3] = ty;
            }
        }
    }
    #[test]
    fn stopping_auto_does_not_displace_an_active_action_label() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let mut view = View::Battle(Battle {
            auto: true,
            ..Default::default()
        });
        ui.clearance.sample(&view, 800);
        if let View::Battle(b) = &mut view {
            b.auto = false;
        }
        for tick in 0..20 {
            ACTION_LABEL.set(tick % 2 == 0);
            ui.clearance.sample(&view, 800);
            assert_eq!(ui.action_label_y(), 179.);
        }
        for _ in 0..4 {
            ui.clearance.sample(&view, 800);
        }
        assert_eq!(ui.action_label_y(), 212.);
    }
    #[test]
    fn turn_ribbon_leaves_the_skill_list_active_without_moving_enemy_turn() {
        use zakuro_gpu::{registers::REG_TEXTURE0_DIMENSIONS, shader::ShaderUnit};
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        crate::ui::set_page(Some((212., observe_battle)));
        for (u, shift) in [(0., 54.), (188., 0.)] {
            let mut stripe = [[[0.; 4]; 16]; 4];
            stripe[0][0] = [106., 88., 195. / 256., 1.];
            stripe[3][0] = [200., 152., 195. / 256., 1.];
            stripe[0][2] = [u / 256., 0.5, 0., 1.];
            observe_battle(212., &regs, &vs, &mut stripe);
            for (left, right, l, r) in [
                // The three only touch, so that none is darker where they meet.
                (-24., 92., -24., 90. - shift),
                (90., 310., 90. - shift, 310. - shift),
                (308., 424., 310. - shift, 424.),
            ] {
                let mut quad = [[[0.; 4]; 16]; 4];
                for (i, v) in quad.iter_mut().enumerate() {
                    v[0] = [
                        if i % 2 == 0 { left } else { right },
                        if i < 2 { 104. } else { 136. },
                        185. / 256.,
                        1.,
                    ];
                }
                crate::ui::upper_screen(16. / 9., &regs, &vs, &mut quad);
                assert_eq!(quad.map(|v| v[0][0]), [l, r, l, r]);
            }
        }
        // Also while the strip slides in from the side, and on other pages.
        crate::ui::set_page(None);
        vs.float_uniforms[1][3] = -0.5;
        for (left, right, l, r) in [(-24., 92., -24., 90.), (308., 424., 310., 424.)] {
            let mut quad = [[[0.; 4]; 16]; 4];
            for (i, v) in quad.iter_mut().enumerate() {
                let x = if i % 2 == 0 { left } else { right };
                v[0] = [x, if i < 2 { 104. } else { 136. }, 185. / 256., 1.];
            }
            crate::ui::upper_screen(16. / 9., &regs, &vs, &mut quad);
            assert_eq!(quad.map(|v| v[0][0]), [l, r, l, r]);
        }
    }
    #[test]
    #[ignore = "the left plate is no longer moved"]
    fn left_leader_attaches_to_the_translated_plate_and_keeps_text_unscaled() {
        use zakuro_gpu::{
            registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG},
            shader::ShaderUnit,
        };
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut draw = |[x, y, r, b]: [f32; 4], depth: f32, v: f32, dim| {
            regs[REG_TEXTURE0_DIMENSIONS] = dim;
            let mut q = [[[0.; 4]; 16]; 4];
            for (i, p) in q.iter_mut().enumerate() {
                p[0] = [
                    if i < 2 { x } else { r },
                    if i % 2 == 0 { y } else { b },
                    depth / 256.,
                    1.,
                ];
                p[2][1] = v / 256.;
            }
            if x > r {
                q.swap(1, 2);
            } // Reversed winding of the left-pointing tail.
            observe_battle(212., &regs, &vs, &mut q);
            q.map(|p| [p[0][0], p[0][1]])
        };
        for y in [192., 195.] {
            let tail = draw([232.5, 202., 176., 203.], 191., 0., 0x1000100);
            let plate = draw([24., y, 189., y + 14.], 191., 193., 0x1000100);
            assert_eq!(plate[0], [168., 205.]);
            assert_eq!(plate[3], [333., 219.]);
            assert_eq!(tail[0], [232., 202.]);
            assert_eq!(tail[3], [233., 206.]);
            assert!(!LEFT_PLATE.replace(false));
            let lvl = draw([47., y + 1., 54., y + 13.], 190., 0., 0x400020);
            assert_eq!((lvl[0], lvl[3]), ([191., 206.], [198., 218.]));
            let name = draw([105., y, 112., y + 11.], 190., 0., 0x1000100);
            assert_eq!((name[0], name[3]), ([249., 205.], [256., 216.]));
            let marker = draw([272., 151., 282., 161.], 190., 0., 0x1000100);
            assert_eq!(marker[0], [272., 151.]);
            assert_eq!(
                draw([105., y, 112., y + 11.], 190., 0., 0x1000100)[0],
                [105., y]
            );
        }
    }

    #[test]
    fn only_the_guest_left_plate_requests_space() {
        use zakuro_gpu::{
            registers::{REG_TEXTURE0_DIMENSIONS, REG_TEXTURE_CONFIG},
            shader::ShaderUnit,
        };
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE_CONFIG] = 1;
        regs[REG_TEXTURE0_DIMENSIONS] = 0x01000100;
        let mut vs = ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        for (x, y, v, expected) in [
            (224., 192., 193., false),
            (24., 192., 193., true),
            (24., 195., 193., true),
            (24., 192., 207., false),
        ] {
            let mut quad = [[[0.; 4]; 16]; 4];
            quad[0][0] = [x, y, 191. / 256., 1.];
            quad[3][0] = [x + 165., y + 14., 191. / 256., 1.];
            quad[0][2] = [0., v / 256., 0., 1.];
            let original = quad;
            observe_battle(1., &regs, &vs, &mut quad);
            assert_eq!(quad, original);
            assert_eq!(LEFT_PLATE.replace(false), expected);
        }
    }
    #[test]
    fn bottom_aligned_skills_hit_only_at_their_displayed_positions() {
        for aspect in [1.6, 5. / 3., 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let skill = Battle {
                mode: 8,
                commands: vec!["Skill".to_owned()],
                list: vec![crate::battle::Entry {
                    rank: 0,
                    name: "Zan".into(),
                    detail: "5 MP".into(),
                    id: None,
                    icon: Some(3),
                }],
                total: 1,
                ..Default::default()
            };
            let h = ui.viewport[1];
            let extra = (h - 720) / 2;
            ui.update(&View::Battle(skill), 1, None);
            assert_eq!(ui.battle_inset(), extra);
            let at = |y: i32| ui.hit((980. / 1280., y as f32 / 720.), false);
            assert_eq!(at(586 + extra), Some(Intent::Move(0)));
            assert_eq!(at(543 + extra), None);
            ui.update(&View::Hidden, 2, None);
            assert_eq!(ui.battle_inset(), 0);
        }
    }

    #[test]
    fn the_message_strip_counts_from_when_it_is_on_the_screen() {
        INFO.set(None);
        let mut c = Clearance::default();
        let view = View::Battle(Battle::default());
        let mut tops = vec![];
        // As the game draws it: every other tick, from below the screen.
        let draws = [244., 236., 228., 220., 220.].into_iter().map(Some);
        for draw in draws.chain([None; 2]) {
            for now in [draw, None] {
                INFO.set(now);
                c.sample(&view, 720);
                tops.push(c.message_top(720));
            }
        }
        let on = [720, 720, 720, 720, 708, 708, 684, 684, 660, 660, 660, 660];
        assert_eq!(tops[..12], on);
        assert_eq!(tops[12..], [720, 720]);
    }

    #[test]
    fn info_strip_clears_the_partner_and_moves_the_stop_auto_hit() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let auto = Battle {
            auto: true,
            ..Default::default()
        };
        for height in [720, 768, 800] {
            let c = &mut ui.clearance;
            c.info = 6;
            for _ in 0..3 {
                c.advance(false, height);
            }
            let boundary = 720 - height + height * 220 / 240;
            assert!(c.bottom() + 9 < boundary);
            let bottom = c.bottom();
            ui.battle(&auto);
            // Once it has come up.
            ui.tick += 40;
            ui.hits.clear();
            ui.battle(&auto);
            // In the place of B, next to the empty one of A.
            let at = |y: i32| ui.hit((1070. / 1280., y as f32 / 720.), false);
            assert_eq!(at(bottom - 20), Some(Intent::Key(Pad::B)));
            assert_eq!(at(704), None);
            ui.clearance.info = 0;
            for _ in 0..4 {
                ui.clearance.advance(false, height);
            }
            assert_eq!(ui.clearance.bottom(), FOOT);
        }
    }
    #[test]
    fn no_phantom_lift_for_hordes_or_right_targets() {
        for (height, step) in [(720, 48), (768, 52), (800, 54)] {
            let mut c = Clearance::default();
            for _ in 0..32 {
                assert!(!c.advance(false, height));
            }
            assert_eq!(c.bottom(), 708);
            for i in 0..3 {
                let old = c.bottom();
                c.advance(i % 2 == 0, height);
                assert!((1..=step).contains(&(old - c.bottom())));
            }
            let raised = c.bottom();
            assert!(raised + 9 < 720 - height + height * 192 / 240);
            for _ in 0..3 {
                assert!(!c.advance(false, height));
            }
            for _ in 0..10 {
                c.advance(false, height);
            }
            assert_eq!(c.bottom(), 708);
        }
    }

    #[test]
    fn preserve_attack_hits_and_inline_targets() {
        assert_eq!(
            target_help(
                "1~3 attack(s) with the Phys element\nTarget: 1 enemy Add: Sleep",
                true
            ),
            Some((
                "1~3 attack(s) with the Phys element",
                "Target: 1 enemy Add: Sleep"
            ))
        );
        assert_eq!(
            target_help("Ice\nWeak.  Target: All enemies", false),
            Some(("", "Target: All enemies"))
        );
        assert_eq!(target_help("Select a demon.", false), None);
    }
}
