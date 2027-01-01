//! Host preferences share Dagda's field names. A launch override must
//! never get copied back to disk by an unrelated edit in the pause menu.
use crate::{projection, Result};
#[cfg(test)]
use std::fs;
use std::path::Path;
use toml_edit::{value, DocumentMut};

pub const OUTPUTS: [(u32, u32); 5] = [
    (0, 0),
    (1280, 720),
    (1920, 1080),
    (2560, 1440),
    (3840, 2160),
];
pub const MAX_SCALE: u32 = 9;
pub const ASPECTS: [(&str, f32); 4] = [
    ("16:10", projection::TALL),
    ("16:9", projection::WIDE),
    ("21:9", projection::ULTRA),
    ("5:3", projection::BASE),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Window {
    #[default]
    Launcher,
    Windowed,
    Fullscreen,
}

pub const MOVIE_POLICIES: &[&str] = &["auto", "en", "ja"];
pub const UI_LANGUAGES: &[&str] = &["en", "ja", "zh-Hans"];
pub const TEXT_LANGUAGES: &[&str] = &[
    "en", "ja", "zh-Hans", "ko", "fr", "de", "es", "it", "pt-BR", "ru",
];
pub fn language<'a>(choices: &[&'a str], code: &str) -> Result<&'a str> {
    choices
        .iter()
        .copied()
        .find(|v| *v == code)
        .ok_or_else(|| format!("Unknown language {code}").into())
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub effects: crate::display::Effects,
    pub text_locale: &'static str,
    pub ui_locale: &'static str,
    pub movie_policy: &'static str,
    pub mods: crate::mods::Selection,
    pub bindings: crate::desktop::bindings::Bindings,
    pub window: Window,
    pub resolution: u32,
    pub output: usize,
    pub aspect: usize,
    pub interpolation: bool,
    pub smooth_fonts: bool,
    pub speed_tenths: u8,
    pub speed_toggle: bool,
    pub speed_trigger: bool,
    pub show_alignment: bool,
    pub neutral_limit: u8,
    pub visual_fix: u8,
    pub map_see_through: bool,
    pub map_always_see_through: bool,
    // Modern: full-length cards with the skills to the side. Traditional: the
    // skills on the portraits and short cards in menus, as on the 3DS.
    pub modern_battle_ui: bool,
    // Which of CRT_SPEEDS the lines and dots on the battle cards move at.
    pub crt_speed: usize,
    // Which of TOWN_LISTS the towns' destinations are drawn as.
    pub town_list: usize,
    pub camera: mido::camera::Settings,
    pub volume: u8,
    pub mute: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            effects: Default::default(),
            text_locale: "en",
            ui_locale: "en",
            movie_policy: "auto",
            mods: Default::default(),
            bindings: Default::default(),
            window: Window::Launcher,
            resolution: 2,
            output: 0,
            aspect: 0,
            interpolation: true,
            smooth_fonts: false,
            speed_tenths: 20,
            speed_toggle: false,
            speed_trigger: false,
            show_alignment: false,
            neutral_limit: 8,
            visual_fix: 0,
            map_see_through: false,
            map_always_see_through: false,
            modern_battle_ui: false,
            crt_speed: CRT_NORMAL,
            town_list: TOWN_MIRRORED,
            camera: Default::default(),
            volume: 100,
            mute: false,
        }
    }
}
pub(crate) use ::mido::pacing::steam_deck;

