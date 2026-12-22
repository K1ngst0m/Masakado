//! IV adapter for the shared asynchronous pack manager.
use crate::settings::{Command, Exit};
use crate::{i18n as t, packages::Selection};
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Picker {
    Textures,
    Folder,
}
#[derive(Clone, Copy, PartialEq, Eq)]
enum Direction {
    Back,
    Accept,
    Change,
}
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum Page {
    #[default]
    Main,
    Mods,
    Recovery,
    Packages,
    Apply,
    Textures(packs::Screen),
}
pub mod packs {
    use super::{Direction, Menu, Page};
    use crate::{
        i18n as t,
        packages::textures::{self, Library, Live, Staged},
    };
    include!("../engine/vendor/dagda-host/adapters/pack_menu.rs");
}
#[derive(Default)]
pub struct Menu {
    pub page: Page,
    pub row: usize,
    pub mods: Selection,
    pub textures: packs::Manager,
    pub safe: bool,
    pub data: std::path::PathBuf,
    pub notice: String,
    pub dirty: bool,
    pub apply_packages: bool,
    pub restart: bool,
}
impl Menu {
    fn can_manage_packs(&self) -> bool {
        !self.safe
    }
    fn ensure_pack_menu(&mut self) {
        self.dirty = true;
    }
    fn pack_row(&self) -> usize {
        0
    }
    fn finish_packs(&mut self) {
        self.restart = true;
    }
    fn touch(&mut self) {
        self.dirty = true;
    }
    pub fn active(&self) -> bool {
        !matches!(self.page, Page::Mods | Page::Main)
    }
    pub fn packages(&mut self) {
        self.mods.reset();
        self.row = 0;
        self.page = Page::Packages;
        self.notice = self.mods.failure().unwrap_or_default().into();
    }
    pub fn rows(&self) -> Vec<(String, String)> {
        match self.page {
            Page::Textures(s) => self.textures.rows(s),
            Page::Packages => self.mods.rows(),
            Page::Recovery => vec![
                ("Mod packages".into(), String::new()),
                (t::START_WITHOUT_MODS.into(), String::new()),
                (t::EXIT.into(), String::new()),
            ],
            Page::Apply => vec![
                (t::GO_BACK.into(), String::new()),
                (t::APPLY_AND_RESTART.into(), String::new()),
            ],
            _ => vec![],
        }
    }
    pub fn heading(&self) -> String {
        match self.page {
            Page::Textures(s) => self.textures.heading(s),
            Page::Recovery => t::COULD_NOT_LOAD_MODS.into(),
            Page::Apply => t::APPLY_MODS_PROMPT.into(),
            _ => "Mod packages".into(),
        }
    }
    pub fn hint(&self) -> &str {
        if !self.notice.is_empty() {
            return &self.notice;
        }
        if matches!(self.page, Page::Recovery | Page::Packages) {
            if let Some(reason) = self.mods.failure() {
                return reason;
            }
        }
        match self.page {
            Page::Textures(s) => self.textures.hint(s, self.row),
            Page::Apply => t::RESTARTING_DISCARDS_UNSAVED_PROGRESS,
            _ if !self.mods.editable() => t::NO_PACKAGES,
            _ => "Turn packages on or off. Apply to restart.",
        }
    }
    pub fn command(&mut self, c: Command) -> Option<Exit> {
        let n = self.rows().len();
        if n == 0 {
            return None;
        }
        self.notice.clear();
        let action = match c {
            Command::Click(i, _) if i < n => {
                self.row = i;
                Direction::Accept
            }
            Command::Click(..) => return None,
            Command::Next => {
                self.row = (self.row + 1) % n;
                return None;
            }
            Command::Previous => {
                self.row = (self.row + n - 1) % n;
                return None;
            }
            Command::Back => Direction::Back,
            Command::Confirm => Direction::Accept,
            _ => Direction::Change,
        };
        match self.page {
            Page::Textures(s) => {
                self.texture_action(s, action);
            }
            Page::Recovery if action == Direction::Accept => match self.row {
                0 => self.packages(),
                1 => return Some(Exit::Resume),
                _ => return Some(Exit::Quit),
            },
            Page::Packages if action == Direction::Back => {
                self.mods.reset();
                self.page = Page::Mods;
            }
            Page::Packages if self.row == 0 => {
                if action == Direction::Accept && self.mods.changed() {
                    self.page = Page::Apply;
                }
            }
            Page::Packages => self.row = self.mods.toggle(self.row),
            Page::Apply if action == Direction::Back || self.row == 0 => {
                self.page = Page::Packages;
                self.row = 0;
            }
            Page::Apply if action == Direction::Accept => self.apply_packages = true,
            _ => (),
        }
        self.restart.then_some(Exit::Restart)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Command::*;
    #[test]
    fn backing_out_does_not_apply_toggles() -> crate::Result<()> {
        let data = tempfile::tempdir()?;
        crate::packages::install(data.path(), None, &["payout".into(), "training".into()])?;
        let mut menu = Menu::default();
        menu.mods = Selection::reload(data.path(), &data.path().join("profile.toml"))?;
        menu.packages();
        menu.command(Click(2, 1));
        assert!(menu.mods.changed());
        menu.command(Click(0, 1));
        assert_eq!(menu.page, Page::Apply);
        menu.command(Back);
        menu.command(Back);
        assert!(!menu.mods.changed());
        assert!(!menu.apply_packages);
        assert!(!data.path().join("mod-profiles").exists());
        Ok(())
    }
    #[test]
    fn recovery_requires_an_explicit_choice() {
        let mut menu = Menu {
            page: Page::Recovery,
            ..Default::default()
        };
        assert!(menu.command(Back).is_none());
        assert!(menu.command(Click(8, 1)).is_none());
        assert!(matches!(menu.command(Click(1, 1)), Some(Exit::Resume)));
    }
}
