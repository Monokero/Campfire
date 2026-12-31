//! Real hidden layered windows, synthetic content only. Optional evidence
//! records our own DIB bytes and geometry; never reads a user display.
use super::*;
use crate::pins::{
    Operation, Payload, Pins, Reply, Side, Style,
    store::{Content, Image},
    tests::{CLASS, SCOPE, add},
};
use windows_sys::Win32::{Foundation::RECT, UI::Input::KeyboardAndMouse::GetActiveWindow};

impl Pins {
    // The isolated speech replay drives a real hidden panel, never the desktop.
    // Inspect and export only our synthetic test items, using the real renderer.
    pub(crate) fn replay_frame(&self, capture: bool) -> Vec<(Side, String)> {
        self.replay_capture(capture.then_some(""))
    }

    pub(crate) fn replay_capture(&self, capture: Option<&str>) -> Vec<(Side, String)> {
        let mut store = self.shared.store.lock().unwrap();
        let mut deck = Deck::default();
        let area = Area {
            x: 0,
            y: 0,
            width: 1366,
            height: 768,
        };
        let checklist = Area {
            x: 18,
            y: 167,
            width: 224,
            height: 88,
        };
        deck.draw(&mut store, Some(area), Some(checklist), true);
        let mut occupied = vec![checklist];
        for window in deck.0.values() {
            let (place, _) = window.shown.unwrap();
            assert!(occupied.iter().all(|p| !place.overlaps(*p, 8)));
            occupied.push(place);
            // SAFETY: send only to isolated HWNDs owned by this thread.
            unsafe {
                assert_eq!(IsWindowVisible(window.hwnd), 0);
                assert_eq!(
                    SendMessageW(window.hwnd, WM_NCHITTEST, 0, 0),
                    HTTRANSPARENT as isize
                );
                assert_eq!(
                    SendMessageW(window.hwnd, WM_MOUSEACTIVATE, 0, 0),
                    MA_NOACTIVATE as isize
                );
            }
        }
        if let Some(label) = capture {
            export(&deck, checklist, area, label)
        }
        store
            .items
            .iter()
            .chain(store.notice.iter())
            .chain(store.tactic.iter())
            .filter(|p| deck.0.contains_key(&p.id))
            .map(|p| {
                let Content::Text(text) = &p.content else {
                    panic!("expected a text pin")
                };
                (p.style.side, text.clone())
            })
            .collect()
    }
}

fn fixture() -> Image {
    // A small original route diagram to verify aspect ratio and red/blue order.
    let stops = [(52., 176.), (184., 106.), (302., 170.), (468., 65.)];
    let mut rgba = Vec::new();
    for y in 0..246 {
        for x in 0..540 {
            let a = x as f32;
            let b = y as f32;
            let mut color = if x % 42 <= 1 || y % 42 <= 1 {
                [43, 61, 74, 255]
            } else {
                [31, 44, 56, 255]
            };
            for pair in stops.windows(2) {
                let [(u, v), (w, h)] = pair else { continue };
                if a >= *u && a < *w && (b - v - (h - v) * (a - u) / (w - u)).abs() < 3.5 {
                    color = [134, 174, 174, 255];
                }
            }
            for (i, (cx, cy)) in stops.iter().enumerate() {
                let r = (a - cx).hypot(b - cy);
                if r < 19. {
                    color = if i == 3 {
                        [255, 169, 98, 255]
                    } else {
                        [122, 220, 185, 255]
                    };
                    if (8.0..15.0).contains(&r) {
                        color = [31, 44, 56, 255];
                    }
                }
            }
            rgba.extend(color);
        }
    }
    Image::from_rgba(540, 246, rgba).unwrap()
}

