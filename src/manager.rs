//! IV adapter for the shared asynchronous pack manager.
use crate::settings::{Command, Exit};
use crate::{
    i18n as t,
    mods::Addon,
    packages::{PackageAction, Selection},
};
use std::path::PathBuf;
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
    Addons,
    Install(Addon),
    Remove(Addon),
    Textures(packs::Screen),
}
pub mod packs {
    use super::{Direction, Menu, Page};
    use crate::{
        i18n as t,
        packages::textures::{self, Library, Live, Staged},
    };
    include!("../engine/adapters/pack_menu.rs");
}
#[derive(Default)]
pub struct Menu {
    pub content: Option<crate::addons::Kind>,
    pub page: Page,
    pub row: usize,
    pub mods: Selection,
    pub textures: packs::Manager,
    pub safe: bool,
    pub data: std::path::PathBuf,
    pub notice: String,
    pub dirty: bool,
    pub apply_packages: bool,
    pub picker: bool,
    pub apply_extra: bool,
    pub archive: Option<crate::mods::VerifiedAddon>,
    pub remove: Option<Addon>,
    pub addons: Vec<Addon>,
    pub pending: Option<::mido::mods::transaction::Batch>,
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
    fn finish_packs(&mut self, batch: ::mido::mods::transaction::Batch) -> crate::Result<()> {
        self.pending = Some(batch);
        Ok(())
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
    pub fn load_addons(&mut self) {
        use Addon::*;
        self.addons = [Japanese, Normal, Flipped, Hd]
            .into_iter()
            .filter(|a| a.installed(&self.data))
            .collect();
    }

    fn package_result(&mut self, result: crate::Result<PackageAction>) {
        self.dirty = true;
        match result {
            Ok(PackageAction::Back) => {
                self.mods.reset();
                self.page = Page::Mods;
                self.row = 0;
            }
            Ok(PackageAction::Apply) => {
                self.page = Page::Apply;
                self.row = 0;
            }
            Ok(PackageAction::Picker) => self.picker = true,
            Ok(PackageAction::Focus(i)) => {
                self.page = Page::Packages;
                self.row = i;
            }
            Ok(PackageAction::Other(path)) if !self.mods.changed() => {
                self.page = Page::Mods;
                if self.open_textures() {
                    self.import_textures(path);
                }
            }
            Ok(PackageAction::Extra(archive)) if !self.mods.changed() => {
                self.page = Page::Install(archive.kind);
                self.row = 0;
                self.archive = Some(archive);
            }
            Ok(PackageAction::Other(_) | PackageAction::Extra(_)) => {
                self.notice = t::PACK_PENDING.into()
            }
            Err(e) => self.notice = e.to_string(),
        }
    }

    pub fn poll_file(&mut self) {
        if self.page == Page::Packages {
            if let Some(result) = self.mods.poll_file() {
                self.package_result(result);
            }
        }
    }

    pub fn choose(&mut self, path: PathBuf) -> bool {
        if self.safe || self.mods.failure().is_some() {
            return false;
        }
        if matches!(self.page, Page::Textures(_)) {
            return self.accept_texture_drop(path);
        }
        if !matches!(self.page, Page::Main | Page::Mods | Page::Packages) {
            return false;
        }
        if self.page != Page::Packages {
            self.packages();
        }
        let result = self.mods.import_file(&self.data, path);
        self.package_result(result);
        true
    }

    pub fn rows(&self) -> Vec<(String, String)> {
        match self.page {
            Page::Textures(s) => self.textures.rows(s),
            Page::Packages => self.mods.rows(),
            Page::Addons => self
                .addons
                .iter()
                .map(|a| (a.label().into(), String::new()))
                .chain([(t::GO_BACK.into(), String::new())])
                .collect(),
            Page::Install(a) => vec![
                (t::GO_BACK.into(), String::new()),
                (t::APPLY_AND_RESTART.into(), a.label().into()),
            ],
            Page::Remove(a) => vec![
                (t::GO_BACK.into(), String::new()),
                (t::PACK_REMOVE_RESTART.into(), a.label().into()),
            ],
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
            Page::Install(_) => t::MOD_REVIEW.into(),
            Page::Addons | Page::Remove(_) => t::MOD_DELETE.into(),
            _ => self.mods.title().into(),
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
            Page::Apply | Page::Install(_) | Page::Remove(_) => {
                t::RESTARTING_DISCARDS_UNSAVED_PROGRESS
            }
            Page::Addons => t::MOD_REMOVE_HINT,
            Page::Packages => self.mods.hint(self.row),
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
            Page::Packages => {
                let result = self.mods.command(
                    &self.data,
                    self.row,
                    action == Direction::Back,
                    action == Direction::Accept,
                );
                self.package_result(result);
            }
            Page::Addons
                if action == Direction::Back
                    || (self.row == self.addons.len() && action == Direction::Accept) =>
            {
                self.page = Page::Mods;
                self.row = 0;
            }
            Page::Addons if action == Direction::Accept => {
                self.page = Page::Remove(self.addons[self.row]);
                self.row = 0;
            }
            Page::Install(_)
                if action == Direction::Back || (self.row == 0 && action == Direction::Accept) =>
            {
                self.archive = None;
                self.page = Page::Packages;
                self.mods.manage();
                self.row = 0;
            }
            Page::Install(_) if action == Direction::Accept => {
                self.apply_extra = self.archive.is_some();
            }
            Page::Remove(_)
                if action == Direction::Back || (self.row == 0 && action == Direction::Accept) =>
            {
                self.page = Page::Addons;
                self.row = 0;
            }
            Page::Remove(a) if action == Direction::Accept => self.remove = Some(a),
            Page::Apply if action == Direction::Back || self.row == 0 => {
                self.page = Page::Packages;
                self.row = 0;
            }
            Page::Apply if action == Direction::Accept => self.apply_packages = true,
            _ => (),
        }
        self.pending.is_some().then_some(Exit::Restart)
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
