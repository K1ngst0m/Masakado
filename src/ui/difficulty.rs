//! The choice of difficulty in Burroughs, a page of Camp like the play log.
use super::*;
use crate::camp::Difficulty;

/// The box in the middle: where it is, and how high its title.
const BOX: Box2 = [250, 240, 780, 156];
const TITLE: i32 = 48;
const BUTTON: [i32; 2] = [168, 50];
const GAP: i32 = 70;

/// Where a button is.
fn button(i: usize) -> Box2 {
    let [x, y, w, h] = BOX;
    let [wide, tall] = BUTTON;
    [
        x + (w - GAP) / 2 - wide + i as i32 * (wide + GAP),
        y + TITLE + (h - TITLE - tall) / 2,
        wide,
        tall,
    ]
}

impl Ui {
    pub(super) fn difficulty(&mut self, v: &Difficulty) {
        self.page(glass::PAGE);
        self.rect([42, 12, 1196, 48], 0, 255);
        self.iv_name([77, 19, 540, 34], 0xffa000, "Difficulty", 0.);
        let [x, y, w, h] = BOX;
        self.rect([x + 6, y + 6, w, h], 0x101010, 150);
        self.rect(BOX, 0, 255);
        self.iv_text([x + 15, y + 9, w - 30, 32], 0xe39a0c, "Settings", 0.);
        for j in 0..h - TITLE - 4 {
            let light = 0xd0 + (j * 0x2c / (h - TITLE - 4)) as u32;
            self.rect([x + 4, y + TITLE + j, w - 8, 1], light * 0x010101, 255);
        }
        for (i, label) in Difficulty::LABELS.iter().enumerate() {
            let b @ [x, y, w, h] = button(i);
            let on = i == v.row;
            let (face, rim) = if on {
                (0x6be321, 0)
            } else {
                (0x4a494a, 0xbdbebd)
            };
            self.rounded([x - 3, y - 3, w + 6, h + 6], [9.; 4], rim, 255, None);
            self.rounded(b, [7.; 4], face, 255, None);
            let ink = if on { 0 } else { PAPER };
            self.iv_text([x, y + (h - 32) / 2 + 1, w, 32], ink, label, 0.5);
            if !v.keys.is_empty() {
                self.hits.push((b, Intent::Camp(i)));
            }
        }
        self.camp_help(v.help.join("\n").trim_end(), &v.keys);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::controls::Controls;
    use zakuro_core::services::hid::InputState;

    #[test]
    fn a_click_goes_to_the_other_one_or_takes_the_same() {
        let mut v = Difficulty {
            row: 1,
            help: ["The game's basic difficulty setting.".into(), String::new()],
            keys: vec![Action(Pad::B, "Back"), Action(Pad::A, "OK")],
        };
        let mut ui = Ui::new(None, 16. / 9.).unwrap();
        let view = View::Difficulty(v.clone());
        ui.update(&view, 1, None);
        for (i, key) in [(0, Pad::LEFT), (1, Pad::A)] {
            let [x, y, w, h] = button(i);
            let at = ((x + w / 2) as f32 / 1280., (y + h / 2) as f32 / 720.);
            let hit = ui.hit(at, false);
            assert_eq!(hit, Some(Intent::Camp(i)));
            let mut input = InputState::default();
            Controls::default().apply(&view, &mut input, hit);
            assert_eq!(input.buttons, key);
        }
        // Nothing takes a click while it comes in.
        v.keys.clear();
        ui.update(&View::Difficulty(v), 2, None);
        assert!(ui.hits.is_empty());
    }
}
