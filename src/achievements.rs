//! Events follow live battle transitions. Reading a slot or opening Camp
//! cannot count as combat. No writing to guest state or the save tree.
#[path = "../engine/adapters/achievements.rs"]
mod sdk;
use crate::{game::View, Options};
use std::ffi::CStr;

pub struct Session {
    channel: sdk::Channel,
    progress: Tracker,
    baseline: Option<Progress>,
    sent: std::collections::BTreeSet<&'static CStr>,
}

impl Session {
    pub fn start(o: &Options) -> Option<Self> {
        if o.verify || o.record.is_some() || o.console {
            return None;
        }
        let channel = sdk::Channel::start(
            c"masakado",
            o.headless || o.replay.is_some(),
            o.clock.is_some() || o.trace || o.frames != u64::MAX,
        )?;
        Some(Self {
            channel,
            progress: Tracker::default(),
            baseline: None,
            sent: Default::default(),
        })
    }
    pub fn boot(&mut self, modified: bool) {
        self.progress = Tracker::default();
        self.baseline = None;
        self.channel.mods(modified);
    }
    pub fn tick(&mut self, view: &View, m: &zakuro_core::memory::Memory) {
        self.channel.frame();
        // Previews can temporarily replace the live guest record. A
        // completed load establishes a baseline, never a batch of unlocks.
        if matches!(
            view,
            View::Title { .. } | View::FileTransfer { saving: false, .. }
        ) {
            self.baseline = None;
        }
        let mut emit = |event: &'static CStr| {
            if self.sent.insert(event) {
                self.channel.event(event);
            }
        };
        let loaded = self.progress.observe(view, &mut emit);
        if matches!(view, View::Field(..) | View::Town(..) | View::Camp(..)) {
            if let Some(now) = Progress::read(m) {
                if let Some(prev) = self.baseline.replace(now) {
                    prev.compare(now, &mut emit);
                }
            }
        }
        if loaded {
            self.channel.loaded();
        }
    }
}

#[derive(Default)]
struct Tracker {
    loaded: bool,
    battle: bool,
    full: bool,
    flynn_smirk: bool,
}
impl Tracker {
    fn observe(&mut self, view: &View, mut emit: impl FnMut(&'static CStr)) -> bool {
        match view {
            View::Title { .. } | View::Files { .. } | View::FilePrompt(_) => {
                *self = Self::default()
            }
            View::FileTransfer { saving, .. } => {
                *self = Self {
                    loaded: !saving,
                    ..Default::default()
                };
            }
            View::Battle(b) => {
                self.battle = true;
                self.full |= b.members.iter().filter(|(_, h)| h.hp > 0).count() == 4;
                if let Some((_, hero)) = b.members.iter().find(|(_, h)| h.unit == 0) {
                    if hero.smirk && !self.flynn_smirk {
                        emit(c"flynn_smirk");
                    }
                    self.flynn_smirk = hero.smirk;
                }
            }
            View::ResultNext | View::AppAward(..) | View::Level(_) | View::Allot(..)
                if self.battle =>
            {
                emit(c"battle_rewards");
                if self.full {
                    emit(c"full_party");
                }
                self.battle = false;
                self.full = false;
                self.flynn_smirk = false;
            }
            View::Field(..) | View::Town(..) | View::Camp(..) => {
                let notify = self.loaded;
                *self = Self::default();
                return notify;
            }
            _ => (),
        }
        false
    }
}
#[test]
fn rewards_require_a_battle_and_cannot_repeat_on_the_same_screen() {
    let mut t = Tracker::default();
    let mut hits = Vec::new();
    for view in [
        View::ResultNext,
        View::Battle(Default::default()),
        View::Hidden,
        View::ResultNext,
        View::ResultNext,
        View::Battle(Default::default()),
        View::FileTransfer {
            saving: false,
            step: 1,
        },
        View::ResultNext,
    ] {
        assert!(!t.observe(&view, |name| hits.push(name)));
    }
    assert_eq!(hits, [c"battle_rewards"]);
}

#[derive(Clone, Copy, Default)]
struct Progress {
    level: u8,
    quests: u16,
    money: u32,
    stock: u8,
}
impl Progress {
    fn read(m: &zakuro_core::memory::Memory) -> Option<Self> {
        let s = crate::game::ptr(m, 0x43e2ac)?;
        let level = crate::pages::byte(m, s + 0x106)?;
        let money = m.plain_read32(s + 0x8c)?;
        if !(1..=99).contains(&level) || money > 99_999_999 {
            return None;
        }
        let mut stock = 0;
        for slot in 0..24 {
            let id = crate::pages::half(m, s + 0x162 + slot * 0x604)?;
            stock += u8::from((1..=1200).contains(&id));
        }
        // Same completion bit and record address as the quest journal.
        let mut quests = 0;
        for id in 1..=230 {
            quests += u16::from(m.plain_read32(s + 0xbba4 + 4 * id)? & 8 != 0);
        }
        Some(Self {
            level,
            quests,
            money,
            stock,
        })
    }
    fn compare(self, now: Self, mut emit: impl FnMut(&'static CStr)) {
        if self.level < 5 && now.level >= 5 {
            emit(c"level_5");
        }
        if self.level < 10 && now.level >= 10 {
            emit(c"level_10");
        }
        if self.level < 25 && now.level >= 25 {
            emit(c"level_25");
        }
        if self.level < 50 && now.level >= 50 {
            emit(c"level_50");
        }
        if self.level < 75 && now.level >= 75 {
            emit(c"level_75");
        }
        if self.level < 99 && now.level >= 99 {
            emit(c"level_99");
        }
        if self.quests < 1 && now.quests >= 1 {
            emit(c"quests_1");
        }
        if self.quests < 10 && now.quests >= 10 {
            emit(c"quests_10");
        }
        if self.quests < 30 && now.quests >= 30 {
            emit(c"quests_30");
        }
        if self.quests < 60 && now.quests >= 60 {
            emit(c"quests_60");
        }
        if self.quests < 100 && now.quests >= 100 {
            emit(c"quests_100");
        }
        if self.money < 1000 && now.money >= 1000 {
            emit(c"money_1000");
        }
        if self.money < 10000 && now.money >= 10000 {
            emit(c"money_10000");
        }
        if self.money < 100000 && now.money >= 100000 {
            emit(c"money_100000");
        }
        if self.stock < 4 && now.stock >= 4 {
            emit(c"stock_4");
        }
        if self.stock < 8 && now.stock >= 8 {
            emit(c"stock_8");
        }
        if self.stock < 12 && now.stock >= 12 {
            emit(c"stock_12");
        }
        if self.stock < 20 && now.stock >= 20 {
            emit(c"stock_20");
        }
    }
}
#[test]
fn progress_only_reports_upward_crossings_and_the_catalog_covers_them() {
    let low = Progress {
        level: 4,
        quests: 0,
        money: 999,
        stock: 3,
    };
    let high = Progress {
        level: 99,
        quests: 120,
        money: 250000,
        stock: 24,
    };
    let mut events = std::collections::BTreeSet::new();
    low.compare(high, |e| {
        assert!(events.insert(e.to_str().unwrap()));
    });
    high.compare(high, |_| panic!("repeat"));
    high.compare(low, |_| panic!("decrease"));
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../achievements.json")).unwrap();
    let rows = data["achievements"].as_array().unwrap();
    assert_eq!(events.len(), rows.len() - 3);
    for entry in &rows[3..] {
        assert!(events.contains(entry["event"].as_str().unwrap()));
    }
}
