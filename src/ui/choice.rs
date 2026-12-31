//! Choice lists and IV's currency and inventory panels.
use super::*;
use crate::game::Balance;
use zakuro_gpu::ImmediateTransform;
const BALANCE_WIDTH: i32 = 384;
const LEFT: i32 = 38;

// Negotiation portraits use a 512-square ETC1A4 sheet. The padding is
// asymmetric, so a quad's centre alone puts even Kingu on the right.
#[derive(Clone, Copy)]
struct Negotiator {
    offset: usize,
    x: i32,
    y: i32,
}
impl Negotiator {
    fn right_heavy(self, ram: &[u8]) -> Option<bool> {
        let sheet = ram.get(self.offset..)?.get(..512 * 512)?;
        let mut weight = [0u32; 2];
        // Sample the first alpha nibble per 8x8 tile in the upper face
        // band. The game stores this texture in RAM, no framebuffer read.
        for row in 0..64 {
            if !(16..112).contains(&(self.y + row * 8)) {
                continue;
            }
            for col in 0..64 {
                let x = self.x + col * 8;
                if (0..400).contains(&x) {
                    let tile = (row * 64 + col) as usize;
                    weight[usize::from(x >= 200)] += u32::from(sheet[tile * 64] & 15);
                }
            }
        }
        let [left, right] = weight;
        // Keep centred poses on the usual layout, including wide wings.
        (left + right != 0).then_some(right * 2 > left * 3)
    }
}

// Track the screen halves occupied by story portraits separately from
// the active speaker. The centre hologram and small room characters
// should not displace the answer list.
thread_local! {
    // The caption background starts a contiguous run through the last
    // name glyph. Other pages reuse both font atlases at the same depths.
    static CAPTION: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    // What the page on show does with the rest of the upper screen.
    static PAGE: std::cell::Cell<Option<(f32, ImmediateTransform)>> =
        const { std::cell::Cell::new(None) };
    static NEGOTIATOR: std::cell::Cell<Option<Negotiator>> = const { std::cell::Cell::new(None) };
    static SPEAKERS: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
    static LIT: std::cell::Cell<u8> = const { std::cell::Cell::new(0) };
}
pub(crate) fn set_page(page: Option<(f32, ImmediateTransform)>) {
    PAGE.set(page);
}

/// For everything the game draws on its upper screen. The speech box comes
/// first, whatever the page, or it would change width from one to the next.
pub(crate) fn upper_screen(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    if fit_caption(aspect, regs, vs, vertices) {
        return;
    }
    super::combat::join_ribbon(vertices);
    if let Some((factor, page)) = PAGE.get() {
        page(factor, regs, vs, vertices);
    }
}

/// Keeps the speech box and its text in their proportions.
fn fit_caption(
    aspect: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) -> bool {
    use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
    let caption = CAPTION.replace(false);
    if vertices.len() != 4 {
        return false;
    }
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    let sheet = regs[REG_TEXTURE0_DIMENSIONS];
    let depth = z * 256.;
    let frame =
        sheet == 0x0200_0080 && depth == 245. && [x, y, right, bottom] == [-190., -43., 189., 42.];
    // A shop's Macca comes right after the text, from the same sheet. It is
    // at the top, where no part of the box is.
    let above = vs.float_uniforms[1][3] == 1. && y < 120.;
    let follows = caption
        && !above
        && matches!(
            (sheet, depth),
            // The third has the pictures of the buttons.
            (0x0200_0080, 245. | 237. | 235. | 230. | 205.)
                | (0x0080_0200, 0.)
                | (0x0080_0040, 245.)
        );
    // It grows, shrinks and slides by its matrix. The lower screen has a
    // scale of its own.
    let upper = matches!(vs.float_uniforms[1], [scale, 0., 0., _]
        if scale < 0. && (frame || (scale + 0.00625).abs() > 1e-6));
    if (frame || follows) && upper {
        CAPTION.set(true);
        if aspect != crate::projection::BASE {
            ::mido::sprites::scale_about(
                &vs.float_uniforms[..],
                vertices,
                [0.; 2],
                [crate::projection::BASE / aspect, 1.],
            );
        }
        return true;
    }
    false
}

