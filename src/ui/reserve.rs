//! IV draws the stock NEXT gauges separately from the four battle portraits.
use super::*;
use crate::{
    game::ptr,
    pages::{byte, half},
};
use zakuro_core::memory::Memory;

#[derive(Clone, Copy, PartialEq, Debug)]
struct Card {
    species: u16,
    level: u8,
    raised: bool,
    flash: u8,
    fill: u16,
    ko: bool,
}

// The starting level stays frozen for the entire results screen. As NEXT
// wraps, IV counts the pending gains, then clears that count on the same
// tick it commits the new level to stock. Never add gains to the live level.
fn reward_level(base: u8, pending: u16, live: u8) -> (u8, bool) {
    let level = base.saturating_add(pending.min(255) as u8).max(live);
    (level, level > base)
}

fn reserves<'a>(stock: &'a [u8], party: &'a [u8]) -> impl Iterator<Item = u8> + 'a {
    stock
        .iter()
        .copied()
        .filter(move |slot| *slot < 24 && !party.contains(slot))
}

fn read(m: &Memory) -> Option<Vec<Card>> {
    let r = ptr(m, 0x44dc20)?;
    if !matches!(m.plain_read32(r + 0x352c)?, 2..=6) {
        return None;
    }
    let s = ptr(m, 0x43e2ac)?;
    let [a, b, c, capacity] = m.plain_read32(s + 0x9194)?.to_le_bytes();
    if !(1..=24).contains(&capacity) {
        return None;
    }
    let mut stock = [0xff; 24];
    for (i, slot) in stock.iter_mut().take(capacity as usize).enumerate() {
        *slot = byte(m, s + 0x917c + i as u32)?;
    }
    let mut cards = Vec::new();
    for slot in reserves(&stock, &[a, b, c]) {
        // Slot zero in these arrays belongs to Flynn. The other elements
        // follow the permanent stock IDs, even with holes in the party.
        let id = u32::from(slot) + 1;
        let demon = s + 0x604 * u32::from(slot);
        let species = half(m, demon + 0x162)?;
        let level = byte(m, r + 0xd530 + id)?;
        let fill = half(m, r + 0xd468 + id * 2)?;
        if species == 0 || level == 0 {
            continue;
        }
        // Active members use a longer gauge. Don't accidentally sample
        // those rows while the results controller is changing pages.
        if fill > 44 {
            continue;
        }
        let (level, raised) = reward_level(
            level,
            half(m, r + 0xd49a + id * 2)?,
            byte(m, demon + 0x164)?,
        );
        let flash = if raised && byte(m, r + 0xd4fe + id)? != 0 {
            30u16.saturating_sub(half(m, r + 0xd4cc + id * 2)?) as u8
        } else {
            0
        };
        cards.push(Card {
            species,
            level,
            raised,
            flash,
            fill,
            ko: half(m, demon + 0x160)? & 2 != 0,
        });
    }
    Some(cards)
}

const COLUMNS: usize = 5;
const INSPECT_COLUMNS: usize = 7;

// Measured on the original result scene. Title at 0..20, names from
// 40, Total from x=260. Only fusion leaves the loot paper unused.
fn band(height: i32, centre: i32) -> i32 {
    (720 - height) / 2 + height * centre / 240
}

struct Strip {
    start: usize,
    end: usize,
    pages: usize,
    header: i32,
    paper: i32,
}

impl Strip {
    fn new(height: i32, count: usize, cycle: usize, held: bool, fusion: bool) -> Self {
        let capacity = match (held, fusion) {
            (false, _) => COLUMNS,
            (true, false) => INSPECT_COLUMNS,
            (true, true) => 24,
        };
        let pages = count.div_ceil(capacity).max(1);
        let start = (cycle % pages) * capacity;
        Self {
            start,
            end: count.min(start + capacity),
            pages,
            header: band(height, 30),
            paper: band(height, 192),
        }
    }

    fn slot(&self, i: usize, fusion: bool) -> Box2 {
        let n = self.end - self.start;
        if fusion && i >= COLUMNS {
            // The second row and Next share the otherwise blank loot paper.
            let extra = n - COLUMNS;
            let cols = if extra > 7 { extra.div_ceil(2) } else { extra };
            let step = 132.min(968 / cols as i32);
            let j = i - COLUMNS;
            let y = if extra > 7 {
                self.paper - 55 + (j / cols) as i32 * 59
            } else {
                self.paper - 26
            };
            return [64 + (j % cols) as i32 * step, y, step - 4, 52];
        }
        let left = if self.pages > 1 || fusion && n > COLUMNS {
            64
        } else {
            10
        };
        let right = if fusion { 816 } else { 660 };
        let cols = if fusion { n.min(COLUMNS) } else { n };
        let step = 132.min((right - left) / cols as i32);
        [left + i as i32 * step, self.header - 26, step - 4, 52]
    }
}

