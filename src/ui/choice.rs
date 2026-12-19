//! Choice lists and IV's currency and inventory panels.
use super::*;
use crate::game::Balance;
const BALANCE_WIDTH: i32 = 384;
impl Ui {
    fn wrap<'a>(&self, text: &'a str, size: f32, width: i32) -> Vec<&'a str> {
        let font = self.font.as_scaled(size);
        let measure = |s: &str| {
            s.chars()
                .map(|c| font.h_advance(font.glyph_id(c)))
                .sum::<f32>()
        };
        let limit = width as f32;
        let mut remaining = text;
        let mut lines = Vec::new();
        loop {
            let total = measure(remaining);
            if total <= limit {
                break;
            }
            // Balance two-line replies instead of leaving a single word
            // at the bottom of a wide selected row.
            let mut split: Option<(usize, f32)> = None;
            for (at, _) in remaining.match_indices(' ') {
                let left = measure(&remaining[..at]);
                if left > limit {
                    break;
                }
                let right = total - left - measure(" ");
                if right > limit
                    || left < right
                    || split.is_none_or(|(_, old)| (left - right).abs() < old)
                {
                    split = Some((at, (left - right).abs()));
                }
            }
            let Some((at, _)) = split else { break };
            lines.push(&remaining[..at]);
            remaining = remaining[at..].trim_start();
        }
        lines.push(remaining);
        lines
    }
    // Return the first safe answer row. Keep the readout outside the
    // raised row's hit box, including when the quoted amount is negative.
    fn choice_balance(&mut self, balance: Option<&Balance>) -> i32 {
        let Some(balance) = balance else {
            return 81;
        };
        let (x, y, w) = (1258 - BALANCE_WIDTH, 79, BALANCE_WIDTH);
        let line = |ui: &mut Self, top, split, color| {
            ui.rect([x, top, w, 46], color, 255);
            ui.rect([x + split, top + 3, w - split - 4, 40], 0xe1e0e4, 255);
        };
        match balance {
            // Leave the top two guest rows and their hit area untouched,
            // including when changing the selection hides the Total.
            Balance::OnScene => return 139,
            Balance::Coins(n) => {
                line(self, y, 212, 0);
                self.art.sprite(
                    &mut self.canvas,
                    "messagewindow",
                    0,
                    297,
                    [x + 11, y + 8, 30, 30],
                    1.,
                );
                if !self.art.sprite(
                    &mut self.canvas,
                    "messagewindow",
                    0,
                    296,
                    [x + 48, y + 11, 153, 25],
                    1.,
                ) {
                    self.iv_text([x + 42, y + 8, 162, 30], GOLD, "Play Coin", 0.5);
                }
                self.iv_number([x + 216, y + 5, 155, 36], 0, &format!("×{n}"), 1.);
            }
            Balance::Macca { amount, change } => {
                line(self, y, 130, 0);
                if !self.art.sprite(
                    &mut self.canvas,
                    "messagewindow",
                    0,
                    259,
                    [x + 9, y + 3, 112, 40],
                    1.,
                ) {
                    self.iv_text([x, y + 8, 130, 30], GOLD, "Macca", 0.5);
                }
                self.iv_number([x + 137, y + 5, 234, 36], 0, &amount.to_string(), 1.);
                if *change != 0 {
                    let y = y + 47;
                    line(self, y, 130, 0xffaa00);
                    if !self.art.sprite(
                        &mut self.canvas,
                        "messagewindow",
                        0,
                        260,
                        [x + 9, y + 3, 112, 40],
                        1.,
                    ) {
                        self.iv_text([x, y + 8, 130, 30], 0, "Total", 0.5);
                    }
                    self.iv_number(
                        [x + 137, y + 5, 234, 36],
                        if *change < 0 { 0xc40000 } else { 0 },
                        &format!("{change:+}"),
                        1.,
                    );
                    return y + 60;
                }
            }
            Balance::Item { name, icon, count } => {
                line(self, y, 278, 0);
                let icon = icon.is_some_and(|id| {
                    self.art
                        .sprite(&mut self.canvas, "icon", 1, id, [x + 7, y + 8, 30, 30], 1.)
                });
                let left = if icon { 41 } else { 10 };
                self.iv_text([x + left, y + 8, 270 - left, 30], PAPER, name, 0.);
                self.iv_number([x + 281, y + 5, 92, 36], 0, &format!("×{count}"), 1.);
            }
        }
        y + 60
    }
    pub(super) fn choice(
        &mut self,
        rows: &[String],
        row: usize,
        held: Option<&Balance>,
        battle: bool,
    ) {
        // The guest story caption starts at the bottom quarter. Keep short
        // prompts at the upper edge, clear of the speaker and name banner.
        let y = self.choice_balance(held);
        let available = 491 - y;
        let mut step = (available / rows.len() as i32).min(56);
        let font = self.font.as_scaled(34.);
        let width = rows
            .iter()
            .map(|s| {
                s.chars()
                    .map(|c| font.h_advance(font.glyph_id(c)))
                    .sum::<f32>()
                    .ceil() as i32
            })
            .max()
            .unwrap_or(0);
        let min_width = if held.is_some() { BALANCE_WIDTH } else { 270 };
        let mut w = (width + 92).clamp(min_width, if battle { 409 } else { 880 });
        let mut labels = rows
            .iter()
            .map(|label| {
                if battle {
                    self.wrap(label, 30., w - 56)
                } else {
                    vec![label.as_str()]
                }
            })
            .collect::<Vec<_>>();
        let lines = labels.iter().map(Vec::len).max().unwrap_or(1) as i32;
        if lines > 1 {
            let needed = lines * 32 + 12;
            if needed * rows.len() as i32 <= available - 15 {
                step = needed;
            } else {
                w = (width + 92).clamp(min_width, 600);
                labels = rows.iter().map(|s| vec![s.as_str()]).collect();
            }
        }
        let x = 1258 - w;
        self.answer_rows(&labels, row, [x, y, w, step], battle);
    }
    pub(super) fn answer_rows(
        &mut self,
        labels: &[Vec<&str>],
        row: usize,
        [x, y, w, step]: Box2,
        battle: bool,
    ) {
        let h = step * labels.len() as i32;
        self.rect([x - 4, y - 6, w + 8, h + 12], 0x050607, 249);
        self.rect([x, y, w, h], 0xf6f5f7, 248);
        self.art
            .sprite(&mut self.canvas, "partypanel", 2, 0, [x, y, w, h], 0.20);
        for yy in (y..y + h).step_by(4) {
            self.rect([x, yy, w, 1], 0x60626b, 20);
        }
        for (i, label) in labels.iter().enumerate() {
            let top = y + step * i as i32;
            let selected = i == row;
            let extra = (16. * self.motion.lift(i)).round() as i32;
            let bounds = [x - extra, top, w + extra, step];
            if selected {
                self.rect(bounds, 0x030406, 255);
                self.rect([x - extra, top, 3, step], LIME, 255);
                let mid = top + step / 2;
                for k in 0..12 {
                    self.rect([x + 18 - extra + k, mid - 12 + k, 1, 25 - 2 * k], LIME, 255);
                }
            }
            let line_h = step / label.len() as i32;
            for (j, line) in label.iter().enumerate() {
                self.align(
                    [x + 36, top + j as i32 * line_h, w - 42, line_h],
                    if selected { 0xbaff28 } else { 0x101014 },
                    if battle { 30. } else { 34. },
                    line,
                    0.,
                );
            }
            self.hits.push((bounds, Intent::Choice(i)));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoted_and_held_amounts_never_confirm_an_answer() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let rows = ["Comply".into(), "Refuse".into(), "Cheat".into()];
        for (balance, top) in [
            (None, 81),
            (Some(Balance::Coins(42)), 139),
            (Some(Balance::OnScene), 139),
            (
                Some(Balance::Macca {
                    amount: 342,
                    change: -401,
                }),
                186,
            ),
            (
                Some(Balance::Macca {
                    amount: 1201,
                    change: 0,
                }),
                139,
            ),
            (
                Some(Balance::Item {
                    name: "Ma Incense".into(),
                    icon: None,
                    count: 0,
                }),
                139,
            ),
        ] {
            ui.hits.clear();
            ui.choice(&rows, 0, balance.as_ref(), true);
            let hit = |y: i32| ui.hit((1100. / 1280., y as f32 / 720.), false);
            assert_eq!(hit(top - 2), None);
            for i in 0..3 {
                assert_eq!(hit(top + i * 56 + 1), Some(Intent::Choice(i as usize)));
            }
            if balance.is_some() {
                assert_eq!(hit(102), None);
            }
            if top == 186 {
                assert_eq!(hit(149), None);
            }
        }
    }
}