pub(crate) fn observe_dialogue(
    _: f32,
    regs: &[u32],
    vs: &zakuro_gpu::shader::ShaderUnit,
    vertices: &mut [[zakuro_gpu::shader::Vec4; 16]],
) {
    use zakuro_common::memory_map::FCRAM_PADDR;
    use zakuro_gpu::registers::{
        REG_TEXTURE0_ADDRESS, REG_TEXTURE0_DIMENSIONS, REG_TEXTURE0_FORMAT,
    };
    if vertices.len() != 4 {
        return;
    }
    let [x, y, z, _] = vertices[0][0];
    let [right, bottom, ..] = vertices[3][0];
    // In the bar IV puts both busts in perspective. The speaker uses
    // full vertex colour while the listener is darkened to 127/255.
    let m = vs.float_uniforms[1];
    if regs[REG_TEXTURE0_DIMENSIONS] == 0x02000200
        && regs[REG_TEXTURE0_FORMAT] & 15 == 0
        && m[0] < -1.
        && m[3] == 0.
    {
        let [r, g, b, a] = vertices[0][1];
        if (y - 25.).abs() < 0.01
            && (bottom + 25.).abs() < 0.01
            && ((right - x).abs() - 50.).abs() < 0.01
            && a > 0.5
        {
            let centre = (x + right) * 0.5;
            let side = if centre >= 3. {
                2
            } else if centre <= -3. {
                1
            } else {
                3
            };
            SPEAKERS.set(SPEAKERS.get() | side);
            if r.min(g).min(b) > 0.75 {
                LIT.set(LIT.get() | side);
            }
            return;
        }
    }
    if m != [-0.005, 0., 0., 1.] {
        super::navigator::fit_near_sign(regs, vs, vertices);
        return;
    }
    if regs[REG_TEXTURE0_DIMENSIONS] == 0x02000200
        && regs[REG_TEXTURE0_FORMAT] & 15 == 13
        && z == 105. / 256.
        && right - x == 512.
        && bottom - y == 512.
        && (-512.0..400.).contains(&x)
        && (-512.0..240.).contains(&y)
    {
        if let Some(offset) = regs[REG_TEXTURE0_ADDRESS]
            .checked_mul(8)
            .and_then(|p| p.checked_sub(FCRAM_PADDR))
        {
            NEGOTIATOR.set(Some(Negotiator {
                offset: offset as usize,
                x: x as i32,
                y: y as i32,
            }));
        }
        return;
    }
    if regs[REG_TEXTURE0_DIMENSIONS] != 0x01000100
        || z != 191. / 256.
        || (right - x).abs() != 256.
        || bottom - y != 256.
    {
        return;
    }
    let centre = (x + right) * 0.5;
    let side = if centre >= 240. {
        2
    } else if centre <= 160. {
        1
    } else {
        3
    };
    SPEAKERS.set(SPEAKERS.get() | side);
}