fn document(data: &Path) -> Result<DocumentMut> {
    mido::profile::read_settings(data)
}
impl Settings {
    pub fn load(data: &Path) -> Result<Self> {
        let d = document(data)?;
        let mut p = Self {
            effects: crate::display::Effects::read(&d),
            bindings: crate::desktop::bindings::Bindings::load(&d),
            ..Self::default()
        };
        let flag = |name| d.get(name).and_then(|item| item.as_bool());
        if flag("fullscreen") == Some(true) {
            p.window = Window::Fullscreen;
        } else if flag("follow_launcher") == Some(false)
            || (flag("fullscreen") == Some(false) && flag("follow_launcher").is_none())
        {
            p.window = Window::Windowed;
        }
        if let Some(n) = d.get("resolution").and_then(|v| v.as_integer()) {
            p.resolution = n.clamp(1, MAX_SCALE as i64) as u32;
        }
        if let Some(n) = d.get("output_height").and_then(|v| v.as_integer()) {
            p.output = OUTPUTS
                .iter()
                .position(|&(_, h)| h as i64 == n)
                .unwrap_or(0);
        }
        if let Some(aspect) = d.get("aspect").and_then(|v| v.as_str()) {
            if let Some(i) = ASPECTS.iter().position(|a| a.0 == aspect) {
                p.aspect = i;
            } else {
                log::warn!("Unknown aspect in settings.toml: {aspect}");
            }
        }
        if let Some(n @ (15 | 20 | 25 | 30)) = d.get("speed_tenths").and_then(|v| v.as_integer()) {
            p.speed_tenths = n as u8;
        }
        p.speed_toggle = flag("speed_toggle").unwrap_or(false);
        p.speed_trigger = flag("speed_trigger").unwrap_or(false);
        if let Some(n @ (8 | 10 | 12)) = d.get("neutral_limit").and_then(|v| v.as_integer()) {
            p.neutral_limit = n as u8;
        }
        if let Some(n @ 0..=2) = d.get("visual_fix").and_then(|v| v.as_integer()) {
            p.visual_fix = n as u8;
        }
        p.show_alignment = flag("show_alignment").unwrap_or(false);
        p.smooth_fonts = d.get("font_rendering").and_then(|v| v.as_str()) == Some("smooth");
        p.interpolation = flag("interpolation").unwrap_or(true);
        p.map_see_through = flag("map_see_through").unwrap_or(false);
        p.map_always_see_through = flag("map_always_see_through").unwrap_or(false);
        // Honor an explicit battle preference, including the preview's inverse key.
        p.modern_battle_ui = flag("modern_battle_ui")
            .or_else(|| flag("skills_on_portraits").map(|on| !on))
            .unwrap_or(p.modern_battle_ui);
        if let Some(name) = d.get("crt_speed").and_then(|v| v.as_str()) {
            if let Some(i) = CRT_SPEEDS.iter().position(|s| s.0 == name) {
                p.crt_speed = i;
            }
        }
        if let Some(name) = d.get("town_list").and_then(|v| v.as_str()) {
            if let Some(i) = TOWN_LISTS.iter().position(|s| *s == name) {
                p.town_list = i;
            }
        }
        p.camera.free_camera = flag("free_camera").unwrap_or(true);
        p.camera.invert_mouse_y = flag("invert_mouse_y").unwrap_or(false);
        if let Some(n) = d.get("mouse_sensitivity").and_then(|v| v.as_integer()) {
            p.camera.mouse_sensitivity = n.clamp(10, 300) as u16;
        }
        if let Some(s) = d.get("ui_locale").and_then(|v| v.as_str()) {
            p.ui_locale = language(UI_LANGUAGES, s)?;
        }
        if let Some(s) = d.get("text_locale").and_then(|v| v.as_str()) {
            p.text_locale = language(TEXT_LANGUAGES, s)?;
        }
        if let Some(s) = d.get("movie_policy").and_then(|v| v.as_str()) {
            p.movie_policy = language(MOVIE_POLICIES, s)?;
        }
        p.mods.japanese = d
            .get("voice_locale")
            .or_else(|| d.get("voice"))
            .and_then(|v| v.as_str())
            == Some("ja");
        p.mods.hd = flag("hd_textures").unwrap_or(false);
        if let Some(v) = d.get("buttons").and_then(|v| v.as_str()) {
            p.mods.buttons = crate::mods::Buttons::parse(v).unwrap_or_default();
        }
        p.mute = flag("mute").unwrap_or(false);
        if let Some(n) = d.get("volume").and_then(|v| v.as_integer()) {
            p.volume = n.clamp(0, 100) as u8;
        }
        Ok(p)
    }

    #[cfg(test)]
    pub fn save_changes(self, old: Self, data: &Path) -> Result<()> {
        self.save_in(old, data, None)
    }
    pub fn save_in(
        self,
        old: Self,
        data: &Path,
        batch: Option<&mut ::mido::mods::transaction::Batch>,
    ) -> Result<()> {
        if self == old {
            return Ok(());
        }
        let mut d = document(data)?;
        self.bindings.write(&old.bindings, &mut d)?;
        if old.movie_policy != self.movie_policy {
            d["movie_policy"] = value(self.movie_policy);
        }
        if old.text_locale != self.text_locale {
            d["text_locale"] = value(self.text_locale);
        }
        if old.ui_locale != self.ui_locale {
            d["ui_locale"] = value(self.ui_locale);
        }
        if old.mods.japanese != self.mods.japanese {
            d["voice_locale"] = value(if self.mods.japanese { "ja" } else { "en" });
            d["voice"] = value(if self.mods.japanese { "ja" } else { "en" });
        }
        if old.mods.hd != self.mods.hd {
            d["hd_textures"] = value(self.mods.hd);
        }
        if old.mods.buttons != self.mods.buttons {
            d["buttons"] = value(self.mods.buttons.name());
        }
        if old.window != self.window {
            d["fullscreen"] = value(self.window == Window::Fullscreen);
            d["follow_launcher"] = value(self.window == Window::Launcher);
        }
        if old.output != self.output {
            d["output_height"] = value(i64::from(OUTPUTS[self.output].1));
        }
        if old.resolution != self.resolution {
            d["resolution"] = value(self.resolution as i64);
        }
        if old.aspect != self.aspect {
            d["aspect"] = value(ASPECTS[self.aspect].0);
        }
        if old.speed_tenths != self.speed_tenths {
            d["speed_tenths"] = value(i64::from(self.speed_tenths));
        }
        if old.speed_toggle != self.speed_toggle {
            d["speed_toggle"] = value(self.speed_toggle);
        }
        if old.speed_trigger != self.speed_trigger {
            d["speed_trigger"] = value(self.speed_trigger);
        }
        if old.neutral_limit != self.neutral_limit {
            d["neutral_limit"] = value(i64::from(self.neutral_limit));
        }
        if old.visual_fix != self.visual_fix {
            d["visual_fix"] = value(i64::from(self.visual_fix));
        }
        if old.show_alignment != self.show_alignment {
            d["show_alignment"] = value(self.show_alignment);
        }
        if old.smooth_fonts != self.smooth_fonts {
            d["font_rendering"] = value(if self.smooth_fonts {
                "smooth"
            } else {
                "original"
            });
        }
        if old.map_see_through != self.map_see_through {
            d["map_see_through"] = value(self.map_see_through);
        }
        if old.map_always_see_through != self.map_always_see_through {
            d["map_always_see_through"] = value(self.map_always_see_through);
        }
        if old.modern_battle_ui != self.modern_battle_ui {
            d["modern_battle_ui"] = value(self.modern_battle_ui);
        }
        if old.crt_speed != self.crt_speed {
            d["crt_speed"] = value(CRT_SPEEDS[self.crt_speed].0);
        }
        if old.town_list != self.town_list {
            d["town_list"] = value(TOWN_LISTS[self.town_list]);
        }
        if old.interpolation != self.interpolation {
            d["interpolation"] = value(self.interpolation);
        }
        if old.camera.free_camera != self.camera.free_camera {
            d["free_camera"] = value(self.camera.free_camera);
        }
        if old.camera.invert_mouse_y != self.camera.invert_mouse_y {
            d["invert_mouse_y"] = value(self.camera.invert_mouse_y);
        }
        if old.camera.mouse_sensitivity != self.camera.mouse_sensitivity {
            d["mouse_sensitivity"] = value(i64::from(self.camera.mouse_sensitivity));
        }
        if old.volume != self.volume {
            d["volume"] = value(self.volume as i64);
        }
        if old.mute != self.mute {
            d["mute"] = value(self.mute);
        }
        let tmp = mido::mods::transaction::stage_text(data, &d.to_string())?;
        if let Some(batch) = batch {
            batch.publish(&data.join("settings.toml"), tmp)?;
        } else {
            tmp.persist(data.join("settings.toml"))?;
        }
        Ok(())
    }

