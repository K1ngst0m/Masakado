//! A paused browser owns only IDs and verified header previews. The running
//! guest never sees the directory swap. Restart hands a verified copy to the lock owner.
use super::{backup, check, list, slot};
use crate::{settings::Command, Result};
use std::path::Path;

pub const FIRST: i32 = 216;
pub const STEP: i32 = 54;
pub const COUNT: usize = 6;

#[derive(Debug)]
pub enum Action {
    Stay,
    Close,
    Restart(super::Prepared),
}

pub struct Record {
    id: String,
    pub when: String,
    pub slots: Option<[String; 2]>,
}

fn date(id: &str) -> String {
    id.split_once('-')
        .and_then(|(stamp, _)| stamp.parse::<u64>().ok())
        .and_then(|n| chrono::DateTime::from_timestamp((n / 1_000_000_000) as i64, 0))
        .map(|utc| {
            utc.with_timezone(&chrono::Local)
                .format("%Y-%m-%d  %H:%M:%S")
                .to_string()
        })
        .unwrap_or_else(|| "Unknown date".to_owned())
}

#[derive(Default)]
pub struct Browser {
    ids: Vec<String>,
    pub visible: Vec<Record>,
    pub first: usize,
    // The first row is always Back up now. Backup rows are one-based.
    pub row: usize,
    pub confirm: bool,
    pub replace: bool,
    pub message: Option<&'static str>,
    pub failed: bool,
}
impl Browser {
    pub fn count(&self) -> usize {
        self.ids.len()
    }
    pub fn invalid_selection(&self) -> bool {
        self.row
            .checked_sub(self.first + 1)
            .and_then(|index| self.visible.get(index))
            .is_some_and(|record| record.slots.is_none())
    }

    fn fail(&mut self, error: &dyn std::fmt::Display, msg: &'static str) {
        log::warn!("Save backups: {error}");
        self.confirm = false;
        self.replace = false;
        self.failed = true;
        self.message = Some(msg);
    }
    pub fn open(&mut self, data: &Path) {
        *self = Self::default();
        match list(data) {
            Ok(mut ids) => {
                ids.reverse();
                self.ids = ids;
                self.select(data, 0);
            }
            Err(e) => self.fail(&e, "Could not read the backup folder."),
        }
    }
    fn select(&mut self, data: &Path, row: usize) {
        self.row = row;
        let start = self
            .first
            .clamp(row.saturating_sub(COUNT), row.saturating_sub(1));
        if start == self.first && !self.visible.is_empty() {
            return;
        }
        self.first = start;
        let mut old = std::mem::take(&mut self.visible);
        for id in self.ids.iter().skip(start).take(COUNT) {
            if let Some(i) = old.iter().position(|v| &v.id == id) {
                self.visible.push(old.swap_remove(i));
                continue;
            }
            let preview = || -> Result<[String; 2]> {
                check(data, id)?;
                let root = data.join("backups").join(id);
                Ok([slot(&root, 1)?, slot(&root, 2)?])
            };
            self.visible.push(Record {
                id: id.clone(),
                when: date(id),
                slots: preview().ok(),
            });
        }
    }

    pub fn click(&self, x: i32, y: i32) -> Option<Command> {
        if self.confirm {
            return match (x, y) {
                (278..=627, 604..=665) => Some(Command::Click(0, 0)),
                (652..=1001, 604..=665) => Some(Command::Click(1, 0)),
                _ => None,
            };
        }
        if !(50..1230).contains(&x) {
            return None;
        }
        if (98..160).contains(&y) {
            return Some(Command::Click(0, 0));
        }
        if y < FIRST {
            return None;
        }
        if x >= 1203 {
            if self.count() <= COUNT || y >= FIRST + STEP * COUNT as i32 {
                return None;
            }
            return Some(if y < FIRST + STEP * COUNT as i32 / 2 {
                Command::Left
            } else {
                Command::Right
            });
        }
        let line = ((y - FIRST) / STEP) as usize;
        (line < self.visible.len()).then_some(Command::Click(self.first + 1 + line, 0))
    }

