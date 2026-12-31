//! Paint only on content, scale or display changes. The surface is our own
//! top-down, premultiplied DIB. Never copy from a physical display.
use super::{
    Style,
    layout::{Area, px},
    store::{Content, Image},
};
use std::{mem::size_of, ptr};
use windows_sys::{
    Win32::{
        Foundation::{POINT, RECT, SIZE},
        Graphics::Gdi::*,
    },
    w,
};

const fn rgb(hex: u32) -> u32 {
    hex.swap_bytes() >> 8
}

fn info(width: i32, height: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    }
}

pub struct Surface {
    pub dc: HDC,
    pub width: i32,
    pub height: i32,
    pub shortened: bool,
    bitmap: HBITMAP,
    font: HFONT,
    bits: *mut u8,
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: the private memory DC owns both selections. Deleting it first
        // deselects them. The DIB pointer no longer escapes this scope.
        unsafe {
            DeleteDC(self.dc);
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.bitmap.is_null() {
                DeleteObject(self.bitmap);
            }
        }
    }
}

/// Measure the natural shape before painting. A screenshot may be reduced
/// proportionally to the largest free slot, never cropped into a short strip.
/// This key keeps the rendered DIB stable while only its position changes.
#[derive(Clone, Copy, Eq, PartialEq)]
pub(super) struct Dimensions {
    width: i32,
    height: i32,
    dpi: i32,
}

impl Dimensions {
    pub fn measure(
        content: &Content,
        bounds: Area,
        dpi: i32,
        style: Style,
        reserved: &[Area],
    ) -> Self {
        let effective = (dpi * i32::from(style.scale) + 50) / 100;
        let mut width = (bounds.width * 42 / 100).min(px(320, effective));
        let mut height = (bounds.height * 45 / 100).min(px(300, effective));
        if let Content::Image(image) = content {
            let border = px(4, effective) * 2;
            let fit = |width: i32, height: i32| {
                let factor = ((width - border) as f64 / image.width as f64)
                    .min((height - border) as f64 / image.height as f64);
                let size = |n| ((n as f64 * factor).round() as i32).max(1) + border;
                (size(image.width), size(image.height))
            };
            (width, height) = fit(width, height);
            if style.auto_game() && !reserved.is_empty() {
                let available = bounds
                    .slots(width, dpi, style, reserved)
                    .map(|slot| slot.height)
                    .max()
                    .unwrap_or(0);
                // Below half the chosen size it is more useful to suggest a
                // side change in the manager than to silently lose legibility.
                if available < height && available > border && available * 2 >= height {
                    (width, height) = fit(width, available);
                }
            }
        }
        Self {
            width,
            height,
            dpi: effective,
        }
    }
}

impl Surface {
    pub fn draw(content: &Content, key: Dimensions) -> Option<Self> {
        // SAFETY: a null argument creates a memory DC, not a screen DC.
        let dc = unsafe { CreateCompatibleDC(ptr::null_mut()) };
        if dc.is_null() {
            return None;
        }
        let mut out = Self {
            dc,
            bitmap: ptr::null_mut(),
            font: ptr::null_mut(),
            bits: ptr::null_mut(),
            width: 0,
            height: 0,
            shortened: false,
        };
        let Dimensions {
            width,
            height,
            dpi: effective,
        } = key;
        if matches!(content, Content::Text(_))
            && (width < px(104, effective) || height < px(54, effective))
        {
            return None;
        }
        match content {
            Content::Text(value) => out.text(value, width, height, effective)?,
            Content::Image(image) => out.image(image, width, height, effective)?,
        };
        out.finish(px(10, effective));
        Some(out)
    }