    pub fn fullscreen(self) -> bool {
        self.fullscreen_for(
            std::env::var("RECOMPLAUNCHER_MODE").ok().as_deref(),
            steam_deck(),
        )
    }
    fn fullscreen_for(self, launcher: Option<&str>, deck: bool) -> bool {
        match self.window {
            Window::Windowed => false,
            Window::Fullscreen => true,
            Window::Launcher => launcher.map_or(deck, |mode| mode == "bigpicture"),
        }
    }
    pub fn gain(self) -> f32 {
        ::mido::pacing::gain(self.volume, self.mute)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Row {
    Resume,
    Window,
    Resolution,
    Output,
    Aspect,
    Interpolation,
    FontRendering,
    MapOverlap,
    BattleUi,
    CrtSpeed,
    TownList,
    Speed,
    SpeedInput,
    Volume,
    Mute,
    Camera,
    CameraMode,
    Sensitivity,
    InvertY,
    Controls,
    Backups,
    Mods,
    Return,
    Voice,
    Movies,
    Textures,
    Buttons,
    Install,
    Remove,
    Interface,
    Text,
    Packages,
    Packs,
    Update,
    Dlc,
    Alignment,
    Cheats,
    Neutral,
    Visual,
    Fiends,
    Quit,
}
// Name and pace, where 1 is the 3DS's own.
pub const CRT_SPEEDS: [(&str, f32); 5] = [
    ("Still", 0.),
    ("Slow", 0.35),
    ("Normal", 0.7),
    ("3DS", 1.),
    ("Fast", 1.5),
];
pub const CRT_NORMAL: usize = 2;
// A: as on the lower screen. B: the same, mirrored. C: its rows in a frame.
// D: Camp's glossy rows.
pub const TOWN_LISTS: [&str; 4] = ["A", "B", "C", "D"];
pub const TOWN_MIRRORED: usize = 1;
pub const ROWS: [Row; 20] = [
    Row::Resume,
    Row::Window,
    Row::Resolution,
    Row::Output,
    Row::Aspect,
    Row::Interpolation,
    Row::FontRendering,
    Row::MapOverlap,
    Row::BattleUi,
    Row::CrtSpeed,
    Row::TownList,
    Row::Volume,
    Row::Mute,
    Row::Camera,
    Row::Controls,
    Row::Backups,
    Row::Speed,
    Row::SpeedInput,
    Row::Mods,
    Row::Quit,
];
const MOD_ROWS: [Row; 15] = [
    Row::Return,
    Row::Voice,
    Row::Textures,
    Row::Buttons,
    Row::Install,
    Row::Movies,
    Row::Interface,
    Row::Text,
    Row::Packages,
    Row::Remove,
    Row::Packs,
    Row::Update,
    Row::Dlc,
    Row::Cheats,
    Row::Alignment,
];
pub struct Menu {
    pub manager: crate::manager::Menu,
    pub mods_page: bool,
    pub cheats_page: bool,
    pub fiends: bool,
    pub camera_page: bool,
    pub notice: Option<&'static str>,
    pub installed: [bool; 4],
    pub backups: Option<crate::saves::browser::Browser>,
    pub prefs: Settings,
    pub editor: Option<crate::desktop::bindings::Editor>,
    pub index: usize,
    first: usize,
    pub confirm: bool,
    pub quit: bool,
    pub interpolation_available: bool,
    pub error: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    Next,
    Previous,
    Left,
    Right,
    Confirm,
    Back,
    Click(usize, i32),
}
#[derive(Debug)]
pub enum Exit {
    Restart,
    Resume,
    Restore(crate::saves::Prepared),
    Quit,
}
impl Menu {
    pub fn rows(&self) -> &'static [Row] {
        if self.cheats_page {
            &[Row::Return, Row::Neutral, Row::Visual, Row::Fiends]
        } else if self.camera_page {
            &[Row::Return, Row::CameraMode, Row::Sensitivity, Row::InvertY]
        } else if self.mods_page {
            &MOD_ROWS
        } else {
            &ROWS
        }
    }
    fn close_cheats(&mut self) {
        self.cheats_page = false;
        self.index = MOD_ROWS.iter().position(|r| *r == Row::Cheats).unwrap();
    }
    fn close_camera(&mut self) {
        self.camera_page = false;
        self.index = ROWS.iter().position(|r| *r == Row::Camera).unwrap();
    }
    pub fn focus_texture_packs(&mut self) {
        self.mods_page = true;
        self.camera_page = false;
        self.index = MOD_ROWS.iter().position(|r| *r == Row::Packs).unwrap();
    }
    fn close_mods(&mut self) {
        self.mods_page = false;
        self.index = ROWS.iter().position(|v| *v == Row::Mods).unwrap();
        self.notice = None;
    }
    pub fn scan_mods(&mut self, data: &Path) {
        use crate::mods::Addon::*;
        self.installed = [Japanese, Hd, Normal, Flipped].map(|m| m.installed(data));
        self.installed[1] = crate::mods::Selection::has_hd(data);
    }

    pub fn new(prefs: Settings, interpolation_available: bool) -> Self {
        Self {
            prefs,
            manager: Default::default(),
            mods_page: false,
            cheats_page: false,
            fiends: false,
            camera_page: false,
            notice: None,
            installed: [false; 4],
            backups: None,
            editor: None,
            index: 0,
            first: 0,
            confirm: false,
            quit: false,
            interpolation_available,
            error: false,
        }
    }
    pub fn apply(&mut self, command: Command) -> Option<Exit> {
        let page = self.rows().len();
        let exit = self.act(command);
        // A click leaves the list where it is, or the next one would land on
        // another row.
        if !matches!(command, Command::Click(..)) || self.rows().len() != page {
            self.follow();
        }
        exit
    }
    fn act(&mut self, command: Command) -> Option<Exit> {
        use Command::*;
        if let Some(editor) = &mut self.editor {
            if editor.apply(command, &mut self.prefs.bindings) {
                self.editor = None;
            }
            return None;
        }
        if self.confirm {
            match command {
                Back => self.confirm = false,
                Click(i, _) if i <= 1 => {
                    self.confirm = false;
                    if i == 1 {
                        return Some(Exit::Quit);
                    }
                }
                Click(..) => (),
                Confirm if self.quit => return Some(Exit::Quit),
                Confirm => self.confirm = false,
                _ => self.quit = !self.quit,
            }
            return None;
        }
        if self.error && command == Back {
            return Some(Exit::Resume);
        }
        self.error = false;
        self.notice = None;
        if self.manager.active() {
            return self.manager.command(command);
        }
        let rows = self.rows();
        let delta = match command {
            Back if self.cheats_page => {
                self.close_cheats();
                return None;
            }
            Back if self.camera_page => {
                self.close_camera();
                return None;
            }
            Back if self.mods_page && self.manager.mods.failure().is_some() => {
                self.manager.page = crate::manager::Page::Recovery;
                self.manager.row = 0;
                return None;
            }
            Back if self.mods_page => {
                self.close_mods();
                return None;
            }
            Back => return Some(Exit::Resume),
            Next => {
                self.index = (self.index + 1) % rows.len();
                return None;
            }
            Previous => {
                self.index = (self.index + rows.len() - 1) % rows.len();
                return None;
            }
            Click(i, delta) if i < rows.len() => {
                self.index = i;
                delta
            }
            Click(..) => return None,
            Left => -1,
            Right | Confirm => 1,
        };
        let p = &mut self.prefs;
        let accept = matches!(command, Confirm | Click(..));
        match rows[self.index] {
            Row::Cheats if accept && !self.manager.safe => {
                self.cheats_page = true;
                self.index = 1;
            }
            Row::Neutral => {
                p.neutral_limit =
                    8 + (i32::from(p.neutral_limit) - 8 + 2 * delta).rem_euclid(6) as u8
            }
            Row::Visual => p.visual_fix = (i32::from(p.visual_fix) + delta).rem_euclid(3) as u8,
            Row::Fiends if accept => {
                self.fiends = true;
                return Some(Exit::Resume);
            }
            Row::Return if accept && self.cheats_page => self.close_cheats(),
            Row::Mods if accept => {
                self.mods_page = true;
                self.index = 0;
            }
            Row::Return if accept && self.camera_page => self.close_camera(),
            Row::Return if accept && self.manager.mods.failure().is_some() => {
                self.manager.page = crate::manager::Page::Recovery;
                self.manager.row = 0;
            }
            Row::Return if accept => self.close_mods(),
            Row::Install if accept && !self.manager.safe => {
                self.manager.packages();
                self.manager.mods.manage();
            }
            Row::Remove if accept && !self.manager.safe => {
                self.manager.row = 0;
                self.manager.page = crate::manager::Page::Addons;
            }
            Row::Packs if accept => {
                self.manager.open_textures();
            }
            Row::Packages if accept && !self.manager.safe => {
                self.manager.packages();
            }
            Row::Update | Row::Dlc if accept => {
                self.manager.content = Some(if rows[self.index] == Row::Update {
                    crate::addons::Kind::Update
                } else {
                    crate::addons::Kind::Dlc
                })
            }
            Row::Alignment => p.show_alignment = !p.show_alignment,
            Row::Movies if self.installed[0] || p.movie_policy == "ja" => {
                p.movie_policy = cycle(MOVIE_POLICIES, p.movie_policy, delta);
            }
            Row::Interface => {
                p.ui_locale = cycle(UI_LANGUAGES, p.ui_locale, delta);
            }
            Row::Text => {
                p.text_locale = cycle(TEXT_LANGUAGES, p.text_locale, delta);
            }

            Row::Voice if self.installed[0] || p.mods.japanese => {
                p.mods.japanese = !p.mods.japanese
            }
            Row::Textures if self.installed[1] || p.mods.hd => p.mods.hd = !p.mods.hd,
            Row::Buttons
                if self.installed[2]
                    || self.installed[3]
                    || p.mods.buttons != crate::mods::Buttons::Default =>
            {
                use crate::mods::Buttons::*;
                let choices = [Default, Normal, Flipped];
                let mut pos = choices.iter().position(|v| *v == p.mods.buttons).unwrap() as i32;
                loop {
                    pos = (pos + if delta < 0 { -1 } else { 1 }).rem_euclid(3);
                    if pos == 0 || self.installed[pos as usize + 1] {
                        p.mods.buttons = choices[pos as usize];
                        break;
                    }
                }
            }
            Row::Movies | Row::Voice | Row::Textures | Row::Buttons => {
                self.notice =
                    Some("Use Install mod to select the original .7z or .zip archive first.")
            }
            Row::Resume if accept => return Some(Exit::Resume),
            Row::Controls if accept => self.editor = Some(Default::default()),
            Row::Backups if accept => self.backups = Some(Default::default()),
            Row::Quit if accept => {
                self.confirm = true;
                self.quit = false;
            }
            Row::Window => {
                let modes = [Window::Launcher, Window::Windowed, Window::Fullscreen];
                let i = modes.iter().position(|v| *v == p.window).unwrap();
                p.window = modes[(i as i32 + delta).rem_euclid(3) as usize];
            }
            Row::Resolution => {
                p.resolution =
                    1 + (p.resolution as i32 - 1 + delta).rem_euclid(MAX_SCALE as i32) as u32
            }
            Row::Output => {
                p.output = (p.output as i32 + delta).rem_euclid(OUTPUTS.len() as i32) as usize
            }
            Row::Aspect => {
                p.aspect = (p.aspect as i32 + delta).rem_euclid(ASPECTS.len() as i32) as usize
            }
            Row::Interpolation if self.interpolation_available => {
                p.interpolation = !p.interpolation
            }
            Row::FontRendering => p.smooth_fonts = !p.smooth_fonts,
            Row::MapOverlap => {
                // Hide, then see-through behind signs, then always see-through.
                let now = if p.map_always_see_through {
                    2
                } else {
                    i32::from(p.map_see_through)
                };
                let next = (now + if delta < 0 { -1 } else { 1 }).rem_euclid(3);
                p.map_see_through = next == 1;
                p.map_always_see_through = next == 2;
            }
            Row::BattleUi => p.modern_battle_ui = !p.modern_battle_ui,
            Row::CrtSpeed => {
                let next = p.crt_speed as i32 + if delta < 0 { -1 } else { 1 };
                p.crt_speed = next.rem_euclid(CRT_SPEEDS.len() as i32) as usize;
            }
            Row::TownList => {
                let next = p.town_list as i32 + if delta < 0 { -1 } else { 1 };
                p.town_list = next.rem_euclid(TOWN_LISTS.len() as i32) as usize;
            }
            Row::Speed => {
                p.speed_tenths =
                    15 + (i32::from(p.speed_tenths) - 15 + 5 * delta).rem_euclid(20) as u8
            }
            Row::SpeedInput => {
                let index = (i32::from(p.speed_toggle) + 2 * i32::from(p.speed_trigger) + delta)
                    .rem_euclid(4);
                p.speed_toggle = index % 2 != 0;
                p.speed_trigger = index >= 2;
            }
            Row::Volume => p.volume = (p.volume as i32 + 5 * delta).clamp(0, 100) as u8,
            Row::Mute => p.mute = !p.mute,
            Row::Camera if accept => {
                self.camera_page = true;
                self.index = 1;
            }
            Row::Camera | Row::CameraMode => p.camera.free_camera = !p.camera.free_camera,
            Row::Sensitivity => p.camera.adjust(delta),
            Row::InvertY => p.camera.invert_mouse_y = !p.camera.invert_mouse_y,
            _ => (),
        }
        None
    }
}

fn cycle(list: &[&'static str], current: &str, delta: i32) -> &'static str {
    let i = list.iter().position(|s| *s == current).unwrap_or_default();
    list[(i as i32 + delta).rem_euclid(list.len() as i32) as usize]
}
pub const TOP: i32 = 117;
pub const STEP: i32 = 40;
/// As many rows fit above the help strip. Longer pages scroll.
pub const VISIBLE: usize = 12;
/// Where the rows of a page that scrolls end, and its bar begins.
pub const BAR: i32 = 722;
impl Menu {
    fn last_first(&self) -> usize {
        self.rows().len().saturating_sub(VISIBLE)
    }
    pub fn scrolls(&self) -> bool {
        self.last_first() > 0
    }
    /// The first row on show. The chosen one always is.
    pub fn first(&self) -> usize {
        let least = (self.index + 1).saturating_sub(VISIBLE);
        self.first.clamp(least, self.index).min(self.last_first())
    }
    /// Keep a row in view on either side of the chosen one.
    fn follow(&mut self) {
        let least = (self.index + 2).saturating_sub(VISIBLE);
        let most = self.index.saturating_sub(1);
        self.first = self.first().clamp(least, most).min(self.last_first());
    }
    /// Whether the rows of a page are on show, with nothing over them.
    fn listed(&self) -> bool {
        !self.confirm && !self.manager.active() && self.editor.is_none() && self.backups.is_none()
    }
    /// Move the list by rows, for the wheel and the bar. False if it stays.
    pub fn scroll(&mut self, by: i32) -> bool {
        if !self.listed() || !self.scrolls() {
            return false;
        }
        let was = self.first();
        self.first = (was as i32 + by).clamp(0, self.last_first() as i32) as usize;
        self.index = self.index.clamp(self.first, self.first + VISIBLE - 1);
        self.first != was
    }
    /// How far a click on the bar moves the list.
    pub fn bar(&self, x: i32, y: i32) -> Option<i32> {
        let tall = STEP * VISIBLE as i32;
        if !self.listed()
            || !self.scrolls()
            || !(BAR..753).contains(&x)
            || !(TOP..TOP + tall).contains(&y)
        {
            return None;
        }
        Some(match y - TOP {
            ..=20 => -1,
            d if d >= tall - 20 => 1,
            d => {
                let row = d * self.rows().len() as i32 / tall;
                row - VISIBLE as i32 / 2 - self.first() as i32
            }
        })
    }
    pub fn click(&self, x: i32, y: i32) -> Option<Command> {
        if self.confirm {
            return match (x, y) {
                (348..=628, 390..=445) => Some(Command::Click(0, 0)),
                (652..=932, 390..=445) => Some(Command::Click(1, 0)),
                _ => None,
            };
        }
        // The manager's own pages do not scroll.
        let (first, shown, end) = if self.manager.active() {
            (0, VISIBLE, 745)
        } else {
            let end = if self.scrolls() { BAR } else { 745 };
            (self.first(), self.rows().len().min(VISIBLE), end)
        };
        if !(55..end).contains(&x) || !(TOP..TOP + STEP * shown as i32).contains(&y) {
            return None;
        }
        let index = first + ((y - TOP) / STEP) as usize;
        let delta = if x < 580 { -1 } else { 1 };
        Some(Command::Click(index, delta))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cheats_are_opt_in_and_persist_without_arming_fiends() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let start = Settings::default();
        let mut m = Menu::new(start, true);
        m.mods_page = true;
        m.index = MOD_ROWS.iter().position(|r| *r == Row::Cheats).unwrap();
        m.apply(Command::Confirm);
        assert!(m.cheats_page);
        m.apply(Command::Previous);
        m.apply(Command::Back);
        assert_eq!(m.rows()[m.index], Row::Cheats);
        m.apply(Command::Confirm);
        m.apply(Command::Left);
        m.apply(Command::Next);
        m.apply(Command::Right);
        m.prefs.save_changes(start, dir.path())?;
        let saved = Settings::load(dir.path())?;
        assert_eq!((saved.neutral_limit, saved.visual_fix), (12, 1));
        assert!(!Menu::new(saved, true).fiends);
        m.apply(Command::Next);
        assert!(matches!(m.apply(Command::Confirm), Some(Exit::Resume)) && m.fiends);
        Ok(())
    }
    #[test]
    fn optional_content_rows_request_the_correct_picker() {
        let mut menu = Menu::new(Settings::default(), true);
        menu.mods_page = true;
        for (row, kind) in [
            (Row::Update, crate::addons::Kind::Update),
            (Row::Dlc, crate::addons::Kind::Dlc),
        ] {
            let idx = MOD_ROWS.iter().position(|r| *r == row).unwrap();
            menu.scroll(1);
            let y = TOP + (idx - menu.first()) as i32 * STEP;
            menu.apply(menu.click(480, y + 10).unwrap());
            assert_eq!(menu.manager.content.take(), Some(kind));
        }
    }
    #[test]
    fn battle_defaults_to_portraits_and_respects_existing_preferences() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path();
        assert!(!Settings::default().modern_battle_ui);
        assert!(!Settings::load(data)?.modern_battle_ui);
        for (contents, modern) in [
            ("resolution = 2", false),
            ("modern_battle_ui = true", true),
            ("skills_on_portraits = true", false),
            ("skills_on_portraits = false", true),
            (
                "modern_battle_ui = false\nskills_on_portraits = false",
                false,
            ),
        ] {
            fs::write(data.join("settings.toml"), contents)?;
            assert_eq!(Settings::load(data)?.modern_battle_ui, modern, "{contents}");
        }
        Ok(())
    }

    #[test]
    fn the_battle_ui_is_chosen_in_the_menu_and_kept() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path();
        let mut menu = Menu::new(Settings::load(data)?, true);
        menu.index = ROWS.iter().position(|&r| r == Row::BattleUi).unwrap();
        for modern in [true, false] {
            let old = menu.prefs;
            menu.apply(Command::Right);
            assert_eq!(menu.prefs.modern_battle_ui, modern);
            menu.prefs.save_changes(old, data)?;
            assert_eq!(Settings::load(data)?.modern_battle_ui, modern);
        }
        Ok(())
    }

    #[test]
    fn speed_choices_roundtrip_without_changing_other_preferences() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let start = Settings::load(dir.path())?;
        let mut m = Menu::new(start, true);
        m.index = ROWS.iter().position(|r| *r == Row::Speed).unwrap();
        for value in [25, 30, 15, 20, 25] {
            m.apply(Command::Right);
            assert_eq!(m.prefs.speed_tenths, value);
        }
        m.apply(Command::Next);
        m.apply(Command::Left);
        assert!(m.prefs.speed_toggle && m.prefs.speed_trigger);
        m.prefs.save_changes(start, dir.path())?;
        assert_eq!(Settings::load(dir.path())?, m.prefs);
        Ok(())
    }

