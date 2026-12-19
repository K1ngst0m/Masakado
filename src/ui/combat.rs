//! Anchor party, turn badges and effects to slots throughout a turn.
use super::*;
use crate::{battle::Battle, targets::Targets};
const EDGE: i32 = 1230;

// Some localized messages put the range after an effect in the
// middle of the second line. Keep trailing status effects with it.
fn target_help(help: &str, basic: bool) -> Option<(&str, &str)> {
    let (detail, range) = help.split_at(help.find("Target:")?);
    let header = if basic {
        detail.lines().next()?.trim()
    } else {
        ""
    };
    Some((header, range.lines().next()?.trim_end()))
}

impl Ui {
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
                        .any(|(i, id)| t.species[..i].contains(id))))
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

    pub(super) fn battle(&mut self, b: &Battle) {
        // Effects already draws one column per party member on the top screen.
        if b.mode == 2 && !b.auto {
            self.actions(&b.keys);
            return;
        }
        if self.effects_tail > 0 || self.entrance.offscreen() {
            return;
        }
        self.battle_cards(b);
        if let Some(p) = &b.partner {
            // A fixed slot between the target label (ends at 208/240) and
            // live battle captions (start at 220/240), even at 16:10.
            let h = self.viewport[1];
            let y = if b.mode == 19 {
                (720 - h) / 2 + h * 210 / 240
            } else {
                576
            };
            let acting = b.actor == 4 && (b.mode == 31 || b.auto && b.mode == 32);
            let eye = match p.id {
                3 => 457,
                4 => 456,
                5 => 458,
                _ => 0,
            };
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
            self.iv_name([left, y + 4, 178 - left, 22], 0xffffff, &p.name, 0.);
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                6,
                [182, y + 5, 24, 14],
                1.,
            );
            self.art.sprite(
                &mut self.canvas,
                "battlelow",
                0,
                8,
                [186, y + 20, 76, 5],
                1.,
            );
            let pixels = 76 * i32::from(p.hp) / i32::from(p.max_hp);
            if pixels > 0 {
                self.art.sprite(
                    &mut self.canvas,
                    "battlelow",
                    0,
                    10,
                    [186, y + 20, pixels, 5],
                    1.,
                );
            }
            self.iv_number([263, y + 3, 41, 24], 0xffffff, &p.hp.to_string(), 1.);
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
        self.entrance.apply(&mut self.canvas, b.partner.is_some());
        if b.auto {
            self.actions_at(&[Action(Pad::B, "Stop Auto")], EDGE, 582);
        } else if matches!(b.mode, 18 | 19 | 34) {
            if let Some(t) = b.enemies.as_ref().filter(|t| self.show_targets(t)) {
                self.target_strip(t);
            }
            let mut keys_y = 450;
            if let Some(entry) = b.list.get(b.selected) {
                let basic = matches!(entry.name.as_str(), "Attack" | "Shoot");
                if let Some((detail, range)) = target_help(&b.help, basic) {
                    if !detail.is_empty() {
                        keys_y -= 26;
                        self.rect([925, 468, 305, 26], INK, 241);
                        self.iv_name([932, 472, 292, 22], 0xffffff, detail, 0.);
                    }
                    self.rect([925, 494, 305, 32], INK, 241);
                    self.iv_name([932, 498, 292, 22], 0xffffff, range, 0.);
                }
                let area = [925, 526, 305, 46];
                self.move_row(entry, area, true);
                if b.mode == 19 && b.enemies.is_some() {
                    self.hits.push((area, Intent::Key(Pad::A)));
                }
            }
            self.actions_at(&b.keys, EDGE, keys_y);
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
                self.art
                    .sprite(&mut self.canvas, "common", 0, 0, [x, 644, width, 64], 1.);
                for (i, line) in b.help.lines().take(2).enumerate() {
                    self.iv_text([x + 6, 647 + 30 * i as i32, width - 12, 28], 0, line, 0.);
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

#[cfg(test)]
mod tests {
    use super::*;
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
