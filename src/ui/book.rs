use super::*;
use crate::book::Book;

impl Ui {
    pub(super) fn book(&mut self, v: &Book) {
        // It goes with the vitals above it.
        let offset = v.away.map_or(0, status::left);
        if offset < 520 {
            self.book_page(v);
        }
        if v.away.is_some() {
            self.slide_sheet(offset.min(520));
        }
    }

    fn book_page(&mut self, v: &Book) {
        // The upper-right guest ledger already owns Macca and the debit.
        // While Mido speaks the white dialogue stretches below both columns.
        let talking = matches!(v.tag, "book_prompt" | "book_confirm" | "book_notice");
        let sort = v.tag == "book_sort";
        let enabled = matches!(v.tag, "book" | "register" | "registered");
        let span = if talking { 5 } else { 8 };
        let first = v
            .row
            .saturating_sub(2)
            .min(v.rows.len().saturating_sub(span));
        self.mido_header(
            0,
            216,
            520,
            v.title,
            &format!("{} / {}", v.start + v.row + 1, v.count),
        );
        self.rect([0, 252, 520, 30], 0xffa800, 255);
        for (x, w, title) in [
            (73, 47, "Lv"),
            (121, 109, "Race"),
            (230, 161, "Name"),
            (392, 128, "Summon cost"),
        ] {
            self.text([x, 252, w, 30], INK, 24., title);
        }
        let step = if talking { 32 } else { 37 };
        self.silver_paper([0, 282, 520, if talking { 162 } else { 330 }]);
        for (ix, entry) in v.rows.iter().enumerate().skip(first).take(span) {
            let y = 282 + (ix - first) as i32 * step;
            let d = &entry.demon;
            let on = v.row == ix && v.menu.is_empty();
            let shift = if v.menu.is_empty() {
                (self.motion.lift(ix) * 12.).round() as i32
            } else {
                0
            };
            let x = 12 - shift;
            let b = [x, y, 496 - x, step];
            self.rect([0, y, x, step], INK, 255);
            self.mido_row(b, on);
            if enabled {
                self.hits.push((b, Intent::Move(v.start + ix)));
            }
            self.art.eye(
                &mut self.canvas,
                d.id,
                [x + 5, y + (step - 30) / 2, 60, 30],
                1.,
            );
            if d.stock {
                self.stock_mark([x + 5, y + (step - 30) / 2, 60, 30]);
            }
            let ink = if on { LIME } else { INK };
            self.text([76, y, 45, step], ink, 27., &d.level.to_string());
            self.align([121, y, 109, step], ink, 24., &d.race, 0.);
            self.align([230, y, 161, step], ink, 27., &d.name, 0.);
            self.rect([392, y + 1, 104, step - 2], INK, if on { 255 } else { 215 });
            let color = match entry.price {
                Some(p) if p > entry.old => LIME,
                Some(p) if p < entry.old => 0xff9986,
                _ => PAPER,
            };
            self.align(
                [396, y, 94, step],
                color,
                27.,
                &entry.price.map_or_else(|| "—".into(), |p| p.to_string()),
                1.,
            );
        }
        let foot = 282 + step * (v.rows.len() - first).min(span) as i32;
        if v.count > span {
            self.scroll_track(
                [497, 284, 22, step * span as i32 - 4],
                v.start + first,
                span,
                v.count,
            );
        }
        if !talking && !sort {
            if v.tag == "register" {
                self.rect([0, 578, 520, 34], INK, 255);
                let previous = v.rows[v.row].old;
                self.iv_text(
                    [6, 581, 505, 28],
                    GOLD,
                    &format!("Previous summon cost   {previous} Macca"),
                    1.,
                );
            }
            self.sheet_footer(&v.help, &[]);
        }
        if !v.menu.is_empty() {
            let y = if sort { 316 } else { 325 };
            let height = 42 * v.menu.len() as i32;
            self.rect([0, 282, 520, (foot - 282).max(y + height - 282)], INK, 132);
            self.mido_header(42, y - 34, 436, v.caption, "");
            for (i, label) in v.menu.iter().enumerate() {
                self.destination(
                    [42, y + 42 * i as i32, 436, 42],
                    label,
                    i,
                    i == v.focus,
                    true,
                );
            }
            if sort {
                self.mido_help(42, y + height, 436, &v.help);
            }
        }
        self.actions_at(
            &v.keys,
            if talking { 520 } else { 515 },
            if talking { 445 } else { 674 },
        );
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
                name: "Angel".into(),
                race: "Divine".into(),
                id: 78,
                level: 3,
            },
            price: Some(958),
            old: 958,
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
        };
        let click = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        ui.update(&View::Book(page.clone()), 1, None);
        assert_eq!(click(&ui, 80., 294.), Some(Intent::Move(16)));
        assert_eq!(click(&ui, 80., 563.), Some(Intent::Move(23)));
        assert_eq!(click(&ui, 80., 610.), None);
        assert_eq!(click(&ui, 478., 695.), Some(Intent::Key(Pad::X)));
        ui.update(&View::Hidden, 2, None);
        for (x, y) in [(80., 563.), (478., 695.), (1200., 34.)] {
            assert_eq!(click(&ui, x, y), None);
        }
        assert!(ui.hits.is_empty());

        // On its way out it moves by columns, with nothing to click.
        let wide = |ui: &mut Ui, tick: u64, view: &View| {
            ui.update(view, tick, None);
            assert!(ui.hits.is_empty() && ui.hint_hits.is_empty());
            let row = |x: &u32| ui.layer().pixel(*x, 267).is_some_and(|p| p.alpha() == 255);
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