fn export(deck: &Deck, checklist: Area, bounds: Area, label: &str) {
    let Some(path) = std::env::var_os("CAMPFIRE_PIN_EVIDENCE") else {
        return;
    };
    let dir = std::path::PathBuf::from(path).join(label);
    std::fs::create_dir_all(&dir).unwrap();
    let mut positions = Vec::new();
    let describe = |a: Area| [a.x, a.y, a.width, a.height];
    for (id, window) in &deck.0 {
        let (area, alpha) = window.shown.unwrap();
        let image = &window.surface.as_ref().unwrap().1;
        let file = format!("pin-{id}.bgra");
        std::fs::write(dir.join(&file), image.pixels()).unwrap();
        positions.push(serde_json::json!({"rect":describe(area),"alpha":alpha,"file":file}));
    }
    let data = serde_json::json!({
        "cards":positions, "reserved":describe(checklist),
        "width":bounds.width, "height":bounds.height
    });
    std::fs::write(
        dir.join("hidden-native.json"),
        serde_json::to_vec(&data).unwrap(),
    )
    .unwrap();
}

#[test]
fn real_hwnds_always_transparent_nonactivating_and_released_on_scope_loss() {
    let _lock = CLASS.lock().unwrap();
    let _class = Registration::new().unwrap();
    let mut deck = Deck::default();
    let mut store = Store::default();
    store.sync(SCOPE);
    let right = Style::default();
    let left = Style {
        side: Side::Left,
        ..right
    };
    let now = Instant::now();
    let image = fixture();
    let stage = Operation::Stage {
        width: image.width,
        height: image.height,
    };
    let (Reply::Staged { image }, _) = store.apply(SCOPE, stage, None, Some(image), now).unwrap()
    else {
        panic!()
    };
    for op in [
        add("回城记得换下备用戒指", left),
        Operation::Show {
            payload: Payload::Image { image },
            style: right,
        },
        add("下一件装备优先找\n① 闪电抗性　② 生命\n③ 攻击速度", right),
    ] {
        store.apply(SCOPE, op, None, None, now).unwrap();
    }
    let area = Area {
        x: 0,
        y: 0,
        width: 1366,
        height: 768,
    };
    let checklist = Area {
        x: 18,
        y: 167,
        width: 224,
        height: 88,
    };
    // SAFETY: only inspect windows belonging to this isolated test thread.
    let before = unsafe { GetActiveWindow() };
    deck.draw(&mut store, Some(area), Some(checklist), true);
    assert_eq!(deck.0.len(), 3);
    let mut taken = vec![checklist];
    for win in deck.0.values() {
        let (place, alpha) = win.shown.unwrap();
        assert!((1..255).contains(&alpha));
        assert!(taken.iter().all(|p| !place.overlaps(*p, 8)));
        taken.push(place);
        // SAFETY: direct messages to the three test windows only. Never
        // synthesize pointer events, move the cursor or acquire focus.
        unsafe {
            assert_eq!(
                GetWindowLongW(win.hwnd, GWL_EXSTYLE) as u32 & EX_STYLE,
                EX_STYLE
            );
            assert_eq!(
                SendMessageW(win.hwnd, WM_NCHITTEST, 0, 0),
                HTTRANSPARENT as isize
            );
            assert_eq!(
                SendMessageW(win.hwnd, WM_MOUSEACTIVATE, 0, 0),
                MA_NOACTIVATE as isize
            );
            assert_eq!(IsWindowVisible(win.hwnd), 0);
            let mut r = RECT::default();
            assert_ne!(GetWindowRect(win.hwnd, &mut r), 0);
            assert_eq!(Area::from(r), place);
            assert_eq!(GetActiveWindow(), before);
        }
    }
    store.hint(SCOPE, "请重新复制装备", now).unwrap();
    deck.draw(&mut store, Some(area), Some(checklist), true);
    assert_eq!(deck.0.len(), 4);
    export(&deck, checklist, area, "");
    deck.draw(&mut store, None, None, true);
    assert!(store.notice.is_none());
    assert!(deck.0.is_empty());
    assert!(
        store
            .items
            .iter()
            .all(|p| p.visibility == Visibility::Waiting)
    );
    deck.draw(&mut store, Some(area), None, true);
    assert_eq!(deck.0.len(), 3);
    let handles = deck.0.values().map(|win| win.hwnd).collect::<Vec<_>>();
    store.sync("2:8:999");
    deck.draw(&mut store, Some(area), None, true);
    assert!(deck.0.is_empty());
    // SAFETY: IsWindow only tests whether these previously owned IDs remain.
    assert!(handles.into_iter().all(|h| unsafe { IsWindow(h) } == 0));
}

