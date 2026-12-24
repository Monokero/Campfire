//! Paint in logical pixels into a short-lived memory DC. Repaint on changes
//! only, so a stationary checklist does not compete with the game for frames.
use super::{Content, Frame, HEADER, Hit, Mode, ROW, WIDTH, px};
use crate::journal::Priority;
use std::ptr;
use windows_sys::{
    Win32::{
        Foundation::{COLORREF, RECT},
        Graphics::Gdi::*,
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{DI_NORMAL, DrawIconEx, LoadIconW},
    },
    w,
};

const fn rgb(hex: u32) -> COLORREF {
    hex.swap_bytes() >> 8
}
const PANEL: COLORREF = rgb(0x161a1f);
const BORDER: COLORREF = rgb(0x525054);
const AMBER: COLORREF = rgb(0xffb16e);
const PAPER: COLORREF = rgb(0xf4f0e8);
const MUTED: COLORREF = rgb(0xacb5bd);
const GREEN: COLORREF = rgb(0x8ddbb9);

struct Canvas {
    dc: HDC,
    dpi: i32,
}

impl Canvas {
    fn p(&self, n: i32) -> i32 {
        px(n, self.dpi)
    }
    fn rect(&self, left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT {
            left: self.p(left),
            top: self.p(top),
            right: self.p(right),
            bottom: self.p(bottom),
        }
    }
    fn fill(&self, r: RECT, color: COLORREF) {
        // SAFETY: DC belongs to this paint call. The brush is not selected.
        unsafe {
            let brush = CreateSolidBrush(color);
            FillRect(self.dc, &r, brush);
            DeleteObject(brush);
        }
    }
    fn rounded(&self, r: RECT, radius: i32, edge: COLORREF, fill: COLORREF) {
        // SAFETY: restore the original objects before deleting our resources.
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = CreatePen(PS_SOLID, self.p(1), edge);
            let prev = SelectObject(self.dc, brush);
            let old_pen = SelectObject(self.dc, pen);
            let diameter = self.p(radius * 2);
            RoundRect(
                self.dc, r.left, r.top, r.right, r.bottom, diameter, diameter,
            );
            SelectObject(self.dc, prev);
            SelectObject(self.dc, old_pen);
            DeleteObject(brush);
            DeleteObject(pen);
        }
    }
    fn label(
        &self,
        mut bounds: RECT,
        value: &str,
        color: COLORREF,
        size: i32,
        weight: i32,
        align: u32,
    ) {
        let chars = value.encode_utf16().collect::<Vec<_>>();
        // SAFETY: non-mutating DrawTextW reads only the indicated UTF-16 units.
        unsafe {
            let font = CreateFontW(
                -self.p(size),
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Microsoft YaHei UI"),
            );
            let prev = SelectObject(self.dc, font);
            SetTextColor(self.dc, color);
            DrawTextW(
                self.dc,
                chars.as_ptr(),
                chars.len() as i32,
                &mut bounds,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.dc, prev);
            DeleteObject(font);
        }
    }
    fn panel(&self, frame: Frame, content: &Content, folded: bool, hover: Option<Hit>, mode: Mode) {
        let bounds = RECT {
            right: frame.width,
            bottom: frame.height,
            ..Default::default()
        };
        self.fill(bounds, PANEL);
        self.rounded(bounds, 8, BORDER, PANEL);
        let left = match content {
            Content::Notice(line) => ((WIDTH - 26 - 12 * line.chars().count() as i32) / 2).max(8),
            Content::Checklist(_) => 8,
        };
        // SAFETY: LoadIconW returns a shared resource owned by this module.
        unsafe {
            let icon = LoadIconW(GetModuleHandleW(ptr::null()), 32512usize as _);
            DrawIconEx(
                self.dc,
                self.p(left),
                self.p(6),
                icon,
                self.p(20),
                self.p(20),
                0,
                ptr::null_mut(),
                DI_NORMAL,
            );
        }
        let map = match content {
            Content::Checklist(map) => map,
            Content::Notice(text) => {
                self.label(
                    self.rect(left + 25, 0, WIDTH - 4, HEADER),
                    text,
                    PAPER,
                    12,
                    500,
                    DT_LEFT,
                );
                return;
            }
        };
        self.label(
            self.rect(33, 0, 136, HEADER),
            &map.area,
            AMBER,
            // Synthetic bold in YaHei UI may add one pixel per CJK glyph.
            (100 / map.area.chars().count().max(1) as i32 - 1).clamp(10, 14),
            600,
            DT_LEFT,
        );
        let info = if map.save_error {
            "仅本局有效".into()
        } else if mode == Mode::Preview {
            "清单演示".into()
        } else if folded {
            format!("{} 项待办", map.rows.iter().filter(|r| !r.done).count())
        } else if !map.name.is_empty() {
            map.name.clone()
        } else {
            format!("档案 {}", map.profile)
        };
        self.label(
            self.rect(136, 0, WIDTH - 32, HEADER),
            &info,
            if map.save_error { AMBER } else { MUTED },
            11,
            400,
            DT_RIGHT,
        );
        let hot = hover == Some(Hit::Header);
        self.rounded(
            self.rect(WIDTH - 26, 6, WIDTH - 6, 26),
            5,
            rgb(0x414750),
            rgb(0x252a30),
        );
        self.label(
            self.rect(WIDTH - 26, 4, WIDTH - 6, 26),
            if folded { "+" } else { "−" },
            if hot { AMBER } else { PAPER },
            16,
            500,
            DT_CENTER,
        );
        if folded {
            return;
        }
        self.fill(self.rect(11, HEADER - 1, WIDTH - 11, HEADER), rgb(0x363a41));
        for (i, row) in map.rows.iter().enumerate() {
            let y = HEADER + i as i32 * ROW;
            let hovered = hover == Some(Hit::Row(i));
            let bg = if hovered { rgb(0x34302e) } else { PANEL };
            if hovered {
                self.rounded(self.rect(5, y + 1, WIDTH - 5, y + ROW - 1), 5, bg, bg);
            }
            self.rounded(
                self.rect(12, y + 6, 26, y + 20),
                3,
                if row.done {
                    GREEN
                } else {
                    match row.priority {
                        Priority::Permanent => rgb(0xffb06e),
                        Priority::Recommended => rgb(0x7dd6b9),
                        Priority::Optional => rgb(0x96bbdf),
                        Priority::Exploration => rgb(0xc9afec),
                    }
                },
                if row.done { GREEN } else { bg },
            );
            if row.done {
                self.label(
                    self.rect(11, y, 27, y + ROW),
                    "✓",
                    PANEL,
                    13,
                    700,
                    DT_CENTER,
                );
                self.label(
                    self.rect(WIDTH - 42, y, WIDTH - 12, y + ROW),
                    "撤销",
                    GREEN,
                    12,
                    400,
                    DT_RIGHT,
                );
            }
            let right = if row.done { WIDTH - 43 } else { WIDTH - 10 };
            // The undo affordance reduces the label budget by 33 pixels.
            // Reserve a full em per CJK character and half per ASCII glyph.
            let half_ems = row
                .label
                .chars()
                .map(|c| if c.is_ascii() { 1 } else { 2 })
                .sum::<i32>();
            let size = (2 * (right - 34) / half_ems.max(1)).clamp(10, 13);
            self.label(
                self.rect(34, y, right, y + ROW),
                &row.label,
                if row.done { MUTED } else { PAPER },
                size,
                400,
                DT_LEFT,
            );
        }
    }
}

