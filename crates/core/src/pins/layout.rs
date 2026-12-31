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
    pub fn overlaps(self, other: Self, gap: i32) -> bool {
        self.x < other.x + other.width + gap
            && self.x + self.width + gap > other.x
            && self.y < other.y + other.height + gap
            && self.y + self.height + gap > other.y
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
        let gap = px(8, dpi);
        let left = self.x + margin;
        let right = self.x + self.width - margin - width;
        let top = self.y + margin;
        let bottom = self.y + self.height - margin - height;
        if left > right || top > bottom {
            return None;
        }
        let x = match style.x {
            Some(p) => left + (right - left) * i32::from(p) / 100,
            None if style.side == Side::Right => right,
            None => left,
        };
        let desired = top + (bottom - top) * i32::from(style.y) / 100;
        // The nearest legal position is either the requested one or just
        // above/below an existing card. Never move a right pin across the game.
        let positions = std::iter::once(desired).chain(
            occupied
                .iter()
                .flat_map(|r| [r.y + r.height + gap, r.y - height - gap]),
        );
        positions
            .filter(|&y| (top..=bottom).contains(&y))
            .map(|y| Self {
                x,
                y,
                width,
                height,
            })
            .filter(|candidate| !occupied.iter().any(|other| candidate.overlaps(*other, gap)))
            .min_by_key(|r| (r.y - desired).abs())
    }
}

pub fn px(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}
