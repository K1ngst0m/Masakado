use super::*;
use crate::book::Book;

/// The first row.
const TOP: i32 = 271;

/// The columns of Analyze: where each begins and how wide it is.
const HP: [i32; 2] = [380, 52];
const MP: [i32; 2] = [437, 52];

impl Ui {
    pub(super) fn book(&mut self, v: &Book) {
        if self.tabs.changing() && self.turn_tabs(&View::Book(v.clone())) {
            return;
        }
        // It goes with the vitals above it.
        let offset = v.away.map_or(0, status::left);
        if offset < 520 {
            self.book_sheet(v, true);
            if matches!(v.tag, "book_prompt" | "book_confirm" | "book_notice") {
                self.actions_at(&v.keys, 520, TOP + 182);
            } else {
                self.fusion_foot(&v.help, &v.keys);
            }
        }
        if v.away.is_some() {
            self.slide_sheet(offset.min(520));
        }
    }

    /// The list down to its box of help. The cursor can be off it.
    pub(super) fn book_sheet(&mut self, v: &Book, lit: bool) {
        // The upper-right guest ledger already owns Macca and the debit.
        // While Mido speaks the white dialogue stretches below both columns.
        let talking = matches!(v.tag, "book_prompt" | "book_confirm" | "book_notice");
        let sort = v.tag == "book_sort";
        let enabled = matches!(v.tag, "book" | "register" | "registered");
        let listed = v.title.starts_with("Register");
        // The register has one more line below its list.
        let costs = listed && !talking;
        let span = if talking { 5 } else { 8 };
        let step = if talking { 34 } else { 36 };
        let end = match (talking, costs) {
            (true, _) => TOP + 5 * step + 8,
            (_, true) => glass::FOOT - 32,
            _ => glass::FOOT,
        };
        let first = v
            .row
            .saturating_sub(2)
            .min(v.rows.len().saturating_sub(span));
        let (name, what) = v.title.split_once("   /   ").unwrap_or((v.title, ""));
        let name = match (listed, v.analyzes()) {
            (false, false) => "Compendium",
            _ => name,
        };
        self.fusion_head(name, None, false);
        self.iv_name([190, 221, 210, 22], PAPER, what, 0.);
        let place = format!("{} / {}", v.start + v.row + 1, v.count);
        self.iv_number([400, 220, 108, 22], PAPER, &place, 1.);
        let names = [(90, 42, "Lv"), (134, 82, "Race"), (224, 60, "Name")];
        let last: &[_] = if v.analyzes() {
            &[(HP[0], HP[1], "HP"), (MP[0], MP[1], "MP")]
        } else {
            &[(376, 120, "Summon Cost")]
        };
        self.columns([0, 247, 520, TOP - 247], &[&names, last].concat());
        for on in [false, true] {
            for (ix, entry) in v.rows.iter().enumerate().skip(first).take(span) {
                // No row is raised behind a box.
                if (lit && v.row == ix && !sort) != on {
                    continue;
                }
                let y = TOP + (ix - first) as i32 * step;
                let d = &entry.demon;
                let b = if on {
                    let b = [6, y - 5, 486, step + 11];
                    self.raised_row(b, shop::Glint::LIST);
                    b
                } else {
                    let b = [0, y, 490, step];
                    self.row_plate(b);
                    let [y, tall] = [y + 1, step - 5];
                    self.column_backs([0, y, tall], [[90, 42], [134, 82]]);
                    if entry.vitals.is_some() {
                        self.rect([HP[0], y, HP[1], tall], 0xef945a, 255);
                        self.rect([MP[0], y, MP[1], tall], 0x5a8e6b, 255);
                    } else {
                        self.rect([380, y, 109, tall], 0x4a494a, 224);
                    }
                    b
                };
                if enabled {
                    self.hits.push((b, Intent::Move(v.start + ix)));
                }
                let mid = y + step / 2 - if on { 2 } else { 1 };
                let eye = [if on { 9 } else { 22 }, mid - 15, 60, 30];
                self.art.eye(&mut self.canvas, d.id, eye, 1.);
                if d.stock {
                    self.stock_mark(eye);
                }
                let shown = crate::mido::Demon {
                    stock: false,
                    ..d.clone()
                };
                self.demon_line(&shown, [0, mid], [92, 134, 224, 376], u8::MAX, on);
                if entry.grown {
                    let level = [92, mid - 12, 33, 24];
                    self.iv_number(level, fusion::GREEN, &d.level.to_string(), 1.);
                }
                if let Some(vitals) = entry.vitals {
                    let inks = if on { [0xffeb39, 0x6bbe29] } else { [PAPER; 2] };
                    for ((n, [x, w]), ink) in vitals.iter().zip([HP, MP]).zip(inks) {
                        self.iv_number([x, mid - 13, w - 5, 26], ink, &n.to_string(), 1.);
                    }
                    continue;
                }
                let color = match entry.price {
                    Some(p) if p > entry.old => fusion::GREEN,
                    Some(p) if p < entry.old => 0xff9986,
                    _ => PAPER,
                };
                let price = entry.price.map_or_else(|| "—".into(), |p| p.to_string());
                self.iv_number([384, mid - 13, 100, 26], color, &price, 1.);
            }
        }
        if v.count > span {
            let bar = [496, TOP + 4, 22, end - TOP - 8];
            self.scroll_track(bar, v.start + first, span, v.count);
        }
        if costs {
            self.rect([0, end, 520, glass::FOOT - end], 0, 255);
            self.iv_name(
                [12, end + 6, 300, 21],
                fusion::ORANGE,
                "Previous summon cost",
                0.,
            );
            let old = format!("{} Macca", v.rows[v.row].old);
            self.iv_name([300, end + 6, 208, 21], PAPER, &old, 1.);
        }
        let labels: Vec<_> = v.menu.iter().map(String::as_str).collect();
        if sort {
            self.sheet_sort(&labels, v.focus);
        } else if !labels.is_empty() {
            self.darken([0, 247, 520, end - 247], 132);
            let start = self.hits.len();
            let rows: Vec<_> = labels.iter().map(|s| vec![*s]).collect();
            let high = 50 * rows.len() as i32;
            let y = TOP + (end - TOP - high) / 2;
            self.answer_rows(&rows, v.focus, [96, y, 340, 50], false);
            for (_, hit) in &mut self.hits[start..] {
                if let Intent::Choice(i) = *hit {
                    *hit = Intent::Move(i);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_register_scrolls_and_releases_both_rows_and_keys_on_exit() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let entry = crate::book::Row {
            demon: crate::mido::Demon {
                stock: false,
                fallen: false,
                name: "Angel".into(),
                race: "Divine".into(),
                id: 78,
                level: 3,
            },
            price: Some(958),
            vitals: None,
            old: 958,
            grown: false,
        };
        let page = Book {
            tag: "register",
            title: "Register",
            money: 12320,
            rows: vec![entry; 10],
            start: 14,
            count: 24,
            row: 9,
            menu: vec![],
            focus: 9,
            caption: "",
            help: Default::default(),
            keys: vec![Action(Pad::X, "Reg. All")],
            away: None,
            turn: None,
        };
        let click = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        ui.update(&View::Book(page.clone()), 1, None);
        assert_eq!(click(&ui, 80., 294.), Some(Intent::Move(16)));
        assert_eq!(click(&ui, 80., 563.), Some(Intent::Move(23)));
        assert_eq!(click(&ui, 80., 610.), None);
        assert_eq!(click(&ui, 300., 678.), Some(Intent::Key(Pad::X)));
        ui.update(&View::Hidden, 2, None);
        for (x, y) in [(80., 563.), (300., 678.), (1200., 34.)] {
            assert_eq!(click(&ui, x, y), None);
        }
        assert!(ui.hits.is_empty());

        // On its way out it moves by columns, with nothing to click.
        let wide = |ui: &mut Ui, tick: u64, view: &View| {
            ui.update(view, tick, None);
            assert!(ui.hits.is_empty() && ui.hint_hits.is_empty());
            let row = |x: &u32| ui.layer().pixel(*x, 225).is_some_and(|p| p.alpha() == 255);
            (0..1280).filter(row).count()
        };
        let away = |age| {
            View::Book(Book {
                away: Some(age),
                keys: vec![],
                tag: "book_return",
                ..page.clone()
            })
        };
        for (age, left) in [(4, 520), (5, 390), (6, 390), (7, 260), (9, 130), (11, 0)] {
            assert_eq!(wide(&mut ui, 10 + u64::from(age), &away(age)), left);
        }
        // The game keeps its keys a while, but they are not for Mido.
        let old = [(Pad::L, "Profile"), (Pad::X, "Reg. All"), (Pad::A, "OK")];
        let old = View::Actions(old.map(|(key, label)| Action(key, label)).to_vec());
        ui.popups.sample(&View::Book(page.clone()), 30);
        ui.popups.sample(&old, 31);
        let View::Actions(keys) = &old else {
            unreachable!()
        };
        assert!(!ui.current(keys).iter().any(|a| a.1 == "Reg. All"));
    }
}
