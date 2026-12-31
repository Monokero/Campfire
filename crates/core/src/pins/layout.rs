//! Physical pixels are derived on every display change. Both position axes
//! use percentages. Reserve the interactive checklist before placing cards.
use super::{Side, Style};
use windows_sys::Win32::Foundation::RECT;

#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl From<RECT> for Area {
    fn from(r: RECT) -> Self {
        Self {
            x: r.left,
            y: r.top,
            width: r.right - r.left,
            height: r.bottom - r.top,
        }
    }
}

impl Area {
    #[cfg(test)]
    pub fn overlaps(self, other: Self, gap: i32) -> bool {
        self.x < other.x + other.width + gap
            && self.x + self.width + gap > other.x
            && self.y < other.y + other.height + gap
            && self.y + self.height + gap > other.y
    }

    /// Free vertical slots on the chosen edge. At most one checklist and six
    /// pins, so no allocation or sorting is needed. The HUD reserves are a
    /// heuristic for game-only defaults, not detections from the user's screen.
    pub fn slots(
        self,
        width: i32,
        dpi: i32,
        style: Style,
        occupied: &[Self],
    ) -> impl Iterator<Item = Self> + '_ {
        let margin = px(12, dpi);
        let gap = px(8, dpi);
        let left = self.x + margin;
        let right = self.x + self.width - margin - width;
        let x = match style.x {
            Some(p) => left + (right - left) * i32::from(p) / 100,
            None if style.side == Side::Right => right,
            None => left,
        };
        let mut top = self.y + margin;
        let mut bottom = self.y + self.height - margin;
        if style.auto_game() {
            // PoE2's minimap occupies the upper right. Both edges can contain
            // resource globes or action slots near the bottom.
            if style.side == Side::Right {
                top = top.max(self.y + (self.height * 30 + 99) / 100);
            }
            bottom = bottom.min(self.y + self.height * 78 / 100);
        }

        let blockers = occupied
            .iter()
            .filter(move |r| x < r.x + r.width + gap && x + width + gap > r.x);
        std::iter::once(top)
            .chain(blockers.clone().map(move |r| r.y + r.height + gap))
            .filter(move |&y| width > 0 && left <= right && (top..bottom).contains(&y))
            .filter_map(move |y| {
                let end = blockers
                    .clone()
                    .filter(|r| r.y + r.height + gap > y)
                    .map(|r| r.y - gap)
                    .fold(bottom, i32::min);
                (end > y).then_some(Self {
                    x,
                    y,
                    width,
                    height: end - y,
                })
            })
    }

    pub fn place(
        self,
        width: i32,
        height: i32,
        dpi: i32,
        style: Style,
        occupied: &[Self],
    ) -> Option<Self> {
        let margin = px(12, dpi);
        // A normal game pin starts at 40% of the client height regardless of
        // its own height. Explicit/desktop anchors retain their travel-based
        // semantics, e.g. y=0 means the requested top edge.
        let desired = if style.auto_game() {
            self.y + self.height * i32::from(Style::GAME_Y) / 100
        } else {
            self.y + margin + (self.height - 2 * margin - height) * i32::from(style.y) / 100
        };
        self.slots(width, dpi, style, occupied)
            .filter(|slot| height > 0 && slot.height >= height)
            .map(|slot| Self {
                y: desired.clamp(slot.y, slot.y + slot.height - height),
                height,
                ..slot
            })
            // Prefer stacking below the newest pin when equally distant.
            .min_by_key(|r| ((r.y - desired).abs(), r.y < desired))
    }
}

pub fn px(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}
