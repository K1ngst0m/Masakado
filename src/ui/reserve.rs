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
#[derive(Default)]
pub(super) struct Reserve {
    delayed: [Vec<Card>; 4],
    visible: Vec<Card>,
    first_frame: Option<u64>,
    page: usize,
}

impl Reserve {
    pub(super) fn sample(&mut self, view: &View, m: &Memory, frame: u64) -> bool {
        let cards = if matches!(view, View::ResultNext) {
            read(m)
        } else {
            None
        };
        self.advance(cards, frame)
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
        let pages = next.len().div_ceil(COLUMNS).max(1);
        let page = (frame.saturating_sub(first) / 150) as usize % pages;
        let changed = next != self.visible || page != self.page;
        self.visible = next;
        self.page = page;
        changed
    }
}

impl Ui {
    pub(super) fn reserve_strip(&mut self) {
        // y=20..40 is clear to the left of Total. Loot can occupy both
        // columns, and a level-up message can fill the entire lower edge.
        let height = self.viewport[1];
        let y = (720 - height) / 2 + height / 8 - 26;
        let count = self.reserve.visible.len();
        if count == 0 {
            return;
        }
        let expanded = count > COLUMNS && self.hints.held;
        let start = if expanded {
            0
        } else {
            self.reserve.page * COLUMNS
        };
        let end = if expanded {
            count
        } else {
            count.min(start + COLUMNS)
        };
        if count > COLUMNS && !expanded {
            self.iv_name(
                [8, y + 15, 58, 22],
                0xffffff,
                &format!("{}/{}", self.reserve.page + 1, count.div_ceil(COLUMNS)),
                0.5,
            );
        }
        for i in start..end {
            let Card {
                species,
                level,
                raised,
                flash,
                fill,
                ko,
            } = self.reserve.visible[i];
            let x = (if count > COLUMNS { 70 } else { 16 }) + ((i - start) % COLUMNS) as i32 * 132;
            let y = y + ((i - start) / COLUMNS) as i32 * 54;
            self.rect([x, y, 128, 52], 0xd5d5d5, 249);
            self.rect([x + 2, y + 2, 124, 48], 0x212121, 255);
            self.art.eye(
                &mut self.canvas,
                species,
                [x + 3, y + 2, 62, 31],
                if ko { 0.28 } else { 1. },
            );
            if ko {
                self.art
                    .sprite(&mut self.canvas, "icon", 0, 5, [x + 1, y + 14, 22, 22], 1.);
            }
            if raised {
                self.rect([x + 66, y + 2, 60, 31], 0x79dc21, 255);
                self.art.sprite(
                    &mut self.canvas,
                    "levelupresult",
                    0,
                    99,
                    [x + 2, y - 5, 86, 23],
                    1.,
                );
            } else {
                self.art.sprite(
                    &mut self.canvas,
                    "partypanel",
                    0,
                    3,
                    [x + 67, y + 5, 26, 13],
                    1.,
                );
            }
            self.iv_number(
                [x + 89, y + 8, 34, 24],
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
            self.rect([x + 44, y + 36, 80, 12], 0, 255);
            self.rect([x + 46, y + 38, 76, 8], 0x6a6a6a, 255);
            let width = (i32::from(fill) * 76 + 22) / 44;
            for j in 0..width {
                let t = j * 255 / width;
                let color = ((255 - 136 * t / 255) << 16) | 0xff00 | (255 - 210 * t / 255);
                self.rect([x + 46 + j, y + 38, 1, 8], color as u32, 255);
            }
            if flash > 0 {
                self.rect([x + 2, y + 2, 124, 48], 0xebff72, flash * 3);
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
        assert_eq!(reserve.page, 0);
        assert!(reserve.advance(Some(vec![member; 6]), 157));
        assert_eq!(reserve.page, 1);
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