#[derive(Default)]
pub(super) struct Reserve {
    delayed: [Vec<Card>; 4],
    visible: Vec<Card>,
    first_frame: Option<u64>,
    cycle: usize,
    fusion: bool,
}

impl Reserve {
    pub(super) fn sample(&mut self, view: &View, m: &Memory, frame: u64) -> bool {
        let cards = if matches!(view, View::ResultNext) {
            read(m)
        } else {
            None
        };
        let fusion = cards.is_some() && ptr(m, 0x43dd68).is_some();
        let changed = self.fusion != fusion;
        self.fusion = fusion;
        self.advance(cards, frame) || changed
    }

    // Only presentation is four display ticks behind. Drop the whole strip
    // immediately if Next no longer owns the results controller.
    fn advance(&mut self, cards: Option<Vec<Card>>, frame: u64) -> bool {
        let Some(cards) = cards else {
            let changed = !self.visible.is_empty();
            self.visible.clear();
            self.first_frame = None;
            return changed;
        };
        if self.first_frame.is_none() {
            self.delayed = std::array::from_fn(|_| cards.clone());
        }
        let first = *self.first_frame.get_or_insert(frame);
        let next = std::mem::replace(&mut self.delayed[frame as usize % 4], cards);
        let cycle = (frame.saturating_sub(first) / 150) as usize;
        let changed = next != self.visible || (next.len() > COLUMNS && cycle != self.cycle);
        self.visible = next;
        self.cycle = cycle;
        changed
    }
}

impl Ui {
    pub(super) fn result_hint(&self) -> (i32, i32) {
        let h = self.viewport[1];
        if self.reserve.fusion {
            (1210, band(h, 192) - 20)
        } else {
            (818, band(h, 30) - 20)
        }
    }

