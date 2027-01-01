//! A full-screen host page with the game's own paper, masks and glyphs.
//! Render to an isolated texture; guest overlays and hit regions stay cached.
use super::*;
use crate::settings::{
    Menu, Row, Window, ASPECTS, BAR, CRT_SPEEDS, STEP, TOP, TOWN_LISTS, VISIBLE,
};

impl Ui {
    pub fn pause_page(
        &mut self,
        dst: &mut Canvas,
        menu: &Menu,
        o: &crate::Options,
        pad: Option<crate::desktop::Legends>,
    ) {
        std::mem::swap(&mut self.canvas, dst);
        // Preview the pending choice without changing the cached gameplay
        // overlay. Only a successful resume applies the new setting.
        let saved = std::mem::replace(&mut self.iv_font.smooth, menu.prefs.smooth_fonts);
        self.draw_pause(menu, o, pad);
        self.iv_font.smooth = saved;
        std::mem::swap(&mut self.canvas, dst);
    }

    fn draw_pause(
        &mut self,
        menu: &Menu,
        o: &crate::Options,
        pad: Option<crate::desktop::Legends>,
    ) {
        let whole = [0, 0, 1280, 720];
        crate::iv_art::blit(&mut self.canvas, &self.panel.backdrop, whole, 1.);
        self.rect([0, 0, 1280, 720], 0, 118);
        self.rect([0, 17, 1280, 60], 0, 247);
        self.rect([0, 77, 1280, 3], 0xffa300, 255);
        // Host menus keep their physical bindings when gameplay is remapped.
        // Show the current button preset until the confirmed restart.
        let navigation =
            crate::desktop::bindings::Bindings::default().with_buttons(o.prefs.mods.buttons.name());
        let keys = [Pad::A, Pad::B].map(|p| navigation.legend(p, pad));
        if menu.manager.active() {
            self.mod_manager(&menu.manager, menu.prefs.mods.hd, keys);
            return;
        }
        self.iv_text(
            [48, 27, 690, 40],
            0xffae00,
            if menu.cheats_page {
                "Cheats"
            } else if menu.camera_page {
                crate::i18n::CAMERA
            } else if menu.mods_page {
                "Mods"
            } else {
                "System Settings"
            },
            0.,
        );
        self.iv_text([850, 32, 375, 30], 0xffffff, "Game paused", 1.);
        if let Some(b) = &menu.backups {
            self.backup_page(b);
            return;
        }
        if let Some(editor) = &menu.editor {
            self.bind_page(editor, &menu.prefs.bindings, pad);
            return;
        }
        let rows = menu.rows();
        let first = menu.first();
        let shown = STEP * rows.len().min(VISIBLE) as i32;
        self.silver_paper([47, TOP - 7, 706, shown + 14]);
        // A page that scrolls has its bar on the right.
        let (end, middle, room) = if menu.scrolls() {
            self.scroll_track([726, TOP, 22, shown], first, VISIBLE, rows.len());
            (BAR, 438, 262)
        } else {
            (757, 450, 253)
        };
        let p = menu.prefs;
        let toggle = |on| if on { "On" } else { "Off" }.to_owned();
        for (i, row) in rows.iter().enumerate().skip(first).take(VISIBLE) {
            let (title, value) = match row {
                Row::Update => ("Game update", toggle(o.addons.update.is_some())),
                Row::Dlc => ("DLC", toggle(o.addons.dlc.is_some())),
                Row::Cheats => ("Cheats", String::new()),
                Row::Neutral => (
                    "Neutral range",
                    format!("-{} to +{}", p.neutral_limit, p.neutral_limit),
                ),
                Row::Visual => (
                    "Screen effects",
                    ["Original", "Reduce ghosting", "Remove bloom"][p.visual_fix as usize]
                        .to_owned(),
                ),
                Row::Fiends => ("Enable Fiend spawns", "This area".to_owned()),
                Row::Return if menu.cheats_page => ("Back to mods", String::new()),
                Row::Alignment => (crate::i18n::IV_ALIGNMENT, toggle(p.show_alignment)),
                Row::Movies => ("Movies", crate::i18n::language(p.movie_policy)),
                Row::Interface => ("PC interface", crate::i18n::language(p.ui_locale)),
                Row::Text => ("Game text", crate::i18n::language(p.text_locale)),
                Row::Packages => ("Mod packages", menu.manager.mods.summary()),
                Row::Packs => (crate::i18n::TEXTURE_PACKS, String::new()),
                Row::Mods => ("Mods", String::new()),
                Row::Return => ("Back to settings", String::new()),
                Row::Voice => (
                    "Voice language",
                    if p.mods.japanese {
                        "Japanese"
                    } else {
                        "English"
                    }
                    .to_owned(),
                ),
                Row::Textures => ("HD textures", toggle(p.mods.hd)),
                Row::Buttons => (
                    "Button icons",
                    match p.mods.buttons {
                        crate::mods::Buttons::Default => "Default",
                        crate::mods::Buttons::Normal => "PS normal",
                        crate::mods::Buttons::Flipped => "PS flipped",
                    }
                    .to_owned(),
                ),
                Row::Install => ("Install mod", String::new()),
                Row::Remove => (crate::i18n::PACK_REMOVE, crate::i18n::ADD_ON_CONTENT.into()),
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
                Row::Output => {
                    let (w, h) = crate::settings::OUTPUTS[p.output];
                    (
                        "Window size",
                        if w == 0 {
                            "Auto".into()
                        } else {
                            format!("{w} x {h}")
                        },
                    )
                }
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
                Row::FontRendering => (
                    crate::i18n::IV_FONT_RENDERING,
                    if p.smooth_fonts {
                        crate::i18n::IV_FONT_SMOOTH
                    } else {
                        crate::i18n::IV_FONT_ORIGINAL
                    }
                    .to_owned(),
                ),
                Row::MapOverlap => (
                    "Minimap overlap",
                    if p.map_always_see_through {
                        "Always see-through"
                    } else if p.map_see_through {
                        "See-through"
                    } else {
                        "Hide"
                    }
                    .to_owned(),
                ),
                Row::BattleUi => (
                    "Battle UI",
                    if p.modern_battle_ui {
                        "Modern"
                    } else {
                        "Traditional"
                    }
                    .to_owned(),
                ),
                Row::CrtSpeed => (
                    "Gauntlet BG Effect Speed",
                    CRT_SPEEDS[p.crt_speed].0.to_owned(),
                ),
                Row::TownList => ("Town list design", TOWN_LISTS[p.town_list].to_owned()),
                Row::Speed => (
                    "Fast forward",
                    format!("{:.1}x", p.speed_tenths as f32 / 10.),
                ),
                Row::SpeedInput => (
                    "Fast forward input",
                    format!(
                        "{} {}{}",
                        if p.speed_toggle { "Toggle" } else { "Hold" },
                        p.bindings.boost_key().name(),
                        if p.speed_trigger { " / RT" } else { "" }
                    ),
                ),
                Row::Volume => ("Volume", format!("{}%", p.volume)),
                Row::Mute => ("Mute", toggle(p.mute)),
                Row::Camera | Row::CameraMode => (crate::i18n::CAMERA, p.camera.mode().to_owned()),
                Row::Sensitivity => (
                    crate::i18n::CAMERA_SENSITIVITY,
                    format!("{}%", p.camera.mouse_sensitivity),
                ),
                Row::InvertY => (crate::i18n::CAMERA_INVERT, toggle(p.camera.invert_mouse_y)),
                Row::Controls => ("Control bindings", String::new()),
                Row::Backups => ("Save backups", String::new()),
                Row::Quit => ("Quit game", String::new()),
            };
            let y = TOP + (i - first) as i32 * STEP;
            let selected = menu.index == i;
            let text = if selected { 0xffffff } else { 0x171717 };
            if selected {
                self.rect([43, y, end - 43, STEP], 0, 255);
                self.rect([43, y + STEP - 3, end - 43, 3], 0xc20c0a, 255);
            } else {
                self.rect([55, y + STEP - 1, end - 67, 1], 0x444444, 213);
            }
            self.iv_text([83, y + 6, 335, 32], text, title, 0.);
            if !value.is_empty() {
                let fg = if selected { 0xadff3b } else { 0x131313 };
                self.iv_text([middle, y + 7, room, 30], fg, &value, 0.5);
                if !matches!(row, Row::Packages | Row::Update | Row::Dlc)
                    && (*row != Row::Interpolation || menu.interpolation_available)
                {
                    for (x, arrow) in [(423, 279), (middle + room + 2, 278)] {
                        self.art.sprite(
                            &mut self.canvas,
                            "levelupresult",
                            0,
                            if selected { arrow } else { arrow | 0x8000 },
                            [x, y + 8, 12, 24],
                            1.,
                        );
                    }
                }
            }
        }
        let ratio = ASPECTS.iter().find(|v| v.1 == o.aspect).map_or("", |a| a.0);
        self.rect([784, 110, 447, 478], 0, 222);
        self.rect([784, 110, 447, 43], 0xffa300, 255);
        self.iv_text([800, 118, 404, 32], 0, "This session", 0.);
        self.iv_text(
            [803, 173, 405, 30],
            0xffffff,
            &format!("{}x rendering     {}", o.resolution, ratio),
            0.,
        );
        self.rect([784, 227, 447, 43], 0xffa300, 255);
        self.iv_text([800, 235, 404, 32], 0, "Controls", 0.);
        let p_bindings = menu.prefs.bindings;
        let key = |p| p_bindings.legend(p, pad);
        let actions = [
            ("Confirm", keys[0]),
            ("Back", keys[1]),
            (
                "Show controls",
                if pad.is_none() {
                    "F1"
                } else if p_bindings.playstation() {
                    "R2"
                } else {
                    "RT"
                },
            ),
            (
                "Touch screen",
                if pad.is_none() {
                    "Tab"
                } else if p_bindings.playstation() {
                    "L2"
                } else {
                    "LT"
                },
            ),
            ("Mapper", key(Pad::ZL)),
            ("Settings", if pad.is_some() { "L3" } else { "F6" }),
        ];
        if menu.mods_page {
            let active = [
                o.prefs.mods.japanese || o.prefs.movie_policy == "ja",
                o.prefs.mods.hd && menu.manager.textures.live.mounted().is_some(),
                o.prefs.mods.buttons == crate::mods::Buttons::Normal,
                o.prefs.mods.buttons == crate::mods::Buttons::Flipped,
            ];
            for (i, name) in ["Undub", "HD textures", "PS normal", "PS flipped"]
                .into_iter()
                .enumerate()
            {
                let y = 394 + 45 * i as i32;
                self.iv_text([804, y, 207, 27], 0xffffff, name, 0.);
                let (message, color) = if active[i]
                    && menu.installed[i]
                    && !menu.manager.safe
                    && menu.manager.mods.failure().is_none()
                {
                    (crate::i18n::MOD_NOW, 0xadff3b)
                } else if menu.installed[i] {
                    (crate::i18n::IV_INSTALLED, 0xffffff)
                } else {
                    (crate::i18n::IV_NOT_INSTALLED, 0xc4c4c4)
                };
                self.iv_text([1004, y, 205, 27], color, message, 1.);
            }
        }
        for (i, (name, button)) in actions
            .into_iter()
            .take(if menu.mods_page { 2 } else { 6 })
            .enumerate()
        {
            let y = 283 + 49 * i as i32;
            self.menu_key(y, name, button);
        }
        let help = if let Some(message) = menu.notice {
            message
        } else if menu.error {
            "Settings could not be saved. Go back to resume without saving."
        } else {
            match rows[menu.index] {
                Row::Update | Row::Dlc => {
                    "Shows current use. Choose or remove a decrypted USA CIA for next launch."
                }
                Row::Cheats => "Optional route, encounter and screen settings.",
                Row::Return if menu.cheats_page => {
                    "Return to Mods. Range and effects apply on next launch."
                }
                Row::Neutral => {
                    "Changes the inclusive range at next launch. Cannot undo a route lock."
                }
                Row::Visual => "Restart to apply. Disable other code mods before changing effects.",
                Row::Fiends => "Use in a Fiend area. Resume and approach its trigger. Save first.",
                Row::Alignment => crate::i18n::IV_ALIGNMENT_HELP,
                Row::Interface => "Choose the interface language. Restart to apply.",
                Row::Text => "Other languages require a matching game text package.",
                Row::Packages => "Turn packages on or off. Apply to restart.",
                Row::Packs => crate::i18n::IV_INSTALL_AND_MANAGE_PACKS_HERE,
                Row::Mods => "Install mods or choose voices, textures and button icons.",
                Row::Return if menu.mods_page => "Changes take effect on the next launch.",
                Row::Movies | Row::Voice => "Japanese voices and movies require Undub.",
                Row::Textures => "Use the selected texture pack. Restart to apply changes.",
                Row::Buttons => {
                    "Normal confirms with Circle, flipped with Cross. Restart to apply."
                }
                Row::Install => "Choose a mod ZIP, Undub or PlayStation button archive.",
                Row::Remove => crate::i18n::MOD_REMOVE_HINT,
                Row::Resume => "Save settings and return to the game.",
                Row::Window => "Follow launcher opens fullscreen in Big Picture mode.",
                Row::Output => "Window size on next launch. Fullscreen follows the display. 3D resolution is independent.",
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
                Row::FontRendering => crate::i18n::IV_FONT_HELP,
                Row::MapOverlap => {
                    "Hide or fade the minimap behind field signs, or always fade it."
                }
                Row::BattleUi if p.modern_battle_ui => {
                    "Full-length cards, with skills listed on the right."
                }
                Row::BattleUi => "Skills on the portraits and short cards, as on the 3DS.",
                Row::CrtSpeed => {
                    "How fast the lines and dots move on the battle portraits and menus."
                }
                Row::TownList => match TOWN_LISTS[p.town_list] {
                    "A" => "Like the bottom screen, fading out on the right.",
                    "B" => "Like the bottom screen, fading out on the left.",
                    "C" => "The bottom screen's rows inside a dark frame.",
                    _ => "Glossy rows inside a dark frame, with green text.",
                },
                Row::Speed => {
                    "Speed up exploration, dialogue and combat. Change the key in Control bindings."
                }
                Row::SpeedInput => {
                    "Assign RT to fast forward instead of Inspect. F1 still inspects."
                }
                Row::Volume => "Adjust the volume of all game audio in steps of 5%.",
                Row::Mute => "Silence the game without changing the saved volume.",
                Row::Camera | Row::CameraMode if p.camera.free_camera => {
                    if pad.is_some() {
                        crate::i18n::CAMERA_PAD
                    } else {
                        crate::i18n::CAMERA_HELP
                    }
                }
                Row::Camera | Row::CameraMode => crate::i18n::CAMERA_IV_DRAG,
                Row::Sensitivity => crate::i18n::CAMERA_SPEED_HELP,
                Row::InvertY => crate::i18n::CAMERA_INVERT_HELP,
                Row::Return => "Return to system settings.",
                Row::Controls => "Change the keyboard and controller buttons used in game.",
                Row::Backups => "Back up both slots and ExtData or restore a previous backup.",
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

impl Ui {
    fn menu_key(&mut self, y: i32, name: &str, button: &str) {
        self.iv_text([804, y + 8, 262, 30], 0xffffff, name, 0.);
        self.art
            .sprite(&mut self.canvas, "buttonhelp", 0, 2, [1094, y, 112, 41], 1.);
        if !self.button_glyph(button, [1099, y + 2, 102, 37], 0, false) {
            self.iv_text([1099, y + 8, 102, 29], 0, button, 0.5);
        }
    }
    fn mod_manager(&mut self, m: &crate::manager::Menu, hd: bool, keys: [&str; 2]) {
        self.iv_text([48, 27, 1080, 40], 0xffae00, &m.heading(), 0.);
        let rows = m.rows();
        self.silver_paper([47, TOP - 7, 706, STEP * rows.len() as i32 + 14]);
        for (i, (title, value)) in rows.iter().enumerate() {
            let y = TOP + i as i32 * STEP;
            let selected = m.row == i;
            if selected {
                self.rect([43, y, 714, STEP], 0, 255);
                self.rect([43, y + STEP - 3, 714, 3], 0xc20c0a, 255);
            }
            self.iv_text(
                [68, y + 6, if value.is_empty() { 655 } else { 472 }, 32],
                if selected { 0xffffff } else { 0x171717 },
                title,
                0.,
            );
            if !value.is_empty() {
                self.iv_text(
                    [540, y + 6, 182, 32],
                    if selected { 0xadff3b } else { 0x171717 },
                    value,
                    1.,
                );
            }
        }
        self.rect([784, 110, 447, 206], 0, 225);
        let mut title = crate::i18n::IV_MOD_PACKAGES.to_owned();
        let mut detail = m.mods.summary();
        let mut info = String::new();
        if let Some((left, right)) = m.mods.review() {
            title = m.mods.title().into();
            detail = left;
            info = right;
        }
        if matches!(
            m.page,
            crate::manager::Page::Addons | crate::manager::Page::Remove(_)
        ) {
            title = crate::i18n::ADD_ON_CONTENT.into();
            detail = crate::i18n::PACK_REMOVE.into();
        }
        if let crate::manager::Page::Install(addon) = m.page {
            title = crate::i18n::MOD_REVIEW.into();
            detail = addon.label().into();
            info = format!("{}   {}", crate::i18n::MOD_NEXT, crate::i18n::ON);
        }
        if let crate::manager::Page::Textures(screen) = m.page {
            title = format!(
                "{}    {}",
                crate::i18n::IV_HD_TEXTURES,
                if hd {
                    crate::i18n::ON
                } else {
                    crate::i18n::OFF
                }
            );
            (detail, info) = m.textures.summary(screen).unwrap_or_default();
        }
        if m.page == crate::manager::Page::Packages {
            if let Some(action) = m.mods.retry_hint(&m.notice) {
                detail = crate::i18n::MOD_NO_CHANGE.into();
                info = action.into();
            }
        }
        self.iv_text([795, 128, 420, 33], 0xffae00, &title, 0.);
        self.iv_text([795, 183, 420, 30], 0xffffff, &detail, 0.);
        self.iv_text([795, 233, 420, 30], 0xffffff, &info, 0.);
        self.rect([784, 329, 447, 119], 0, 225);
        self.menu_key(342, crate::i18n::SELECT, keys[0]);
        if m.page != crate::manager::Page::Recovery {
            self.menu_key(393, crate::i18n::BACK, keys[1]);
        }
        self.silver_paper([47, 613, 1184, 72]);
        self.iv_text([68, 631, 1143, 32], 0, m.hint(), 0.);
    }
    fn bind_page(
        &mut self,
        editor: &crate::desktop::bindings::Editor,
        bindings: &crate::desktop::bindings::Bindings,
        pad: Option<crate::desktop::Legends>,
    ) {
        use crate::desktop::bindings::{label, BUTTONS, FIRST, FOOTER, HEIGHT, KEYS};
        self.rect([75, 86, 1130, 37], 0xffa300, 255);
        for (x, title) in [(95, "Game action"), (540, "Keyboard"), (880, "Controller")] {
            self.iv_text([x, 89, 295, 30], 0, title, 0.);
        }
        self.silver_paper([75, FIRST, 1130, HEIGHT * KEYS as i32]);
        for i in 0..KEYS {
            let y = FIRST + HEIGHT * i as i32;
            let active = editor.row == i;
            if active {
                self.rect([75, y, 1130, HEIGHT], 0, 252);
            } else if i % 2 == 1 {
                self.rect([75, y, 1130, HEIGHT], 0, 22);
            }
            let ink = if active { 0xffffff } else { 0x111111 };
            let title = match i {
                2 => "Extra / Effects",
                3 => "Camp / End",
                7 => "Select / Minimap zoom (pad)",
                _ => label(i),
            };
            self.iv_name([95, y + 2, 390, 22], ink, title, 0.);
            for (dev, x) in [(false, 520), (true, 860)] {
                if dev && (BUTTONS..KEYS - 2).contains(&i) {
                    self.iv_name(
                        [x + 20, y + 2, 310, 22],
                        if active { 0xbababa } else { 0x515151 },
                        if i == KEYS - 3 {
                            "RT (optional)"
                        } else {
                            "Left stick  (fixed)"
                        },
                        0.,
                    );
                    continue;
                }
                let focus = active && dev == editor.pad;
                let caption = if focus && editor.waiting {
                    if dev {
                        "Press a button"
                    } else {
                        "Press a key"
                    }
                } else {
                    bindings.caption(i, dev.then_some(pad.unwrap_or_default()))
                };
                if focus {
                    self.rect([x, y + HEIGHT - 2, 335, 2], 0xcb0a02, 255);
                    self.iv_name([x + 4, y + 2, 14, 22], 0xb6ff40, ">", 0.);
                }
                let color = if focus { 0xb6ff40 } else { ink };
                let rect = [x + 20, y + 2, 310, 22];
                if dev && i >= KEYS - 2 && !editor.waiting {
                    self.iv_name(rect, color, &format!("LT + {caption}"), 0.);
                } else if !dev || !self.button_glyph(caption, rect, color, true) {
                    self.iv_name(rect, color, caption, 0.);
                }
            }
        }
        for (i, bounds) in FOOTER.into_iter().enumerate() {
            let [x, y, w, h] = bounds;
            let active = editor.row == KEYS && i == usize::from(editor.pad);
            if active {
                self.rect(bounds, 0x000000, 255);
                self.rect([x, y + h - 3, w, 3], 0xcb0a02, 255);
            } else {
                self.silver_paper(bounds);
            }
            self.iv_name(
                [x, y + 2, w, 24],
                if active { 0xb6ff40 } else { 0x111111 },
                ["Restore defaults", "Done"][i],
                0.5,
            );
        }
        self.art
            .sprite(&mut self.canvas, "common", 0, 0, [75, 621, 1130, 74], 1.);
        let help = if editor.reserved {
            "Reserved input. Try another or cancel with Esc or L3."
        } else if editor.waiting {
            "Used controls will swap. Cancel with Esc, L3 or a click."
        } else if editor.row == KEYS {
            if editor.pad {
                "Return to settings. Resume saves your changes."
            } else if bindings.is_default() {
                "Keyboard and controller bindings are at their defaults."
            } else {
                "Reset all keyboard and controller bindings."
            }
        } else if editor.row >= KEYS - 2 {
            "Hold LT and tap the button in the field. Loading requires unchanged save files."
        } else if editor.row == KEYS - 3 {
            "Set the fast forward key. Enable RT in Fast forward input."
        } else if editor.row >= BUTTONS {
            "Choose a movement key. The left stick always controls movement."
        } else {
            "Choose a binding. Back returns to settings. Resume saves your changes."
        };
        self.iv_text(
            [94, 641, 1094, 31],
            if editor.reserved { 0xab1208 } else { 0 },
            help,
            0.,
        );
    }
}

impl Ui {
    fn backup_page(&mut self, b: &crate::saves::browser::Browser) {
        use crate::saves::browser::{COUNT, FIRST, STEP};
        self.silver_paper([50, 98, 1180, 444]);
        self.rect(
            [50, 98, 1180, 62],
            if b.row == 0 { 0 } else { 0xffffff },
            255,
        );
        self.iv_text(
            [77, 111, 465, 34],
            if b.row == 0 { 0xb6ff40 } else { 0 },
            "Back up now",
            0.,
        );
        self.iv_text(
            [558, 114, 634, 29],
            if b.row == 0 { 0xffffff } else { 0 },
            "Both save slots and ExtData",
            1.,
        );
        self.rect([50, 160, 1180, 56], 0xffa300, 255);
        for (x, s) in [(77, "Local time"), (450, "Slot 1"), (832, "Slot 2")] {
            self.iv_text([x, 172, 301, 30], 0, s, 0.);
        }
        if b.count() == 0 {
            self.iv_text([77, 343, 1110, 35], 0, "No backups available", 0.5);
        }
        for (i, r) in b.visible.iter().enumerate() {
            let y = FIRST + i as i32 * STEP;
            let active = i + b.first + 1 == b.row;
            let c = if active { 0xffffff } else { 0x121212 };
            if active {
                self.rect([50, y, 1153, STEP], 0, 250);
                self.rect([50, y + STEP - 3, 1153, 3], 0xca1407, 255);
            } else if i % 2 == 1 {
                self.rect([50, y, 1153, STEP], 0, 27);
            }
            self.iv_text(
                [77, y + 11, 343, 30],
                if active { 0xb6ff40 } else { c },
                &r.when,
                0.,
            );
            if let Some(slots) = &r.slots {
                for (x, s) in [450, 832].into_iter().zip(slots) {
                    self.iv_text([x, y + 11, 350, 30], c, s, 0.);
                }
            } else {
                self.iv_text(
                    [450, y + 11, 680, 30],
                    if active { 0xff976b } else { 0xa41002 },
                    "Verification failed",
                    0.,
                );
            }
        }
        if b.count() > COUNT {
            self.scroll_track(
                [1205, FIRST, 22, STEP * COUNT as i32],
                b.first,
                COUNT,
                b.count(),
            );
        }
        if b.confirm {
            self.rect([50, 548, 1180, 141], 0, 250);
            self.iv_text(
                [68, 556, 1140, 32],
                0xffffff,
                "Restore both slots and restart? Unsaved progress will be lost.",
                0.5,
            );
            for (x, label, active) in [(278, "Cancel", !b.replace), (652, "Restore", b.replace)] {
                self.rect(
                    [x, 604, 350, 62],
                    if active { 0xffa300 } else { 0xcccccc },
                    255,
                );
                self.iv_text([x, 619, 350, 32], 0, label, 0.5);
            }
        } else {
            let count = if b.row == 0 {
                format!("Backups    {}", b.count())
            } else {
                format!("{} / {}", b.row, b.count())
            };
            self.iv_text([58, 554, 340, 31], 0xffffff, &count, 0.);
            self.iv_text(
                [430, 554, 779, 31],
                0xffffff,
                "Left / Right    Page        Back    Settings",
                1.,
            );
            self.art
                .sprite(&mut self.canvas, "common", 0, 0, [50, 601, 1180, 82], 1.);
            let invalid = b.invalid_selection();
            let hint = b.message.unwrap_or(if b.row == 0 {
                "Only progress already saved in game is included."
            } else if invalid {
                "This backup failed verification. Choose another backup."
            } else {
                "Select a backup to restore it. Your current saves will be backed up first."
            });
            self.iv_text(
                [70, 624, 1138, 30],
                if b.failed || invalid { 0xa51003 } else { 0 },
                hint,
                0.,
            );
        }
    }
}