    pub fn apply(&mut self, data: &Path, cmd: Command) -> Action {
        use Command::*;
        self.message = None;
        self.failed = false;
        if self.confirm {
            match cmd {
                Left | Right => {
                    self.replace = !self.replace;
                    return Action::Stay;
                }
                Confirm if !self.replace => self.confirm = false,
                Back | Click(0, _) => {
                    self.confirm = false;
                    self.replace = false;
                }
                Click(1, _) | Confirm => {
                    let id = &self.ids[self.row - 1];
                    let prepare = || -> Result<super::Prepared> {
                        let prepared = super::Prepared::stage(data, id)?;
                        // Fail here on a full drive, with the guest still paused.
                        // Recheck the current saves on commit after handles close.
                        backup(data)?;
                        Ok(prepared)
                    };
                    match prepare() {
                        Ok(pending) => return Action::Restart(pending),
                        Err(e) => {
                            self.open(data);
                            self.fail(
                                &e,
                                "Could not prepare the restore. The current saves are unchanged.",
                            );
                        }
                    }
                }
                _ => (),
            }
            return Action::Stay;
        }
        let n = self.ids.len();
        let line = match cmd {
            Back => return Action::Close,
            Next => Some((self.row + 1) % (n + 1)),
            Previous => Some((self.row + n) % (n + 1)),
            Left => Some(self.row.saturating_sub(COUNT)),
            Right => Some((self.row + COUNT).min(n)),
            Click(i, _) if i <= n => {
                self.select(data, i);
                None
            }
            Click(..) => return Action::Stay,
            Confirm => None,
        };
        if let Some(i) = line {
            self.select(data, i);
        } else if self.row == 0 {
            match backup(data) {
                Ok(Some(id)) => {
                    self.open(data);
                    if !self.failed {
                        if let Some(i) = self.ids.iter().position(|s| *s == id) {
                            self.select(data, i + 1);
                            self.message =
                                Some("Backup verified. Unchanged saves reuse the same copy.");
                        }
                    }
                }
                Ok(None) => {
                    self.message = Some("No saved files yet. Save your progress in game first.")
                }
                Err(e) => self.fail(
                    &e,
                    "Backup failed. Check the free space and folder permissions.",
                ),
            }
        } else if self.invalid_selection() {
            self.fail(
                &"checksum or file error",
                "Backup verification failed. The current saves are unchanged.",
            );
        } else {
            self.confirm = true;
            self.replace = false;
        }
        Action::Stay
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use Command::*;

    #[test]
    fn restore_is_staged_until_after_quit_and_cancel_owns_the_default() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir_all(root.join("user/extdata"))?;
        let file = root.join("user/extdata/a");
        fs::write(&file, b"saved")?;
        let mut b = Browser::default();
        b.open(root);
        assert_eq!(b.count(), 0);
        assert!(matches!(b.apply(root, Confirm), Action::Stay));
        assert_eq!(b.row, 1);
        fs::write(&file, b"current")?;
        b.apply(root, Confirm);
        assert!(b.confirm && !b.replace);
        assert!(b.click(550, FIRST + 1).is_none());
        assert!(b.click(650, 610).is_none());
        assert!(matches!(b.apply(root, Confirm), Action::Stay));
        assert!(!b.confirm);
        b.apply(root, b.click(51, FIRST + 1).unwrap());
        b.apply(root, Right);
        b.apply(root, Back);
        assert!(!b.confirm && !b.replace);
        b.apply(root, Confirm);
        let Action::Restart(pending) = b.apply(root, b.click(750, 621).unwrap()) else {
            panic!()
        };
        assert_eq!(fs::read(&file)?, b"current");
        assert_eq!(list(root)?.len(), 2);
        pending.commit(root)?;
        assert_eq!(fs::read(&file)?, b"saved");
        Ok(())
    }

    #[test]
    fn scroll_wrap_click_and_corruption_after_preview() -> Result<()> {
        let temp = tempfile::tempdir()?;
        let root = temp.path();
        fs::create_dir(root.join("user"))?;
        let file = root.join("user/slot");
        for i in 0..9 {
            fs::write(&file, [i])?;
            backup(root)?;
        }
        let mut b = Browser::default();
        b.open(root);
        assert_eq!(b.count(), 9);
        b.apply(root, Previous);
        assert_eq!((b.row, b.first), (9, 3));
        assert_eq!(b.click(200, FIRST), Some(Click(4, 0)));
        assert_eq!(b.click(200, FIRST + STEP * 6 - 1), Some(Click(9, 0)));
        assert_eq!(b.click(1205, FIRST + 2), Some(Left));
        b.apply(root, Next);
        assert_eq!((b.row, b.first), (0, 0));
        b.apply(root, Right);
        b.apply(root, Next);
        b.apply(root, Confirm);
        assert!(b.confirm);
        let id = b.ids[6].clone();
        assert_eq!(b.visible[5].id, id);
        fs::write(root.join("backups").join(id).join("slot"), b"changed")?;
        b.apply(root, Right);
        assert!(matches!(b.apply(root, Confirm), Action::Stay));
        assert!(!b.confirm && b.failed);
        assert_eq!(fs::read(&file)?, [8]);
        b.apply(root, Right);
        b.apply(root, Next);
        assert!(b.invalid_selection());
        b.apply(root, Confirm);
        assert!(b.failed && !b.confirm);
        assert_eq!(fs::read(&file)?, [8]);
        b.apply(root, Next);
        assert!(!b.invalid_selection() && !b.failed && b.message.is_none());
        b.apply(root, Confirm);
        assert!(b.confirm && !b.replace);
        b.apply(root, Back);
        assert_eq!(b.row, 8);
        b.apply(root, Previous);
        assert!(b.invalid_selection() && !b.confirm);
        b.apply(root, Right);
        assert!(!b.invalid_selection());
        assert_eq!(fs::read(&file)?, [8]);
        Ok(())
    }
}
