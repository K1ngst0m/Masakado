//! Anchor party, turn badges and effects to slots throughout a turn.
use super::*;
use crate::{battle::Battle, pages::Hero, targets::Targets};
const FLOOR: i32 = 570;
const EDGE: i32 = 1230;

impl Ui {
    pub(super) fn show_targets(&self, t: &Targets) -> bool {
        self.gamepad.is_none()
            || self.hints.held
            || t.horde.is_some()
            || t.species
                .iter()
                .enumerate()
                .any(|(i, id)| t.species[..i].contains(id))
    }
    pub(super) fn target_strip(&mut self, targets: &Targets) {
        let step = (650 / targets.cells() as i32).min(80);
        let w = step - 12;
        if targets.horde.is_some() {
            self.rect([340, 674, 98, 42], INK, 235);
            self.text([340, 674, 98, 42], GOLD, 26., "Horde");
        }
        for cell in 0..targets.cells() {
            let Some(slot) = targets.draw(&self.art, &mut self.eye, cell, self.glow) else {
                continue;
            };
            let x = 642 - step * targets.cells() as i32 / 2 + step * cell as i32;
            let area = [x, 674, step - 4, w / 2 + 8];
            let marked = targets.marks & (1 << slot) != 0;
            self.rect(area, if marked { LIME } else { 0x596673 }, 255);
            self.rect([x + 2, 676, w + 4, w / 2 + 4], INK, 255);
            crate::iv_art::blit(&mut self.canvas, &self.eye, [x + 4, 678, w, w / 2], 1.);
            if targets.single().is_some() {
                self.hits.push((area, Intent::Enemy(slot)));
            }
        }
    }