    #[test]
    fn camp_alignment_is_opt_in_and_reversible() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let data = dir.path();
        let start = Settings::load(data)?;
        assert!(!start.show_alignment);
        let mut menu = Menu::new(start, true);
        menu.mods_page = true;
        menu.apply(Command::Previous);
        assert_eq!(menu.rows()[menu.index], Row::Alignment);
        menu.apply(Command::Confirm);
        menu.prefs.save_changes(start, data)?;
        let saved = Settings::load(data)?;
        assert!(saved.show_alignment);
        menu.apply(Command::Left);
        menu.prefs.save_changes(saved, data)?;
        assert_eq!(Settings::load(data)?, start);
        menu.focus_texture_packs();
        assert_eq!(menu.rows()[menu.index], Row::Packs);
        Ok(())
    }

    #[test]
    fn font_rendering_is_live_without_hd_or_interpolation() -> Result<()> {
        let root = tempfile::tempdir()?;
        let data = root.path();
        let path = data.join("settings.toml");
        let original = Settings::load(data)?;
        assert!(!original.smooth_fonts);
        fs::write(&path, "font_rendering='unknown'\ncustom='keep'\n")?;
        assert_eq!(Settings::load(data)?, original);
        let mut menu = Menu::new(original, false);
        let idx = ROWS.iter().position(|&r| r == Row::FontRendering).unwrap();
        let step = STEP;
        assert!(TOP + step * VISIBLE as i32 + 7 <= 611);
        let top = TOP + step * idx as i32;
        assert_eq!(menu.click(700, top - 1), Some(Command::Click(idx - 1, 1)));
        assert_eq!(
            menu.click(700, top + step),
            Some(Command::Click(idx + 1, 1))
        );
        menu.apply(menu.click(700, top + step - 1).unwrap());
        assert!(menu.prefs.smooth_fonts && !menu.prefs.mods.hd);
        menu.prefs.save_changes(original, data)?;
        let saved = Settings::load(data)?;
        assert_eq!(
            saved,
            Settings {
                smooth_fonts: true,
                ..original
            }
        );
        assert!(fs::read_to_string(&path)?.contains("custom='keep'"));
        for cmd in [Command::Left, Command::Right, Command::Confirm] {
            menu.apply(cmd);
        }
        menu.prefs.save_changes(saved, data)?;
        assert_eq!(Settings::load(data)?, original);
        assert_eq!(document(data)?["font_rendering"].as_str(), Some("original"));
        Ok(())
    }
    #[test]
    fn town_lists_go_round_and_are_kept() -> Result<()> {
        let root = tempfile::tempdir()?;
        let data = root.path();
        let start = Settings::load(data)?;
        assert_eq!(TOWN_LISTS[start.town_list], "B");
        let mut menu = Menu::new(start, true);
        menu.index = ROWS.iter().position(|&r| r == Row::TownList).unwrap();
        let mut saved = start;
        for name in ["C", "D", "A", "B"] {
            menu.apply(Command::Right);
            menu.prefs.save_changes(saved, data)?;
            saved = Settings::load(data)?;
            assert_eq!(TOWN_LISTS[saved.town_list], name);
        }
        menu.apply(Command::Left);
        assert_eq!(TOWN_LISTS[menu.prefs.town_list], "A");
        fs::write(data.join("settings.toml"), "town_list='Z'\n")?;
        assert_eq!(Settings::load(data)?, start);
        Ok(())
    }
    #[test]
    fn first_launch_and_saved_display_preferences() -> Result<()> {
        let root = tempfile::tempdir()?;
        let data = root.path();
        let start = Settings::load(data)?;
        assert_eq!((start.resolution, ASPECTS[start.aspect].0), (2, "16:10"));
        assert!(start.fullscreen_for(None, true));
        assert!(!start.fullscreen_for(None, false));
        assert!(start.fullscreen_for(Some("bigpicture"), false));
        assert!(!start.fullscreen_for(Some("desktop"), true));
        for follow in ["", "follow_launcher=false"] {
            fs::write(
                data.join("settings.toml"),
                format!("fullscreen=false\nresolution=3\naspect='16:9'\n{follow}"),
            )?;
            let saved = Settings::load(data)?;
            assert_eq!((saved.resolution, ASPECTS[saved.aspect].0), (3, "16:9"));
            assert!(!saved.fullscreen_for(Some("bigpicture"), true));
            assert!(!saved.fullscreen_for(None, true));
        }
        Ok(())
    }

    #[test]
    fn profile_round_trip_keeps_unrelated_and_launcher_fields() -> Result<()> {
        let root = tempfile::tempdir()?;
        let data = root.path();
        let path = data.join("settings.toml");
        fs::write(&path,"# custom\nresolution = 2\naspect = '16:10'\nvolume = 55\n[controls]\nbutton = 'West'\n")?;
        let start = Settings::load(data)?;
        assert_eq!(start.resolution, 2);
        assert_eq!(start.gain(), 0.55);
        let session = Settings {
            resolution: 4,
            aspect: 3,
            window: Window::Fullscreen,
            ..start
        };
        let edited = Settings {
            volume: 45,
            mute: true,
            camera: mido::camera::Settings {
                free_camera: false,
                mouse_sensitivity: 160,
                invert_mouse_y: true,
            },
            ..session
        };
        edited.save_changes(session, data)?;
        let text = fs::read_to_string(&path)?;
        assert!(text.contains("# custom") && text.contains("button = 'West'"));
        assert_eq!(
            Settings::load(data)?,
            Settings {
                volume: 45,
                mute: true,
                camera: mido::camera::Settings {
                    free_camera: false,
                    mouse_sensitivity: 160,
                    invert_mouse_y: true
                },
                ..start
            }
        );
        assert_eq!(edited.gain(), 0.);
        Ok(())
    }

    #[test]
    fn malformed_settings_are_never_overwritten() -> Result<()> {
        let root = tempfile::tempdir()?;
        let path = root.path().join("settings.toml");
        fs::write(&path, "broken = [")?;
        let defaults = Settings::default();
        assert!(Settings {
            mute: true,
            ..defaults
        }
        .save_changes(defaults, root.path())
        .is_err());
        assert_eq!(fs::read_to_string(path)?, "broken = [");
        Ok(())
    }

    #[test]
    fn independent_output_and_internal_scale_survive_relaunch() -> Result<()> {
        let path = tempfile::tempdir()?;
        let initial = Settings::default();
        let mut p = initial;
        p.output = 4;
        p.resolution = MAX_SCALE;
        p.save_changes(initial, path.path())?;
        let loaded = Settings::load(path.path())?;
        assert_eq!(OUTPUTS[loaded.output], (3840, 2160));
        assert_eq!(loaded.resolution, 9);
        let mut m = Menu::new(loaded, true);
        m.index = ROWS.iter().position(|x| *x == Row::Resolution).unwrap();
        m.apply(Command::Right);
        assert_eq!((m.prefs.resolution, m.prefs.output), (1, 4));
        m.index = ROWS.iter().position(|x| *x == Row::Output).unwrap();
        m.apply(Command::Right);
        assert_eq!((m.prefs.resolution, m.prefs.output), (1, 0));
        Ok(())
    }

    #[test]
    fn every_row_of_a_long_page_can_be_reached() {
        use Command::*;
        for mods in [false, true] {
            let mut menu = Menu::new(Settings::default(), true);
            menu.mods_page = mods;
            let total = menu.rows().len();
            assert!(menu.scrolls());
            // With the keys, twice around and back, one more row is in view.
            for key in [Next, Previous] {
                for _ in 0..2 * total {
                    menu.apply(key);
                    let (first, i) = (menu.first(), menu.index);
                    assert!((first..first + VISIBLE).contains(&i));
                    assert!(i == 0 || i > first);
                    assert!(i == total - 1 || i + 1 < first + VISIBLE);
                }
            }
            // With the wheel and a click, on the row under the pointer.
            menu.scroll(-99);
            assert_eq!(menu.first(), 0);
            assert!(!menu.scroll(-1));
            for first in 0..=total - VISIBLE {
                assert_eq!(menu.first(), first);
                for line in 0..VISIBLE {
                    let y = TOP + STEP * line as i32;
                    for y in [y, y + STEP - 1] {
                        assert_eq!(menu.click(600, y), Some(Click(first + line, 1)));
                    }
                }
                assert!(menu.click(BAR, TOP + 60).is_none());
                assert_eq!(menu.scroll(1), first < total - VISIBLE);
            }
            // With the bar: its arrows, and where its track is clicked.
            let end = TOP + STEP * VISIBLE as i32;
            assert_eq!(menu.bar(735, TOP), Some(-1));
            assert_eq!(menu.bar(735, end - 1), Some(1));
            assert_eq!(menu.bar(BAR - 1, TOP), None);
            menu.scroll(menu.bar(735, TOP + 30).unwrap());
            assert_eq!(menu.first(), 0);
            menu.scroll(menu.bar(735, end - 30).unwrap());
            assert_eq!(menu.first(), total - VISIBLE);
        }
    }

    #[test]
    fn a_click_does_not_move_the_list_under_the_pointer() {
        let mut menu = Menu::new(Settings::default(), true);
        menu.scroll(3);
        let volume = ROWS.iter().position(|&r| r == Row::Volume).unwrap();
        let last = menu.first() + VISIBLE - 1;
        for row in [volume, last, menu.first()] {
            let y = TOP + STEP * (row - 3) as i32 + 5;
            for _ in 0..3 {
                let Some(click @ Command::Click(i, _)) = menu.click(650, y) else {
                    unreachable!()
                };
                assert_eq!(i, row);
                menu.apply(click);
                menu.confirm = false;
                if !menu.listed() {
                    menu.backups = None;
                    menu.editor = None;
                }
                assert_eq!((menu.first(), menu.index), (3, row));
            }
        }
        // Behind a question it stays.
        menu.confirm = true;
        assert!(!menu.scroll(1) && menu.bar(735, TOP).is_none());
    }

    #[test]
    fn confirmation_replaces_the_menu_and_defaults_to_cancel() {
        use Command::*;
        let mut menu = Menu::new(Settings::default(), true);
        menu.apply(Previous);
        assert_eq!(ROWS[menu.index], Row::Quit);
        assert!(menu.apply(Confirm).is_none());
        assert!(menu.confirm);
        // Pick the underlying row outside the modal button bounds.
        for i in 0..ROWS.len() {
            let y = TOP + STEP * i as i32;
            if !(390..=445).contains(&y) {
                assert!(menu.click(442, y).is_none());
            }
            assert!(menu.click(220, y).is_none());
        }
        assert!(menu.apply(Confirm).is_none());
        assert!(!menu.confirm);
        menu.apply(Confirm);
        assert!(matches!(
            menu.apply(menu.click(700, 410).unwrap()),
            Some(Exit::Quit)
        ));
    }

    #[test]
    fn changes_stop_at_muted_and_unavailable_boundaries() {
        let mut menu = Menu::new(Settings::default(), false);
        let y = |row| TOP + ROWS.iter().position(|&r| r == row).unwrap() as i32 * STEP;
        let (interpolation, volume) = (y(Row::Interpolation), y(Row::Volume));
        menu.apply(menu.click(700, interpolation).unwrap());
        assert!(menu.prefs.interpolation);
        for _ in 0..25 {
            menu.apply(menu.click(440, volume).unwrap());
        }
        assert_eq!(menu.prefs.volume, 0);
        menu.apply(Command::Right);
        assert_eq!(menu.prefs.volume, 5);
        menu.apply(Command::Next);
        menu.apply(Command::Confirm);
        assert!(menu.prefs.mute);
        assert_eq!(menu.prefs.volume, 5);
        menu.apply(Command::Next);
        menu.apply(Command::Confirm);
        assert!(menu.camera_page && menu.prefs.camera.free_camera);
        menu.apply(Command::Confirm);
        assert!(!menu.prefs.camera.free_camera);
        menu.apply(Command::Next);
        menu.apply(Command::Left);
        assert_eq!(menu.prefs.camera.mouse_sensitivity, 90);
        menu.apply(Command::Next);
        menu.apply(Command::Confirm);
        assert!(menu.prefs.camera.invert_mouse_y);
        menu.apply(Command::Back);
        assert_eq!(menu.rows()[menu.index], Row::Camera);
    }
}