#[test]
fn long_and_unicode_content_fits_even_when_dpi_changes() {
    let text = crate::pins::store::Content::Text("极长内容与符号&②😌 ABCDEFGHIJKLMN\n".repeat(40));
    for dpi in [96, 120, 144, 168, 192] {
        let area = Area {
            x: -2560,
            y: -360,
            width: 2560,
            height: 1440,
        };
        for scale in [70, 100, 160] {
            let key = Dimensions::measure(
                &text,
                area,
                dpi,
                Style {
                    scale,
                    ..Style::default()
                },
                &[],
            );
            let surface = Surface::draw(&text, key).unwrap();
            assert!(surface.shortened);
            assert!(surface.width <= area.width * 42 / 100);
            assert!(surface.height <= area.height * 45 / 100);
            assert_eq!(&surface.pixels()[..4], &[0, 0, 0, 0]);
        }
    }
}

#[test]
fn right_side_voice_feedback_reserves_the_game_hud_across_client_sizes() {
    let _lock = CLASS.lock().unwrap();
    let _class = Registration::new().unwrap();
    let mut deck = Deck::default();
    let mut store = Store::default();
    store.sync(SCOPE);
    let now = Instant::now();
    store
        .apply(
            SCOPE,
            add(
                "旧装备帮你补了什么？挑一条换下它之后最舍不得丢的属性。",
                Style::default(),
            ),
            None,
            None,
            now,
        )
        .unwrap();
    store
        .hint(
            SCOPE,
            "克斯 · 待核对 2 项 · 已筛掉 1 项\n使用女王的专精之书\n拾取卡芭菈部族遗物",
            now,
        )
        .unwrap();

    for (width, height) in [(1280, 720), (1366, 768), (1920, 1080), (2560, 1440)] {
        let bounds = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        let checklist = Area {
            x: 18,
            y: height * 22 / 100,
            width: 224,
            height: 88,
        };
        deck.draw(&mut store, Some(bounds), Some(checklist), true);
        assert_eq!(deck.0.len(), 2);
        let top = height * 30 / 100;
        let bottom = height * 78 / 100;
        let text = deck.0[&store.items[0].id].shown.unwrap().0;
        let hint = deck.0[&store.notice.as_ref().unwrap().id].shown.unwrap().0;
        assert_eq!(text.y, height * 40 / 100);
        assert!(!text.overlaps(hint, 8));
        for area in [text, hint] {
            assert!(area.y >= top && area.y + area.height <= bottom);
            assert!(area.x > width / 2 && area.x + area.width < width);
            assert!(!area.overlaps(checklist, 8));
        }
        let label = format!("voice-{width}x{height}");
        println!("{label} text={text:?} hint={hint:?} HUD-free={top}..{bottom}");
        export(&deck, checklist, bounds, &label);
    }
    store.items.clear();
    let area = Area {
        x: -1280,
        y: -90,
        width: 1120,
        height: 690,
    };
    deck.draw(&mut store, Some(area), None, true);
    let hint = deck.0[&store.notice.as_ref().unwrap().id].shown.unwrap().0;
    assert_eq!(hint.y, area.y + area.height * 40 / 100);
    assert!(hint.x + hint.width <= area.x + area.width);
}

