use super::*;
use crate::pins::layout::Area;
use std::io::Read;
use wire::{STALE, Visibility};

pub(super) static CLASS: Mutex<()> = Mutex::new(());
pub(super) const SCOPE: &str = "1:2:342";

pub(super) fn add(text: &str, style: Style) -> Operation {
    Operation::Show {
        payload: Payload::Text {
            text: text.to_string(),
        },
        style,
    }
}

fn store() -> Store {
    let mut store = Store::default();
    store.sync(SCOPE);
    store
}

#[test]
fn session_profile_and_chat_boundaries_discard_everything() {
    let now = Instant::now();
    for other in ["2:2:342", "1:3:342", "1:2:343", "1:2:342:2", ""] {
        let mut s = store();
        let add = add(
            "只在这个话题",
            Style {
                desktop: true,
                minutes: 0,
                ..Style::default()
            },
        );
        assert!(s.apply(SCOPE, add, None, None, now).is_ok());
        let image = Image::from_rgba(1, 1, vec![0; 4]).unwrap();
        s.apply(
            SCOPE,
            Operation::Stage {
                width: 1,
                height: 1,
            },
            None,
            Some(image),
            now,
        )
        .unwrap();
        assert!(s.sync(other));
        assert!(s.items.is_empty());
        assert_eq!(s.next_wait(now), None);
        assert!(matches!(
            s.apply(SCOPE, Operation::List, None, None, now),
            Err(STALE)
        ));
    }
}

#[test]
fn expiry_hide_resume_and_keep_do_not_reset_each_other() {
    let mut s = store();
    let now = Instant::now();
    let short = Style {
        minutes: 1,
        ..Style::default()
    };
    let kept = Style {
        minutes: 0,
        ..Style::default()
    };
    for (text, style) in [("第一条", short), ("第二条", kept)] {
        s.apply(SCOPE, add(text, style), None, None, now).unwrap();
    }
    s.apply(
        SCOPE,
        Operation::Close {
            target: Target::Last,
        },
        None,
        None,
        now,
    )
    .unwrap();
    assert_eq!(s.items[1].visibility, Visibility::Hidden);
    assert_ne!(s.items[0].visibility, Visibility::Hidden);
    let edit = Operation::Edit {
        id: 1,
        style: Style {
            scale: 100,
            side: Side::Left,
            ..short
        },
    };
    s.apply(SCOPE, edit, None, None, now + Duration::from_secs(30))
        .unwrap();
    s.expire(now + Duration::from_secs(60));
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.items[0].id, 2);
    assert!(s.next_wait(now).is_none());
    let later = now + Duration::from_secs(3600);
    s.apply(
        SCOPE,
        Operation::Toggle {
            id: 2,
            hidden: false,
        },
        None,
        None,
        later,
    )
    .unwrap();
    assert!(s.next_wait(later).is_some());
    s.apply(SCOPE, Operation::Delete { id: 2 }, None, None, later)
        .unwrap();
    assert!(s.items.is_empty());
}

#[test]
fn reject_bad_sizes_secrets_paths_and_excess_without_evicting_pins() {
    let mut s = store();
    let now = Instant::now();
    let style = Style::default();
    for bad in [" ", "a\0", "sk-example-test-only", &"字".repeat(1201)] {
        assert!(s.apply(SCOPE, add(bad, style), None, None, now).is_err());
    }
    for (w, h) in [(0, 0), (u32::MAX, u32::MAX), (1600, 901), (1601, 1)] {
        assert!(rgba_len(w, h).is_none());
    }
    assert!(Image::from_rgba(1, 1, vec![255; 3]).is_err());
    for path in [
        "file:///D:/secret",
        "https://example.invalid",
        "data:image/svg+xml,",
    ] {
        let op = Operation::Show {
            payload: Payload::Image { image: path.into() },
            style,
        };
        assert!(s.apply(SCOPE, op, None, None, now).is_err());
    }
    for style in [
        Style { scale: 0, ..style },
        Style {
            opacity: 34,
            ..style
        },
        Style { y: 101, ..style },
        Style {
            minutes: 10,
            ..style
        },
    ] {
        assert!(s.apply(SCOPE, add("越界", style), None, None, now).is_err());
    }
    for _ in 0..store::MAX_PINS {
        s.apply(SCOPE, add("备忘", style), None, None, now).unwrap();
    }
    assert!(s.apply(SCOPE, add("超限", style), None, None, now).is_err());
    assert_eq!(s.items[0].id, 1);
}

#[test]
fn images_are_scope_bound_one_shot_and_expire_even_when_nothing_is_visible() {
    let mut s = store();
    let now = Instant::now();
    for time in [now, now + Duration::from_secs(90)] {
        let image = Image::from_rgba(1, 1, vec![11, 22, 33, 255]).unwrap();
        let (Reply::Staged { image }, _) = s
            .apply(
                SCOPE,
                Operation::Stage {
                    width: 1,
                    height: 1,
                },
                None,
                Some(image),
                now,
            )
            .unwrap()
        else {
            panic!()
        };
        let use_once = || Operation::Show {
            payload: Payload::Image {
                image: image.clone(),
            },
            style: Style::default(),
        };
        if time == now {
            s.apply(SCOPE, use_once(), None, None, time).unwrap();
            let (_, pixels) = s
                .apply(SCOPE, Operation::Preview { id: 1 }, None, None, time)
                .unwrap();
            assert_eq!(pixels, vec![11, 22, 33, 255]);
        }
        assert!(s.apply(SCOPE, use_once(), None, None, time).is_err());
    }
}