    pub(super) fn reserve_strip(&mut self) {
        let fusion = self.reserve.fusion;
        let strip = Strip::new(
            self.viewport[1],
            self.reserve.visible.len(),
            self.reserve.cycle,
            self.hints.held,
            fusion,
        );
        if strip.pages > 1 {
            self.iv_name(
                [6, strip.header - 11, 54, 22],
                0xffffff,
                &format!("{}/{}", self.reserve.cycle % strip.pages + 1, strip.pages),
                0.5,
            );
        }
        for i in strip.start..strip.end {
            let Card {
                species,
                level,
                raised,
                flash,
                fill,
                ko,
            } = self.reserve.visible[i];
            let [x, y, w, _] = strip.slot(i - strip.start, fusion);
            let eye = (w - 40).min(62) & !1;
            let compact = w < 120;
            self.rect([x, y, w, 52], 0xd5d5d5, 249);
            self.rect([x + 2, y + 2, w - 4, 48], 0x212121, 255);
            self.art.eye(
                &mut self.canvas,
                species,
                [x + 3, y + 2 + (31 - eye / 2) / 2, eye, eye / 2],
                if ko { 0.28 } else { 1. },
            );
            if ko {
                self.art
                    .sprite(&mut self.canvas, "icon", 0, 5, [x + 1, y + 14, 22, 22], 1.);
            }
            if raised {
                self.rect([x + 4 + eye, y + 2, w - eye - 6, 31], 0x79dc21, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "levelupresult",
                    0,
                    99,
                    [x + 2, y - 4, 86.min(w - 4), if compact { 17 } else { 23 }],
                    1.,
                );
            } else {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    3,
                    if compact {
                        [x + w - 34, y + 3, 22, 11]
                    } else {
                        [x + eye + 5, y + 5, 26, 13]
                    },
                    1.,
                );
            }
            self.iv_number(
                [
                    x + w - 37,
                    y + if compact { 14 } else { 8 },
                    33,
                    if compact { 19 } else { 24 },
                ],
                if raised { 0 } else { 0xffffff },
                &level.to_string(),
                1.,
            );
            self.art.sprite(
                &mut self.canvas,
                "levelupresult",
                0,
                92,
                [x + 3, y + 35, 40, 14],
                1.,
            );
            self.rect([x + 44, y + 36, w - 48, 12], 0, 255);
            self.rect([x + 46, y + 38, w - 52, 8], 0x6a6a6a, 255);
            let width = (i32::from(fill) * (w - 52) + 22) / 44;
            for j in 0..width {
                let t = j * 255 / width;
                let color = ((255 - 136 * t / 255) << 16) | 0xff00 | (255 - 210 * t / 255);
                self.rect([x + 46 + j, y + 38, 1, 8], color as u32, 255);
            }
            if flash > 0 {
                self.rect([x + 2, y + 2, w - 4, 48], 0xebff72, flash * 3);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserve_level_survives_the_gauge_wrap_and_commit() {
        assert_eq!(reward_level(16, 0, 16), (16, false));
        assert_eq!(reward_level(15, 1, 15), (16, true));
        assert_eq!(reward_level(15, 0, 16), (16, true));
        assert_eq!(reward_level(15, 2, 17), (17, true));
    }

    #[test]
    fn reserve_progress_obeys_display_delay_and_resets_between_rewards() {
        let mut reserve = Reserve::default();
        let member = Card {
            species: 249,
            level: 11,
            raised: false,
            flash: 0,
            fill: 16,
            ko: false,
        };
        assert!(reserve.advance(Some(vec![member]), 0));
        let new = Card { fill: 22, ..member };
        for frame in 1..=5 {
            assert_eq!(reserve.advance(Some(vec![new]), frame), frame == 5);
        }
        assert_eq!(reserve.visible, [new]);
        assert!(reserve.advance(None, 6));
        assert!(reserve.visible.is_empty());
        assert!(reserve.advance(Some(vec![member; 6]), 7));
        assert_eq!(reserve.cycle, 0);
        assert!(reserve.advance(Some(vec![member; 6]), 157));
        assert_eq!(reserve.cycle, 1);
    }

    #[test]
    fn held_and_cycling_reserves_leave_total_names_loot_and_next_clear() {
        for height in [720, 800] {
            for count in 0..=24 {
                for fusion in [false, true] {
                    for held in [true, false] {
                        let mut seen = vec![];
                        for page in 0..Strip::new(height, count, 0, held, fusion).pages {
                            let strip = Strip::new(height, count, page, held, fusion);
                            let mut bounds: Vec<Box2> = Vec::new();
                            for i in strip.start..strip.end {
                                let b = strip.slot(i - strip.start, fusion);
                                let [x, y, w, h] = b;
                                assert!(w >= 80);
                                if y < 240 {
                                    assert!(y - 4 >= band(height, 20) && y + h <= band(height, 40));
                                    assert!(x + w <= if fusion { 816 } else { 660 });
                                } else {
                                    assert!(fusion && x + w <= 1040);
                                    assert!(
                                        y - 4 >= band(height, 166) && y + h <= band(height, 217)
                                    );
                                }
                                for &[l, t, r, d] in &bounds {
                                    assert!(x >= l + r || y - 4 >= t + d);
                                }
                                bounds.push(b);
                                seen.push(i);
                            }
                        }
                        assert_eq!(seen, (0..count).collect::<Vec<_>>());
                    }
                }
            }
        }
    }

    #[test]
    fn result_control_and_hit_leave_the_reward_strip_together() {
        for fusion in [false, true] {
            let mut ui = Ui::new(None, 1.6).unwrap();
            ui.reserve.fusion = fusion;
            let v = View::ResultNext;
            let (r, y) = ui.result_hint();
            let point = ((r as f32 - 8.) / 1280., (y as f32 + 18.) / 720.);
            for (i, held) in [false, true, false].into_iter().enumerate() {
                ui.inspect(i as u64, &v, held, Pad::empty());
                ui.update(&v, i as u64, None);
                assert_eq!(ui.hit(point, true), held.then_some(Intent::Key(Pad::A)));
                assert_eq!(ui.hit((861. / 1280., 22. / 720.), true), None);
            }
        }
    }

    #[test]
    fn keep_reserve_ids_even_when_a_front_slot_is_empty() {
        assert_eq!(
            reserves(&[0, 1, 2, 3, 255], &[0, 1, 255]).collect::<Vec<_>>(),
            [2, 3]
        );
        assert_eq!(
            reserves(&[0, 1, 2, 3, 255], &[3, 1, 2]).collect::<Vec<_>>(),
            [0]
        );
        assert_eq!(
            reserves(&[3, 1, 0, 2, 255], &[0, 1, 255]).collect::<Vec<_>>(),
            [3, 2]
        );
    }
}