    fn battle_card(&mut self, b: &Battle, i: usize, h: &Hero) {
        let x = 48 + i as i32 * 136;
        let actor = !b.auto && b.actor == i && (matches!(b.mode, 1 | 8 | 10 | 12 | 18 | 19 | 34));
        let target = b.target == Some(i);
        let lift = (self.actor_motion.lift(i) * 12.).round() as i32;
        let y = FLOOR - 100 - lift;
        let active = actor || target;
        let area = [x - lift / 4, y, 128 + lift / 2, 100 + lift];
        self.rect(
            area,
            if target {
                LIME
            } else if actor {
                0xffab0b
            } else {
                0x090809
            },
            255,
        );
        let inner = [area[0] + 2, y + 2, area[2] - 4, area[3] - 4];
        self.rect(inner, if target { 0x375e0b } else { 0x0a090a }, 250);
        self.art.sprite(
            &mut self.canvas,
            "partypanel",
            2,
            0,
            inner,
            if active { 0.28 } else { 0.10 },
        );
        let height = 46 + lift;
        self.art.portrait(
            &mut self.canvas,
            h.species,
            [x + 3, y + 3, height * 91 / 145, height],
            if h.hp > 0 { 1. } else { 0.4 },
        );
        self.align(
            [x + 34, y + 1, 95, 27],
            if target { LIME } else { PAPER },
            24.,
            &h.name,
            0.,
        );
        self.align(
            [x + 48, y + 25, 79, 24],
            GOLD,
            20.,
            &format!("Lv.{}", h.level),
            1.,
        );
        for (row, (value, max, color)) in [(h.hp, h.max_hp, 0xffbc25), (h.mp, h.max_mp, 0x59d8ff)]
            .into_iter()
            .enumerate()
        {
            let top = FLOOR - 50 + row as i32 * 24;
            self.rect([x + 5, top + 7, 48, 10], 0x484646, 255);
            let width = 48 * i32::from(value) / i32::from(max.max(1));
            if width > 0 {
                self.rect([x + 5, top + 7, width, 10], color, 255);
                self.rect([x + 5, top + 7, width, 2], PAPER, 165);
            }
            self.align(
                [x + 51, top - 1, 79, 25],
                if value == 0 { 0xff7558 } else { PAPER },
                23.,
                &format!("{value}/{max}"),
                1.,
            );
        }
        self.badges(x - 4, y - 15, h, b.order[i]);
        if b.target.is_some() {
            self.hits.push((area, Intent::Ally(i)));
            if target {
                self.rect([x + 36, y - 26, 94, 26], LIME, 255);
                self.text([x + 36, y - 26, 94, 26], INK, 22., "Target");
            }
        }
        if let Some(pose) = self.feedback.visible.smirks[i] {
            let mut bounds = pose.bounds(x);
            bounds[1] += y - 138;
            self.art
                .sprite(&mut self.canvas, "battlelow", 3, 2, bounds, pose.alpha);
        }
        let damage = self.feedback.visible.damage[i];
        if damage.amount != 0
            && !damage.draw(&self.art, &mut self.canvas, &mut self.number, x, y - 58)
        {
            self.plate([x, y - 52, 127, 46], false);
            self.text(
                [x, y - 52, 127, 46],
                if damage.amount < 0 { 0xff8866 } else { LIME },
                41.,
                &format!("{:+}", damage.amount),
            );
        }
    }
    pub(super) fn battle(&mut self, b: &Battle) {
        // Effects already draws one column per party member on the top screen.
        if b.mode == 2 && !b.auto {
            self.actions(&b.keys);
            return;
        }
        if self.effects_tail > 0 {
            return;
        }
        for (i, h) in &b.members {
            self.battle_card(b, *i, h);
        }
        if let Some(p) = &b.partner {
            // A fixed slot between the target label (ends at 208/240) and
            // live battle captions (start at 220/240), even at 16:10.
            let h = self.viewport[1];
            let y = (720 - h) / 2 + h * 210 / 240;
            self.rect([48, y, 264, 30], INK, 239);
            self.align([54, y, 106, 30], PAPER, 25., &p.name, 0.);
            self.text([160, y, 32, 30], GOLD, 21., "HP");
            self.rect([196, y + 10, 60, 10], 0x484646, 255);
            let pixels = 60 * i32::from(p.hp) / i32::from(p.max_hp);
            if pixels > 0 {
                self.rect([196, y + 10, pixels, 10], GOLD, 255);
                self.rect([196, y + 10, pixels, 2], PAPER, 165);
            }
            self.align([258, y, 50, 30], PAPER, 24., &p.hp.to_string(), 1.);
        }
        if b.auto {
            self.actions_at(&[Action(Pad::B, "Stop Auto")], EDGE, 582);
        } else if matches!(b.mode, 18 | 19 | 34) {
            if let Some(t) = b.enemies.as_ref().filter(|t| self.show_targets(t)) {
                self.target_strip(t);
            }
            if let Some(entry) = b.list.get(b.selected) {
                if let Some(range) = b.help.lines().find(|line| line.starts_with("Target:")) {
                    self.rect([925, 494, 305, 32], INK, 241);
                    self.align([932, 494, 292, 32], GOLD, 24., range, 0.);
                }
                self.move_row(entry, [925, 526, 305, 46], true);
            }
            self.actions_at(&b.keys, EDGE, 450);
        } else if !b.commands.is_empty() {
            let root = b.mode == 1;
            if root {
                self.commands(&b.commands, b.row, true, true);
            } else {
                self.battle_grid(b);
            }
            self.actions_at(&b.keys, 584, 579);
            let width = if root { 528 } else { 312 };
            let x = EDGE - width;
            if !b.help.trim().is_empty() {
                self.rect([x, 644, width, 64], 0x060507, 231);
                self.rect([x, 644, width, 2], 0xffa300, 255);
                for (i, line) in b.help.lines().take(2).enumerate() {
                    self.align(
                        [x + 4, 646 + 30 * i as i32, width - 8, 30],
                        if i == 0 { PAPER } else { GOLD },
                        25.,
                        line,
                        0.,
                    );
                }
            }
        }
    }
    pub(super) fn battle_grid(&mut self, b: &Battle) {
        let start = b.selected / 6 * 6;
        let rows = b.list.iter().enumerate().skip(start).take(6);
        let top = 638 - 43 * rows.len() as i32;
        if b.list.len() > 6 {
            self.rect([EDGE - 110, top - 34, 110, 29], INK, 239);
            self.text(
                [EDGE - 110, top - 34, 110, 29],
                GOLD,
                24.,
                &format!("{} / {}", b.selected + 1, b.list.len()),
            );
        }
        for active in [false, true] {
            for (i, entry) in rows.clone().filter(|(i, _)| (*i == b.selected) == active) {
                let lift = self.list_motion.lift(i);
                let grow = (13. * lift).round() as i32;
                let dy = (3. * lift).round() as i32;
                let y = top + 43 * (i - start) as i32;
                let area = [EDGE - 312 - grow, y - dy, 312 + grow, 42 + 2 * dy];
                self.move_row(entry, area, active);
                self.hits.push((area, Intent::Move(i)));
            }
        }
    }
}