#[test]
fn monitors_and_checklist_keep_every_pin_within_its_selected_edge() {
    for dpi in [96, 120, 144, 168, 192, 240] {
        for side in [Side::Left, Side::Right] {
            let bounds = Area {
                x: -1920,
                y: -180,
                width: 1920,
                height: 1080,
            };
            let style = Style {
                y: 30,
                side,
                ..Style::default()
            };
            let anchor = bounds.place(310, 95, dpi, style, &[]).unwrap();
            let mut taken = vec![anchor];
            for y in [30, 30, 0, 100] {
                let item = bounds
                    .place(310, 95, dpi, Style { y, ..style }, &taken)
                    .unwrap();
                assert_eq!(item.x, anchor.x);
                assert!(item.y >= bounds.y && item.y + item.height <= bounds.y + bounds.height);
                assert!(taken.iter().all(|p| !item.overlaps(*p, 8)));
                taken.push(item);
            }
            assert!(bounds.place(310, 95, dpi, style, &[bounds]).is_none());
        }
    }
}

#[test]
fn authenticated_transport_survives_late_uploads_and_windowless_calls() {
    let _lock = CLASS.lock().unwrap();
    let fixture = std::env::current_dir()
        .unwrap()
        .join("../../.tools")
        .join(nonce().unwrap());
    fs::create_dir_all(&fixture).unwrap();
    let pins = Pins::start(Mode::Hidden, &fixture).unwrap();
    pins.sync(SCOPE);
    let ep: Endpoint =
        serde_json::from_slice(&fs::read(fixture.join(wire::FILE)).unwrap()).unwrap();
    let talk = |scope: &str, op, data: &[u8]| {
        wire::exchange(&fixture, scope.into(), op, None, data).unwrap()
    };
    let stage = || Operation::Stage {
        width: 1,
        height: 1,
    };
    let localhost = (Ipv4Addr::LOCALHOST, ep.port);
    {
        let mut stream = TcpStream::connect(localhost).unwrap();
        let req = Request {
            token: "wrong".into(),
            scope: SCOPE.into(),
            op: Operation::List,
            anchor: None,
        };
        wire::packet(&mut stream, &req, wire::HEADER_LIMIT).unwrap();
        let mut b = [0u8];
        assert_eq!(stream.read(&mut b).unwrap_or_default(), 0);
    }
    {
        let mut stream = TcpStream::connect(localhost).unwrap();
        let req = Request {
            token: ep.token,
            scope: SCOPE.into(),
            op: stage(),
            anchor: None,
        };
        wire::packet(&mut stream, &req, wire::HEADER_LIMIT).unwrap();
        let mut ready = [0u8];
        stream.read_exact(&mut ready).unwrap();
        assert_eq!(ready, [1]);
        pins.sync("2:1:1");
        stream.write_all(&[255; 4]).unwrap();
        let reply: Reply = wire::header(
            &mut stream,
            Instant::now() + Duration::from_secs(1),
            wire::REPLY_LIMIT,
        )
        .unwrap();
        assert!(matches!(reply, Reply::Error { .. }));
    }
    assert!(matches!(
        talk(SCOPE, stage(), &[0; 4]).0,
        Reply::Error { .. }
    ));
    let scope = "2:1:1";
    let pixels = [11, 22, 33, 255];
    pins.show_text(scope, "仅测试文字", Side::Left).unwrap();
    let Reply::Staged { image } = talk(scope, stage(), &pixels).0 else {
        panic!()
    };
    pins.show_image(scope, &image, Side::Right).unwrap();
    let preview = talk(scope, Operation::Preview { id: 2 }, &[]).1;
    assert_eq!(&preview[8..], pixels);
    let another = pins.stage_image(scope, 1, 1, pixels.to_vec()).unwrap();
    pins.show_image(scope, &another, Side::Right).unwrap();
    assert!(pins.close(SCOPE, Target::All).is_err());
    pins.close(scope, Target::Last).unwrap();
    pins.tray().hide_all();
    let Reply::State { state } = talk(scope, Operation::List, &[]).0 else {
        panic!()
    };
    assert_eq!(state.items.len(), 3);
    assert!(
        state
            .items
            .iter()
            .all(|p| p.visibility == Visibility::Hidden)
    );
    pins.show_at(
        scope,
        Payload::Text {
            text: "明确指定右上".into(),
        },
        Side::Right,
        0,
    )
    .unwrap();
    let Reply::State { state } = talk(scope, Operation::List, &[]).0 else {
        panic!()
    };
    assert_eq!(state.items[0].style.y, 0);
    assert!(!state.items[0].style.automatic);
    assert_eq!(fs::read_dir(&fixture).unwrap().count(), 1);
    drop(pins);
    assert_eq!(fs::read_dir(&fixture).unwrap().count(), 0);
    fs::remove_dir(fixture).unwrap();
}