#[test]
fn screenshot_scales_proportionally_into_the_remaining_right_slot() {
    let _lock = CLASS.lock().unwrap();
    let _class = Registration::new().unwrap();
    for (width, height, source_w, source_h) in [(1366, 768, 1366, 768), (1920, 1080, 1600, 900)] {
        // The larger full-screen fixture has already passed through the
        // workbench's 1600x900 staging limit. Neither image is a screen read.
        let mut deck = Deck::default();
        let mut store = Store::default();
        store.sync(SCOPE);
        let now = Instant::now();
        let image = Image::from_rgba(
            source_w,
            source_h,
            vec![145; (source_w * source_h * 4) as usize],
        )
        .unwrap();
        let stage = Operation::Stage {
            width: source_w,
            height: source_h,
        };
        let (Reply::Staged { image }, _) =
            store.apply(SCOPE, stage, None, Some(image), now).unwrap()
        else {
            panic!()
        };
        store
            .apply(
                SCOPE,
                Operation::Show {
                    payload: Payload::Image { image },
                    style: Style::default(),
                },
                None,
                None,
                now,
            )
            .unwrap();
        let id = store.items[0].id;
        let bounds = Area {
            x: 0,
            y: 0,
            width,
            height,
        };
        deck.draw(&mut store, Some(bounds), None, true);
        let first = deck.0[&id].shown.unwrap().0;
        assert_eq!(
            first.y,
            (height * 40 / 100).min(height * 78 / 100 - first.height)
        );
        // SAFETY: just this test's own hidden HWND.
        let dpi = unsafe { GetDpiForWindow(deck.0[&id].hwnd) as i32 }.clamp(96, 480);
        let pad = crate::pins::layout::px(4, dpi);
        let gap = crate::pins::layout::px(8, dpi);
        let right = Area {
            x: width - 250,
            y: first.y,
            width: 235,
            height: height * 78 / 100 - first.y - first.height * 3 / 4 - gap,
        };
        deck.draw(&mut store, Some(bounds), Some(right), true);
        let reduced = deck.0[&id].shown.unwrap().0;
        assert!(reduced.width < first.width && reduced.height < first.height);
        assert!(!reduced.overlaps(right, 8));
        assert!(reduced.y >= height * 30 / 100 && reduced.y + reduced.height <= height * 78 / 100);
        let projected = (reduced.width - 2 * pad) as f64 * source_h as f64 / source_w as f64;
        assert!((projected - (reduced.height - 2 * pad) as f64).abs() < 1.);
        deck.draw(&mut store, Some(bounds), None, true);
        assert_eq!(first, deck.0[&id].shown.unwrap().0);
        println!("full-screen {width}x{height} initial={first:?}, with checklist={reduced:?}");
    }
}

#[test]
fn large_portrait_and_wide_images_fit_even_on_a_clipped_client_at_high_dpi() {
    for (w, h) in [(500, 1100), (1500, 680)] {
        let source = crate::pins::store::Content::Image(
            Image::from_rgba(w, h, vec![80; (w * h * 4) as usize]).unwrap(),
        );
        for (width, height, dpi) in [
            (940, 540, 120),
            (1366, 768, 144),
            (1920, 1080, 192),
            (2560, 1440, 240),
        ] {
            let bounds = Area {
                x: -width,
                y: -120,
                width,
                height,
            };
            for scale in [70, 100, 160] {
                let style = Style {
                    scale,
                    ..Style::default()
                };
                let key = Dimensions::measure(&source, bounds, dpi, style, &[]);
                let surface = Surface::draw(&source, key).unwrap();
                let place = bounds
                    .place(surface.width, surface.height, dpi, style, &[])
                    .unwrap();
                assert!(place.x >= bounds.x && place.x + place.width <= 0);
                assert!(place.y >= bounds.y + height * 30 / 100);
                assert!(place.y + place.height <= bounds.y + height * 78 / 100);
            }
        }
    }
}