    fn allocate(&mut self, width: i32, height: i32) -> Option<()> {
        if !(1..=2304).contains(&width) || !(1..=2304).contains(&height) {
            return None;
        }
        self.width = width;
        self.height = height;
        let mut data = ptr::null_mut();
        // SAFETY: uncompressed 32bpp, bounded dimensions, no file mapping.
        unsafe {
            self.bitmap = CreateDIBSection(
                self.dc,
                &info(width, height),
                DIB_RGB_COLORS,
                &mut data,
                ptr::null_mut(),
                0,
            );
            if self.bitmap.is_null()
                || data.is_null()
                || SelectObject(self.dc, self.bitmap).is_null()
            {
                return None;
            }
            self.bits = data.cast();
            let brush = CreateSolidBrush(rgb(0x161a1f));
            let bounds = RECT {
                left: 0,
                top: 0,
                right: width,
                bottom: height,
            };
            let filled = FillRect(self.dc, &bounds, brush);
            DeleteObject(brush);
            if filled == 0 {
                return None;
            }
        }
        Some(())
    }

    fn text(&mut self, value: &str, width: i32, height: i32, dpi: i32) -> Option<()> {
        let left = px(25, dpi);
        let right = px(14, dpi);
        let top = px(10, dpi);
        let max_width = width - left - right;
        let mut metrics = TEXTMETRICW::default();
        // SAFETY: only this memory DC and a stack-owned metrics buffer.
        unsafe {
            self.font = CreateFontW(
                -px(16, dpi),
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                ANTIALIASED_QUALITY as u32,
                0,
                w!("Microsoft YaHei UI"),
            );
            if self.font.is_null()
                || SelectObject(self.dc, self.font).is_null()
                || GetTextMetricsW(self.dc, &mut metrics) == 0
            {
                return None;
            }
        }
        let lead = px(3, dpi);
        let line_height = metrics.tmHeight + lead;
        let max_lines = ((height - top * 2 + lead) / line_height).clamp(1, 12) as usize;
        let (mut lines, shortened) = wrap(self.dc, value, max_width, max_lines)?;
        self.shortened = shortened;
        if shortened {
            if lines.len() > 1 {
                *lines.last_mut()? = "… 全文见图文贴屏".encode_utf16().collect();
            } else {
                lines.last_mut()?.push('…' as u16);
            }
        }
        let mut longest = px(90, dpi);
        for line in &lines {
            let mut size = SIZE::default();
            // SAFETY: only the slice length is read. No terminating NUL needed.
            if !line.is_empty()
                && unsafe {
                    GetTextExtentPoint32W(self.dc, line.as_ptr(), line.len() as i32, &mut size)
                } == 0
            {
                return None;
            }
            longest = longest.max(size.cx + px(2, dpi));
        }
        self.allocate(
            (left + longest + right).min(width),
            top * 2 + lines.len() as i32 * line_height - lead,
        )?;
        // SAFETY: GDI operations are clipped to our DIB. No DT_MODIFYSTRING.
        unsafe {
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, rgb(0xfff8ec));
            let brush = CreateSolidBrush(rgb(0xffb06e));
            let old = SelectObject(self.dc, brush);
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            let y = top + metrics.tmHeight / 2;
            Ellipse(
                self.dc,
                px(10, dpi),
                y - px(3, dpi),
                px(17, dpi),
                y + px(4, dpi),
            );
            SelectObject(self.dc, old);
            SelectObject(self.dc, pen);
            DeleteObject(brush);
            for (i, line) in lines.iter().enumerate() {
                if line.is_empty() {
                    continue;
                }
                if shortened && i + 1 == lines.len() && i > 0 {
                    SetTextColor(self.dc, rgb(0xffcf9a));
                }
                let y = top + i as i32 * line_height;
                let mut rect = RECT {
                    left,
                    top: y,
                    right: self.width - right,
                    bottom: y + metrics.tmHeight,
                };
                DrawTextW(
                    self.dc,
                    line.as_ptr(),
                    line.len() as i32,
                    &mut rect,
                    DT_NOPREFIX | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }
        }
        Some(())
    }