#[derive(Default)]
pub(super) struct Speakers {
    last: u8,
    last_lit: u8,
    paired: bool,
    demon: Option<Negotiator>,
    reply_left: Option<bool>,
}
impl Speakers {
    pub(super) fn sample(&mut self, view: &View, ram: &[u8]) -> bool {
        // IV redraws on alternate ticks. Latch the side while the same
        // answers are live so the pointer target cannot slide on a held pose.
        let now = SPEAKERS.take();
        let lit = LIT.take();
        let speaking = if now == 0 { self.last_lit } else { lit };
        self.last_lit = lit;
        let portrait = NEGOTIATOR.take();
        let demon = portrait.or(self.demon);
        self.demon = portrait;
        let previous = self.reply_left;
        let occupied = now | self.last;
        self.last = now;
        match view {
            View::Choice { battle: true, .. } => {
                if self.reply_left.is_none() {
                    self.reply_left = demon.and_then(|d| d.right_heavy(ram));
                }
            }
            View::Choice {
                battle: false,
                held: None,
                keys,
                ..
            } if !keys.iter().any(|a| a.1 == "Quest") => {
                if occupied != 0 && self.reply_left.is_none() {
                    self.paired = occupied == 3 && matches!(speaking, 1 | 2);
                    self.reply_left = Some(if self.paired {
                        speaking == 2
                    } else {
                        occupied == 2
                    });
                }
            }
            _ => {
                self.paired = false;
                self.reply_left = None;
            }
        }
        previous != self.reply_left
    }
}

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
        let mut below = 0;
        let left = self.speakers.reply_left == Some(true);
        let x = if left { LEFT } else { 1258 - BALANCE_WIDTH };
        let area = [x, 79, BALANCE_WIDTH, 100];
        self.enter_page(popup::Kind::Answers, area, |ui| {
            below = ui.balance_box(balance);
        });
        below
    }

    fn balance_box(&mut self, balance: &Balance) -> i32 {
        let x = if self.speakers.reply_left == Some(true) {
            LEFT
        } else {
            1258 - BALANCE_WIDTH
        };
        let (y, w) = (79, BALANCE_WIDTH);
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
    pub(super) fn facility(
        &mut self,
        rows: &[String],
        row: usize,
        balance: Option<&Balance>,
        help: &crate::game::ChoiceHelp,
        keys: &[Action],
    ) {
        const WIDTH: i32 = 448;
        const RIGHT: i32 = 1258;
        let x = RIGHT - WIDTH;
        let y = self.choice_balance(balance);
        let n = rows.len() as i32;
        // The facility can hide the price and change the length of the
        // explanation without moving any of the four answers or the key.
        let step = 54.min((490 - y - 128) / n);
        let labels = rows.iter().map(|s| vec![s.as_str()]).collect::<Vec<_>>();
        self.answer_rows(&labels, row, [x, y, WIDTH, step], false);
        let bottom = y + step * n + 6;
        // Its help comes with the cursor, and the key once all is there.
        let kind = popup::Kind::Answers;
        let coming = self.popups.opened(kind) < kind.full();
        if let crate::game::ChoiceHelp::Facility(lines) = help {
            if coming || lines.iter().any(|line| !line.is_empty()) {
                let area = [x - 4, bottom, WIDTH + 8, 76];
                self.enter_page(popup::Kind::Answers, area, |ui| {
                    ui.art.sprite(&mut ui.canvas, "common", 0, 0, area, 1.);
                    let top = if lines[1].is_empty() { 26 } else { 9 };
                    for (i, line) in lines.iter().enumerate() {
                        let line_top = bottom + top + i as i32 * 32;
                        ui.iv_text([x + 10, line_top, WIDTH - 20, 30], INK, line, 0.);
                    }
                });
            }
        }
        if !coming {
            self.actions_at(keys, RIGHT + 4, bottom + 80);
        }
    }

    pub(super) fn choice(
        &mut self,
        rows: &[String],
        row: usize,
        held: Option<&Balance>,
        battle: bool,
    ) {
        let reply_left = self.speakers.reply_left == Some(true);
        // A three-line question in a 3D scene can sit just below
        // the temporary hints, above the heads on the right. Paired
        // portraits, negotiation and price quotes use their own lanes.
        let plain_right = !battle && !reply_left && !self.speakers.paired && held.is_none();
        let high = plain_right && rows.len() == 3;
        let y = if high { 56 } else { self.choice_balance(held) };
        // The left edge of a long response shares the speaker name band.
        let available = (if reply_left { 450 } else { 491 }) - y;
        let mut step = (available / rows.len() as i32).min(if high { 50 } else { 56 });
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
        let mut w = (width + 92).clamp(
            min_width,
            if battle {
                409
            } else if reply_left {
                520
            } else {
                880
            },
        );
        let mut labels = rows
            .iter()
            .map(|label| {
                if battle || reply_left {
                    self.wrap(label, if battle { 30. } else { 34. }, w - 56)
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
        let x = if reply_left { LEFT } else { 1258 - w };
        // Wide file lists can reach the face in the middle of the terminal.
        // Fit the whole selection, including its raised lip, in the band
        // below the chin and above the dialogue tail. Never follow the row.
        let crosses_centre = x - 16 < 640 + 92;
        // Keep the passive face visible as well. Reserve the band above
        // the nameplate for short replies and grow longer lists upward.
        let y = if self.speakers.paired && !battle && held.is_none() {
            let nameplate = 360 + self.viewport[1] * (165 - 120) / 240;
            y.max(nameplate - 26 - step * rows.len() as i32)
        } else if plain_right && rows.len() == 4 && crosses_centre {
            step = 47;
            236
        } else {
            y
        };
        self.answer_rows(&labels, row, [x, y, w, step], battle);
    }
    pub(super) fn elevator(&mut self, floor: &str, rows: &[String], row: usize) {
        // Leave the projected Enter placard above the list and the
        // original question below it. Keep Cancel in the guest's order.
        let n = rows.len() as i32;
        let step = (350 / n).min(56);
        let y = (476 - n * step).min(244);
        let w = 352;
        let x = 1258 - w;
        let head = [x - 4, y - 48, w + 8, 48];
        self.enter_page(popup::Kind::Answers, head, |ui| {
            ui.rect(head, 0x050607, 249);
            ui.iv_text([x + 6, y - 41, w - 12, 29], PAPER, floor, 0.5);
        });
        let labels = rows.iter().map(|s| vec![s.as_str()]).collect::<Vec<_>>();
        self.answer_rows(&labels, row, [x, y, w, step], false);
    }
    pub(super) fn skill_answers(&mut self, rows: &[String], row: usize) {
        // The right side also holds the proposed skill, beginning at y=305.
        // Leave space for the raised cursor beside a right-facing portrait.
        let w = 200;
        let labels: Vec<_> = rows.iter().map(|s| self.wrap(s, 34., w - 56)).collect();
        let lines = labels.iter().map(Vec::len).max().unwrap_or(1) as i32;
        let step = (lines * 32 + 12).max(56);
        if step * rows.len() as i32 <= 210 {
            self.answer_rows(&labels, row, [1258 - w, 81, w, step], false);
        } else {
            self.choice(rows, row, None, false);
        }
    }
    pub(super) fn answer_rows(
        &mut self,
        labels: &[Vec<&str>],
        row: usize,
        [x, y, w, step]: Box2,
        battle: bool,
    ) {
        if battle {
            return self.answer_box(labels, row, [x, y, w, step], battle);
        }
        let h = step * labels.len() as i32;
        let area = [x - 20, y - 8, w + 28, h + 16];
        self.enter_page(popup::Kind::Answers, area, |ui| {
            ui.answer_box(labels, row, [x, y, w, step], battle)
        });
    }
    fn answer_box(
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
                self.rect(bounds, if battle { 0x030406 } else { 0 }, 255);
                let edge = if battle { LIME } else { destinations::GREEN };
                self.rect([x - extra, top, 3, step], edge, 255);
                let mid = top + step / 2;
                if battle {
                    for k in 0..12 {
                        self.rect([x + 18 - extra + k, mid - 12 + k, 1, 25 - 2 * k], LIME, 255);
                    }
                } else {
                    self.arrow(
                        [x + 18 - extra, mid - 12, 12, 24],
                        destinations::Motion::Sways,
                    );
                }
            }
            let line_h = step / label.len() as i32;
            for (j, line) in label.iter().enumerate() {
                self.align(
                    [x + 36, top + j as i32 * line_h, w - 42, line_h],
                    match selected {
                        true if battle => 0xbaff28,
                        true => destinations::GREEN,
                        false => 0x101014,
                    },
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
    fn the_speech_box_is_as_wide_with_a_shops_menu_and_pages() {
        use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
        let mut vs = zakuro_gpu::shader::ShaderUnit::new();
        vs.float_uniforms[0] = [0., -1. / 120., 0., 1.];
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        vs.float_uniforms[3] = [0., 0., 0., 1.];
        type Hook =
            fn(f32, &[u32], &zakuro_gpu::shader::ShaderUnit, &mut [[zakuro_gpu::shader::Vec4; 16]]);
        let run = |hook: Option<Hook>| {
            set_page(hook.map(|hook| (16. / 9., hook)));
            [
                (0x0200_0080, 245., [-190., -43., 189., 42.]),
                (0x0200_0080, 230., [362., 225., 397., 238.]),
                (0x0080_0200, 0., [84., 168., 92., 184.]),
                // The Macca box, which stays with its number.
                (0x0200_0080, 245., [260., 2., 310., 20.]),
            ]
            .map(|(sheet, depth, [x, y, r, b])| {
                let mut regs = [0; 256];
                regs[REG_TEXTURE0_DIMENSIONS] = sheet;
                let mut v = [[[0.; 4]; 16]; 4];
                v[0][0] = [x, y, depth / 256., 1.];
                v[3][0] = [r, b, depth / 256., 1.];
                upper_screen(16. / 9., &regs, &vs, &mut v);
                [v[0][0][0], v[3][0][0]]
            })
        };
        let talk = run(None);
        assert!((talk[2][0] - (200. - 116. * 15. / 16.)).abs() < 0.001);
        assert_eq!(talk[3], [260., 310.]);
        let hooks: [Hook; 5] = [
            observe_dialogue,
            crate::projection::outfit::<false>,
            crate::projection::profile::<false>,
            crate::projection::profile::<true>,
            crate::projection::lesson,
        ];
        for hook in hooks {
            // Where the Macca box goes is up to the page.
            assert_eq!(run(Some(hook))[..3], talk[..3]);
        }
        set_page(None);
    }

    #[test]
    fn the_speech_box_keeps_its_width_while_it_opens() {
        use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
        let mut regs = [0; 256];
        regs[REG_TEXTURE0_DIMENSIONS] = 0x0200_0080;
        let mut vs = zakuro_gpu::shader::ShaderUnit::new();
        vs.float_uniforms[0] = [0., -1. / 120., 0., 1.];
        vs.float_uniforms[3] = [0., 0., 0., 1.];
        set_page(None);
        for step in 1..=8 {
            vs.float_uniforms[1] = [-0.000625 * step as f32, 0., 0., 0.];
            let mut v = [[[0.; 4]; 16]; 4];
            v[0][0] = [-190., -43., 245. / 256., 1.];
            v[3][0] = [189., 42., 245. / 256., 1.];
            upper_screen(16. / 9., &regs, &vs, &mut v);
            assert!((v[0][0][0] + 190. * 15. / 16.).abs() < 0.001, "{step}");
            assert!((v[3][0][0] - 189. * 15. / 16.).abs() < 0.001, "{step}");
        }
    }

    #[test]
    fn caption_fit_stops_before_the_next_pages_text() {
        use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
        let mut vs = zakuro_gpu::shader::ShaderUnit::new();
        vs.float_uniforms[0] = [0., -1. / 120., 0., 1.];
        vs.float_uniforms[1] = [-0.005, 0., 0., 0.];
        vs.float_uniforms[3] = [0., 0., 0., 1.];
        let draw = |sheet, depth: f32, x, y, r, b| {
            let mut regs = [0; 256];
            regs[REG_TEXTURE0_DIMENSIONS] = sheet;
            let mut v = [[[0.; 4]; 16]; 4];
            v[0][0] = [x, y, depth / 256., 1.];
            v[3][0] = [r, b, depth / 256., 1.];
            upper_screen(21. / 9., &regs, &vs, &mut v);
            v[0][0][0]
        };
        let glyph = || draw(0x0080_0200, 0., 84., 0., 92., 16.);
        assert_eq!(glyph(), 84.);
        assert!((draw(0x0200_0080, 245., -190., -43., 189., 42.) + 190. * 5. / 7.).abs() < 0.001);
        assert!((glyph() - 60.).abs() < 0.001);
        // The stamp of a question comes between the box and its text.
        let stamp = draw(0x0200_0080, 230., 362., 225., 397., 238.);
        assert!((stamp - 362. * 5. / 7.).abs() < 0.001);
        assert!((glyph() - 60.).abs() < 0.001);
        // A button can stand in the middle of a line.
        let button = draw(0x0080_0040, 245., 83., 192., 95., 204.);
        assert!((button - 83. * 5. / 7.).abs() < 0.001);
        assert!((glyph() - 60.).abs() < 0.001);
        draw(0x0100_0100, 17., 0., 0., 10., 10.);
        assert_eq!(glyph(), 84.);
    }

    #[test]
    fn high_three_way_replies_and_hits_stay_above_the_guard() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        ui.choice(
            &["Yuriko".into(), "Ring".into(), "Walk away".into()],
            1,
            None,
            false,
        );
        let hit = |y: f32| ui.hit((1190. / 1280., y / 720.), false);
        assert_eq!(hit(53.), None);
        for i in 0..3 {
            assert_eq!(hit(65. + 50. * i as f32), Some(Intent::Choice(i)));
        }
        assert_eq!(hit(225.), None);
    }

    #[test]
    fn wide_four_way_list_keeps_the_chin_and_dialogue_tail_clear() {
        let rows = [
            "First",
            "Second",
            "The demon summoning program rumor.",
            "None",
        ]
        .map(String::from);
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            for row in [0, 2, 3, 0] {
                ui.hits.clear();
                ui.motion.advance(204, row, 1);
                ui.choice(&rows, row, None, false);
                let hit = |y: f32| ui.hit((960. / 1280., y / 720.), false);
                assert_eq!(hit(100.), None);
                assert_eq!(hit(225.), None);
                for i in 0..4 {
                    assert_eq!(hit(254. + i as f32 * 47.), Some(Intent::Choice(i)));
                }
                assert_eq!(hit(430.), None);
            }
            // Short answers confined to the side still use their old position.
            ui.hits.clear();
            ui.choice(&["A", "B", "C", "D"].map(String::from), 0, None, false);
            assert_eq!(
                ui.hit((1160. / 1280., 98. / 720.), false),
                Some(Intent::Choice(0))
            );
        }
    }
    #[test]
    fn facility_keeps_the_quest_key_below_the_help_and_clear_of_the_price() {
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            for row in [0, 1, 2, 3, 0] {
                let v = View::Choice {
                    opening: false,
                    battle: false,
                    elevator: None,
                    held: Some(Balance::OnScene),
                    keys: vec![Action(Pad::Y, "Quest")],
                    help: crate::game::ChoiceHelp::Facility([
                        "Pay Macca to heal the party".into(),
                        "and demons in stock.".into(),
                    ]),
                    rows: ["Heal", "Examine bulletin board", "Talk", "Deliver"]
                        .map(String::from)
                        .to_vec(),
                    row,
                };
                ui.update(&v, row as u64 + 1, None);
                let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
                assert_eq!(hit(1190., 117.), None);
                for i in 0..4 {
                    assert_eq!(hit(950., 155. + 54. * i as f32), Some(Intent::Choice(i)));
                }
                assert_eq!(hit(1190., 396.), None);
                assert_eq!(hit(1190., 461.), Some(Intent::Key(Pad::Y)));
                assert_eq!(hit(507., 200.), None);
            }
        }
    }

    #[test]
    fn restart_explanation_is_not_a_fourth_answer() {
        let mut ui = Ui::new(None, 1.6).unwrap();
        let hit = |ui: &Ui, x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
        for row in [0, 1, 2, 0] {
            let page = View::Choice {
                opening: false,
                battle: false,
                elevator: None,
                held: None,
                keys: vec![],
                rows: vec!["A".into(), "B".into(), "C".into()],
                help: crate::game::ChoiceHelp::Restart(["Line one".into(), "Line two".into()]),
                row,
            };
            ui.update(&page, 1, None);
            for i in 0..3 {
                assert_eq!(
                    hit(&ui, 520., 158. + 56. * i as f32),
                    Some(Intent::Choice(i))
                );
            }
            assert_eq!(hit(&ui, 520., 332.), None);
            assert_eq!(hit(&ui, 1150., 150.), None);
        }
        ui.update(&View::Hidden, 2, None);
        assert_eq!(hit(&ui, 520., 158.), None);
    }

    #[test]
    fn elevator_moves_the_click_regions_with_the_list_and_clears_them_on_exit() {
        for aspect in [1.6, 16. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let v = View::Choice {
                opening: false,
                battle: false,
                elevator: Some("Reverse Hills - B7F".into()),
                held: None,
                help: Default::default(),
                keys: vec![],
                rows: vec!["B8F".into(), "B9F".into(), "Cancel".into()],
                row: 0,
            };
            ui.update(&v, 1, None);
            let at = |ui: &Ui, y: f32| ui.hit((1100. / 1280., y / 720.), false);
            for y in [90., 150., 226., 243., 412.] {
                assert_eq!(at(&ui, y), None);
            }
            for (y, row) in [(244., 0), (299., 0), (300., 1), (355., 1), (411., 2)] {
                assert_eq!(at(&ui, y), Some(Intent::Choice(row)));
            }
            let mut input = zakuro_core::services::hid::InputState::default();
            crate::controls::Controls::default().apply(&v, &mut input, at(&ui, 325.));
            assert_eq!(input.buttons, Pad::DOWN);
            ui.update(&View::Hidden, 2, None);
            assert_eq!(at(&ui, 325.), None);
        }
    }

    #[test]
    fn replies_clear_the_portrait_and_release_the_old_hit_boxes() {
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            let v = View::Choice {
                opening: false,
                battle: false,
                elevator: None,
                held: None,
                help: Default::default(),
                keys: vec![Action(Pad::R, "Hide text"), Action(Pad::A, "OK")],
                rows: vec!["Use the Jirae Talisman".into(), "Walk away".into()],
                row: 0,
            };
            let mut vs = zakuro_gpu::shader::ShaderUnit::new();
            vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
            let mut regs = [0; 0x100];
            regs[zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS] = 0x01000100;
            let mut q = [[[0.; 4]; 16]; 4];
            q[0][0] = [160., 0., 191. / 256., 1.];
            q[3][0] = [416., 256., 191. / 256., 1.];
            let original = q;
            observe_dialogue(aspect, &regs, &vs, &mut q);
            assert_eq!(q, original);
            ui.speakers.sample(&View::Hidden, &[]);
            assert!(ui.speakers.sample(&v, &[]));
            assert!(!ui.speakers.sample(&v, &[]));
            q[0][0][0] = -16.;
            q[3][0][0] = 240.;
            observe_dialogue(aspect, &regs, &vs, &mut q);
            assert!(!ui.speakers.sample(&v, &[]));
            ui.update(&v, 1, None);
            let at = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
            for y in [90., 169.] {
                assert_eq!(at(1100., y), None);
            }
            for (y, row) in [(81., 0), (136., 0), (137., 1), (192., 1)] {
                assert_eq!(at(130., y), Some(Intent::Choice(row)));
            }
            let mut input = zakuro_core::services::hid::InputState::default();
            crate::controls::Controls::default().apply(&v, &mut input, at(130., 162.));
            assert_eq!(input.buttons, Pad::DOWN);
            assert!(ui.speakers.sample(&View::Hidden, &[]));
            observe_dialogue(aspect, &regs, &vs, &mut q);
            ui.speakers.sample(&v, &[]);
            assert_eq!(ui.speakers.reply_left, Some(false));
        }
    }

    #[test]
    fn paired_portraits_keep_replies_below_the_listener_until_the_list_closes() {
        use zakuro_gpu::registers::REG_TEXTURE0_DIMENSIONS;
        let mut vs = zakuro_gpu::shader::ShaderUnit::new();
        vs.float_uniforms[1] = [-2.8935142, 0., 0., 0.];
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE0_DIMENSIONS] = 0x02000200;
        let draw = |right_speaks: bool| {
            for (x, on) in [(-42.35, !right_speaks), (-15.44, right_speaks)] {
                let mut quad = [[[0.; 4]; 16]; 4];
                quad[0][0] = [x, 25., 300., 1.];
                quad[3][0] = [x + 50., -25., 300., 1.];
                quad[0][1] = if on {
                    [1.; 4]
                } else {
                    [0.498, 0.498, 0.498, 1.]
                };
                observe_dialogue(1.6, &regs, &vs, &mut quad);
            }
        };
        let view = View::Choice {
            opening: false,
            battle: false,
            held: None,
            elevator: None,
            help: Default::default(),
            keys: vec![Action(Pad::A, "OK")],
            row: 0,
            rows: vec!["First answer".into(), "Second answer".into()],
        };
        for aspect in [1.6, 16. / 9., 21. / 9.] {
            let mut ui = Ui::new(None, aspect).unwrap();
            for (right, live, old) in [(true, 150., 1120.), (false, 1120., 150.)] {
                draw(right);
                ui.speakers.sample(&View::Hidden, &[]);
                assert!(ui.speakers.sample(&view, &[]));
                draw(!right);
                assert!(!ui.speakers.sample(&view, &[]));
                ui.update(&view, 12, None);
                let hit = |x: f32, y: f32| ui.hit((x / 1280., y / 720.), false);
                assert_eq!(hit(live, 390.), Some(Intent::Choice(0)));
                assert_eq!(hit(live, 442.), Some(Intent::Choice(1)));
                assert_eq!(hit(old, 390.), None);
                assert_eq!(hit(live, 145.), None);
                assert_eq!(hit(old, 145.), None);
                assert_eq!(hit(live, 496.), None);
                ui.speakers.sample(&View::Hidden, &[]);
                ui.update(&View::Hidden, 13, None);
                assert_eq!(ui.hit((live / 1280., 390. / 720.), false), None);
            }
        }
    }

    #[test]
    fn negotiation_uses_the_opaque_pose_and_moves_every_hit_with_the_quote() {
        use zakuro_gpu::registers::{
            REG_TEXTURE0_ADDRESS, REG_TEXTURE0_DIMENSIONS, REG_TEXTURE0_FORMAT,
        };
        let mut regs = [0; 0x100];
        regs[REG_TEXTURE0_DIMENSIONS] = 0x02000200;
        regs[REG_TEXTURE0_FORMAT] = 13;
        regs[REG_TEXTURE0_ADDRESS] = zakuro_common::memory_map::FCRAM_PADDR / 8;
        let mut vs = zakuro_gpu::shader::ShaderUnit::new();
        vs.float_uniforms[1] = [-0.005, 0., 0., 1.];
        let mut quad = [[[0.; 4]; 16]; 4];
        quad[0][0] = [59., -1., 105. / 256., 1.];
        quad[3][0] = [571., 511., 105. / 256., 1.];
        let view = View::Choice {
            opening: false,
            battle: true,
            elevator: None,
            held: Some(Balance::Item {
                name: "Nerve Gas".into(),
                icon: None,
                count: 4,
            }),
            help: Default::default(),
            keys: vec![],
            rows: vec![
                "Comply".into(),
                "Refuse".into(),
                "Cheat".into(),
                "End talks".into(),
            ],
            row: 0,
        };
        let mut ram = vec![0; 512 * 512];
        // Same placement and texture size, with opaque tiles on opposite sides.
        for (col, current, old) in [(26, 220., 1100.), (7, 1100., 220.)] {
            ram.fill(0);
            for r in 3..13 {
                for c in col..col + 6 {
                    ram[(r * 64 + c) * 64] = 15;
                }
            }
            let mut ui = Ui::new(None, 1.6).unwrap();
            observe_dialogue(1.6, &regs, &vs, &mut quad);
            ui.speakers.sample(&View::Hidden, &ram);
            assert!(ui.speakers.sample(&view, &ram));
            ui.update(&view, 1, None);
            let hit = |x, y| ui.hit((x / 1280., y / 720.), false);
            assert_eq!(hit(current, 99.), None);
            for i in 0..4 {
                let y = 145. + i as f32 * 56.;
                assert_eq!(hit(current, y), Some(Intent::Choice(i)));
                assert_eq!(hit(old, y), None);
            }
            assert!(!ui.speakers.sample(&view, &[]));
            ui.speakers.sample(&View::Hidden, &[]);
            ui.update(&View::Hidden, 2, None);
            assert_eq!(ui.hit((current / 1280., 145. / 720.), false), None);
        }
    }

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
