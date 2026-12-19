//! A full-screen host page with the game's own paper, masks and glyphs.
//! Render to an isolated texture; guest overlays and hit regions stay cached.
use super::*;
use crate::settings::{Menu, Row, Window, ASPECTS, ROWS, STEP, TOP};

impl Ui {
    pub fn pause_page(
        &mut self,
        dst: &mut Pixmap,
        menu: &Menu,
        o: &crate::Options,
        pad: Option<crate::desktop::Legends>,
    ) {
        std::mem::swap(&mut self.canvas, dst);
        self.draw_pause(menu, o, pad);
        std::mem::swap(&mut self.canvas, dst);
    }

    fn draw_pause(
        &mut self,
        menu: &Menu,
        o: &crate::Options,
        pad: Option<crate::desktop::Legends>,
    ) {
        self.canvas
            .data_mut()
            .copy_from_slice(self.panel.backdrop.data());
        self.rect([0, 0, 1280, 720], 0, 118);
        self.rect([0, 17, 1280, 60], 0, 247);
        self.rect([0, 77, 1280, 3], 0xffa300, 255);
        self.iv_text([48, 27, 690, 40], 0xffae00, "System Settings", 0.);
        self.iv_text([850, 32, 375, 30], 0xffffff, "Game paused", 1.);
        self.silver_paper([47, TOP - 7, 706, STEP * ROWS.len() as i32 + 14]);
        let p = menu.prefs;
        let toggle = |on| if on { "On" } else { "Off" }.to_owned();
        for (i, row) in ROWS.iter().enumerate() {
            let (title, value) = match row {
                Row::Resume => ("Resume", String::new()),
                Row::Window => (
                    "Display",
                    match p.window {
                        Window::Launcher => "Follow launcher",
                        Window::Windowed => "Windowed",
                        Window::Fullscreen => "Fullscreen",
                    }
                    .to_owned(),
                ),
                Row::Resolution => ("3D resolution", format!("{}x", p.resolution)),
                Row::Aspect => ("Aspect ratio", ASPECTS[p.aspect].0.to_owned()),
                Row::Interpolation => (
                    "Frame interpolation",
                    if menu.interpolation_available {
                        toggle(p.interpolation)
                    } else {
                        "Unavailable".into()
                    },
                ),
                Row::Volume => ("Volume", format!("{}%", p.volume)),
                Row::Mute => ("Mute", toggle(p.mute)),
                Row::Quit => ("Quit game", String::new()),
            };
            let y = TOP + i as i32 * STEP;
            let selected = menu.index == i;
            let text = if selected { 0xffffff } else { 0x171717 };
            if selected {
                self.rect([43, y, 714, STEP], 0, 255);
                self.rect([43, y + STEP - 3, 714, 3], 0xc20c0a, 255);
            } else {
                self.rect([55, y + STEP - 1, 690, 1], 0x444444, 213);
            }
            self.iv_text([83, y + 13, 343, 32], text, title, 0.);
            if !value.is_empty() {
                let fg = if selected { 0xadff3b } else { 0x131313 };
                self.iv_text([450, y + 14, 253, 30], fg, &value, 0.5);
                if *row != Row::Interpolation || menu.interpolation_available {
                    for (x, arrow) in [(423, 279), (716, 278)] {
                        self.art.sprite(
                            &mut self.canvas,
                            "levelupresult",
                            0,
                            if selected { arrow } else { arrow | 0x8000 },
                            [x, y + 17, 12, 24],
                            1.,
                        );
                    }
                }
            }
        }
        let ratio = ASPECTS.iter().find(|v| v.1 == o.aspect).map_or("", |a| a.0);
        self.rect([784, 110, 447, 478], 0, 222);
        self.rect([784, 110, 447, 43], 0xffa300, 255);
        self.iv_text([800, 115, 404, 32], 0, "This session", 0.);
        self.iv_text(
            [803, 173, 405, 30],
            0xffffff,
            &format!("{}x rendering     {}", o.resolution, ratio),
            0.,
        );
        self.rect([784, 227, 447, 43], 0xffa300, 255);
        self.iv_text([800, 232, 404, 32], 0, "Controls", 0.);
        let key = |p| crate::desktop::legend(p, pad);
        let actions = [
            ("Confirm", key(Pad::A)),
            ("Back", key(Pad::B)),
            ("Show controls", if pad.is_some() { "RT" } else { "F1" }),
            ("Touch screen", if pad.is_some() { "LT" } else { "Tab" }),
            ("Mapper", key(Pad::ZL)),
            ("Settings", if pad.is_some() { "L3" } else { "F6" }),
        ];
        for (i, (name, button)) in actions.into_iter().enumerate() {
            let y = 283 + 49 * i as i32;
            self.iv_text([804, y + 6, 262, 30], 0xffffff, name, 0.);
            self.art
                .sprite(&mut self.canvas, "buttonhelp", 0, 2, [1094, y, 112, 41], 1.);
            self.iv_text([1099, y + 6, 102, 29], 0, button, 0.5);
        }
        let help = if menu.error {
            "Settings could not be saved. Go back to resume without saving."
        } else {
            match ROWS[menu.index] {
                Row::Resume => "Save settings and return to the game.",
                Row::Window => "Follow launcher opens fullscreen in Big Picture mode.",
                Row::Resolution => {
                    "Takes effect on the next launch. Use 2x for smoother battles on Steam Deck."
                }
                Row::Aspect => {
                    "Takes effect on the next launch. A launch option overrides this value."
                }
                Row::Interpolation if !menu.interpolation_available => {
                    "Frame interpolation needs direct GPU presentation."
                }
                Row::Interpolation => {
                    "Generate intermediate frames without changing the speed of the game."
                }
                Row::Volume => "Adjust the volume of all game audio in steps of 5%.",
                Row::Mute => "Silence the game without changing the saved volume.",
                Row::Quit => "Return to the desktop. Save in the game first to keep your progress.",
            }
        };
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [47, 611, 1184, 74], 1.);
        self.iv_text(
            [68, 632, 1143, 30],
            if menu.error { 0xaa1010 } else { 0 },
            help,
            0.,
        );
        if menu.confirm {
            self.rect([0, 0, 1280, 720], 0, 166);
            self.silver_paper([315, 250, 650, 224]);
            self.iv_text([345, 282, 590, 35], 0, "Quit game?", 0.5);
            self.iv_text(
                [345, 331, 590, 27],
                0,
                "Unsaved progress will be lost.",
                0.5,
            );
            for (x, label, on) in [(348, "Cancel", !menu.quit), (652, "Quit", menu.quit)] {
                self.rect([x, 390, 281, 56], if on { 0 } else { 0xffffff }, 255);
                self.iv_text([x, 402, 281, 31], if on { 0xb6ff40 } else { 0 }, label, 0.5);
            }
        }
    }
}