    fn image(&mut self, image: &Image, width: i32, height: i32, dpi: i32) -> Option<()> {
        let pad = px(4, dpi);
        let w = image.width as i32;
        let h = image.height as i32;
        let tw = width - 2 * pad;
        let th = height - 2 * pad;
        self.allocate(width, height)?;
        // SAFETY: the validated byte count is exactly w * h * 4, top-down.
        unsafe {
            SetStretchBltMode(self.dc, HALFTONE);
            SetBrushOrgEx(self.dc, 0, 0, ptr::null_mut::<POINT>());
            let copied = StretchDIBits(
                self.dc,
                pad,
                pad,
                tw,
                th,
                0,
                0,
                w,
                h,
                image.bgra.as_ptr().cast(),
                &info(w, h),
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            if copied == 0 || copied == GDI_ERROR {
                return None;
            }
        }
        Some(())
    }

    fn finish(&mut self, radius: i32) {
        // SAFETY: GDI has finished with the 32-bit DIB. The temporary slice is
        // unique to this thread and gone before handing the HDC to Windows.
        let data = unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, (self.width * self.height * 4) as usize)
        };
        let r = radius.min(self.width / 2).min(self.height / 2);
        for (i, pixel) in data.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = i as i32 % self.width;
            let y = i as i32 / self.width;
            let dx = x.min(self.width - 1 - x);
            let dy = y.min(self.height - 1 - y);
            let mut alpha = 255;
            let mut edge = dx == 0 || dy == 0;
            if dx < r && dy < r {
                let dist = ((r - dx) as f32 - 0.5).hypot((r - dy) as f32 - 0.5);
                alpha = ((r as f32 + 0.5 - dist).clamp(0., 1.) * 255.) as u8;
                edge = dist > (r - 1) as f32;
            }
            if edge {
                pixel[..3].copy_from_slice(&[80, 77, 74]);
            }
            if alpha < 255 {
                for v in &mut pixel[..3] {
                    *v = (u16::from(*v) * u16::from(alpha) / 255) as u8;
                }
            }
            pixel[3] = alpha;
        }
    }

    #[cfg(test)]
    pub fn pixels(&self) -> &[u8] {
        // SAFETY: test reads this surface after finish(), while the DIB is alive.
        unsafe { std::slice::from_raw_parts(self.bits, (self.width * self.height * 4) as usize) }
    }
}

/// Keep explicit line breaks. The GDI fit count is in UTF-16 units. Never cut
/// a surrogate pair, even if one token is wider than a line.
fn wrap(dc: HDC, value: &str, width: i32, limit: usize) -> Option<(Vec<Vec<u16>>, bool)> {
    let mut lines = Vec::new();
    for paragraph in value.split('\n') {
        let units: Vec<u16> = paragraph.encode_utf16().collect();
        let mut rest = units.as_slice();
        loop {
            if lines.len() == limit {
                return Some((lines, true));
            }
            if rest.is_empty() {
                lines.push(Vec::new());
                break;
            }
            let mut fit = 0;
            let mut size = SIZE::default();
            // SAFETY: no per-character distance array is requested. All units
            // belong to a live buffer and are bounded by the pin text limit.
            if unsafe {
                GetTextExtentExPointW(
                    dc,
                    rest.as_ptr(),
                    rest.len() as i32,
                    width,
                    &mut fit,
                    ptr::null_mut(),
                    &mut size,
                )
            } == 0
            {
                return None;
            }
            let mut n = (fit as usize).clamp(1, rest.len());
            if n < rest.len() {
                if (0xdc00..=0xdfff).contains(&rest[n]) {
                    n = if n == 1 { 2 } else { n - 1 };
                } else if rest[n] < 128
                    && rest[n - 1] < 128
                    && let Some(space) = rest[..n].iter().rposition(|&v| v == 32)
                    && space > n / 2
                {
                    n = space + 1;
                }
            }
            lines.push(rest[..n].to_vec());
            rest = &rest[n..];
            if rest.is_empty() {
                break;
            }
        }
    }
    Some((lines, false))
}