pub(super) fn draw(
    dc: HDC,
    frame: Frame,
    map: &Content,
    folded: bool,
    hover: Option<Hit>,
    mode: Mode,
) {
    let fixture = mode == Mode::Hidden;
    if !fixture && dc.is_null() {
        return;
    }
    // SAFETY: temporary memory DC and bitmap are local to this UI thread.
    unsafe {
        // The offscreen test only needs display capabilities, never any screen pixels.
        let dc = if fixture {
            CreateICW(w!("DISPLAY"), ptr::null(), ptr::null(), ptr::null())
        } else {
            dc
        };
        if dc.is_null() {
            return;
        }
        let buffer = CreateCompatibleDC(dc);
        if buffer.is_null() {
            if fixture {
                DeleteDC(dc);
            }
            return;
        }
        let bitmap = CreateCompatibleBitmap(dc, frame.width, frame.height);
        if !bitmap.is_null() {
            let original = SelectObject(buffer, bitmap);
            SetBkMode(buffer, TRANSPARENT as i32);
            Canvas {
                dc: buffer,
                dpi: frame.dpi,
            }
            .panel(frame, map, folded, hover, mode);
            if !fixture {
                BitBlt(dc, 0, 0, frame.width, frame.height, buffer, 0, 0, SRCCOPY);
            }
            SelectObject(buffer, original);
            if fixture {
                save_fixture(dc, bitmap, frame);
            }
            DeleteObject(bitmap);
        }
        DeleteDC(buffer);
        if fixture {
            DeleteDC(dc);
        }
    }
}

// PrintWindow cannot inspect hidden layered windows. For the explicit isolated
// smoke test, save the exact same memory bitmap that normally goes to BitBlt.
fn save_fixture(dc: HDC, bitmap: HBITMAP, frame: Frame) {
    use std::{fs, io::Write};
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: 40,
            biWidth: frame.width,
            biHeight: frame.height,
            biPlanes: 1,
            biBitCount: 24,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let stride = (frame.width * 3 + 3) & !3;
    let total = 54 + stride * frame.height;
    let mut bmp = vec![0u8; total as usize];
    bmp[0..2].copy_from_slice(b"BM");
    for (offset, number) in [
        (2, total),
        (10, 54),
        (14, 40),
        (18, frame.width),
        (22, frame.height),
    ] {
        bmp[offset..offset + 4].copy_from_slice(&number.to_le_bytes());
    }
    bmp[26] = 1;
    bmp[28] = 24;
    // SAFETY: bitmap is deselected, buffer has DWORD-aligned 24-bit rows.
    let count = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            frame.height as u32,
            bmp[54..].as_mut_ptr().cast(),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    if count == frame.height {
        let dir = campfire_protocol::directory();
        let staging = dir.join("panel.tmp");
        if let Ok(mut f) = fs::File::create_new(&staging) {
            let saved = f.write_all(&bmp).is_ok();
            drop(f);
            if !saved || fs::rename(&staging, dir.join("panel.bmp")).is_err() {
                let _ = fs::remove_file(staging);
            }
        }
    }
}