#[test]
fn custom_horizontal_anchor_scales_and_stays_in_bounds_when_the_monitor_moves() {
    let style = Style {
        x: Some(46),
        y: 72,
        ..Style::default()
    };
    for (x, y, width, height, dpi) in [
        (0, 0, 1366, 768, 96),
        (-2560, -500, 2560, 1440, 192),
        (1920, 0, 1600, 900, 120),
    ] {
        let area = Area {
            x,
            y,
            width,
            height,
        };
        let pin = area.place(286, 120, dpi, style, &[]).unwrap();
        let margin = layout::px(12, dpi);
        assert_eq!(pin.x, x + margin + (width - 286 - 2 * margin) * 46 / 100);
        assert_eq!(pin.y, y + margin + (height - 120 - 2 * margin) * 72 / 100);
        let another = area.place(286, 120, dpi, style, &[pin]).unwrap();
        assert_eq!(another.x, pin.x);
        assert!(!pin.overlaps(another, 8));
    }
    assert!(
        !Style {
            x: Some(101),
            ..style
        }
        .valid()
    );
}

#[test]
fn reopening_an_old_pin_makes_it_the_last_visible_voice_target() {
    let now = Instant::now();
    let mut s = store();
    for text in ["被收起", "保留"] {
        s.apply(SCOPE, add(text, Style::default()), None, None, now)
            .unwrap();
    }
    for hidden in [true, false] {
        s.apply(SCOPE, Operation::Toggle { id: 1, hidden }, None, None, now)
            .unwrap();
    }
    s.apply(
        SCOPE,
        Operation::Close {
            target: Target::Last,
        },
        None,
        None,
        now,
    )
    .unwrap();
    assert_eq!(
        s.items.iter().find(|p| p.id == 1).unwrap().visibility,
        Visibility::Hidden
    );
    assert_ne!(
        s.items.iter().find(|p| p.id == 2).unwrap().visibility,
        Visibility::Hidden
    );
}

#[test]
fn transient_feedback_expires_and_does_not_steal_the_last_pin_target() {
    let now = Instant::now();
    let mut s = store();
    s.apply(SCOPE, add("装备备忘", Style::default()), None, None, now)
        .unwrap();
    s.hint(SCOPE, "请复制装备", now).unwrap();
    s.apply(
        SCOPE,
        Operation::Close {
            target: Target::Last,
        },
        None,
        None,
        now,
    )
    .unwrap();
    assert_eq!(s.items.len(), 1);
    assert_eq!(s.items[0].visibility, Visibility::Hidden);
    assert!(s.notice.is_some());
    s.expire(now + Duration::from_secs(4));
    assert!(!s.active());
}

#[test]
fn game_hud_defaults_do_not_override_desktop_top_or_manual_coordinates() {
    let base = Style::default();
    assert!(base.auto_game());
    assert_eq!(base.y, 40);
    for (w, h, dpi) in [
        (950, 560, 96),
        (1280, 720, 120),
        (1366, 768, 144),
        (1920, 1080, 168),
        (2560, 1440, 192),
        (3840, 2160, 240),
    ] {
        let bounds = Area {
            x: -w,
            y: -105,
            width: w,
            height: h,
        };
        let margin = layout::px(12, dpi);
        let card_h = layout::px(70, dpi);
        for side in [Side::Left, Side::Right] {
            let style = Style { side, ..base };
            let pin = bounds.place(220, card_h, dpi, style, &[]).unwrap();
            assert_eq!(pin.y, bounds.y + h * 40 / 100);
            let mut stack = Vec::new();
            for _ in 0..6 {
                let Some(r) = bounds.place(220, card_h, dpi, style, &stack) else {
                    break;
                };
                assert_eq!(r.x, pin.x);
                assert!(r.y >= bounds.y + margin);
                assert!(r.y + r.height <= bounds.y + h * 78 / 100);
                if side == Side::Right {
                    assert!(r.y >= bounds.y + h * 30 / 100);
                }
                stack.push(r);
            }
            assert!(stack.len() >= 2);
            for explicit in [
                Style { y: 0, ..style },
                Style { y: 100, ..style },
                Style {
                    automatic: false,
                    ..style
                },
                Style {
                    x: Some(83),
                    ..style
                },
                Style {
                    desktop: true,
                    y: 28,
                    ..style
                },
                Style {
                    desktop: true,
                    y: 100,
                    ..style
                },
            ] {
                let r = bounds.place(220, card_h, dpi, explicit, &[]).unwrap();
                assert_eq!(
                    r.y,
                    bounds.y + margin + (h - margin * 2 - card_h) * i32::from(explicit.y) / 100
                );
                let moved = bounds.place(220, card_h, dpi, explicit, &[r]).unwrap();
                assert!(!moved.overlaps(r, layout::px(8, dpi)));
            }
        }
        assert!(bounds.place(w + 1, card_h, dpi, base, &[]).is_none());
    }
}
