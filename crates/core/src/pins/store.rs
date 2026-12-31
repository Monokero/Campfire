//! Every pin and pending image lives solely in this session's memory.
//! Hiding is reversible. Expiry, deletion and scope changes destroy the data.
use campfire_protocol::{
    credential::looks_like_key,
    pins::{
        BAD_IMAGE, Item, Operation, Payload, PinState, Reply, STALE, Style, Target, Visibility,
        rgba_len, valid_scope,
    },
};
use std::time::{Duration, Instant};

pub const MAX_PINS: usize = 6;
const STAGING_LIFETIME: Duration = Duration::from_secs(90);
const GONE: &str = "贴条已过期或移除。";
const EXPIRED: &str = "图片已失效，请重新选择。";

/// BGRA on the same dark background as text. No codec, path or URL reaches
/// GDI. The WebView's explicit load is the only file picker involved.
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Image {
    pub fn from_rgba(width: u32, height: u32, mut raw: Vec<u8>) -> Result<Self, &'static str> {
        if rgba_len(width, height) != Some(raw.len()) {
            return Err(BAD_IMAGE);
        }
        for pixel in raw.as_chunks_mut::<4>().0 {
            let a = pixel[3] as u32;
            for (v, base) in pixel[..3].iter_mut().zip([22, 26, 31]) {
                *v = ((*v as u32 * a + base * (255 - a) + 127) / 255) as u8;
            }
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        Ok(Self {
            width,
            height,
            bgra: raw,
        })
    }

    fn preview(&self) -> (Reply, Vec<u8>) {
        let extent = self.width.max(self.height).max(320);
        let width = (self.width * 320 / extent).max(1);
        let height = (self.height * 320 / extent).max(1);
        let mut bytes = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let p =
                    (y * self.height / height * self.width + x * self.width / width) as usize * 4;
                bytes.extend([self.bgra[p + 2], self.bgra[p + 1], self.bgra[p], 255]);
            }
        }
        (Reply::Preview { width, height }, bytes)
    }
}

struct Staged {
    image: Image,
    handle: String,
    until: Instant,
}

pub enum Content {
    Text(String),
    Image(Image),
}

pub struct Pin {
    pub id: u32,
    pub style: Style,
    pub anchor: Option<[i32; 2]>,
    pub content: Content,
    pub visibility: Visibility,
    pub shortened: bool,
    until: Option<Instant>,
}

fn expiry(now: Instant, style: Style) -> Option<Instant> {
    (style.minutes > 0).then(|| now + Duration::from_secs(60 * style.minutes as u64))
}

#[derive(Default)]
pub struct Store {
    scope: String,
    next: u32,
    pub items: Vec<Pin>,
    pub notice: Option<Pin>,
    pub tactic: Option<Pin>,
    staged: Vec<Staged>,
}

impl Store {
    pub fn sync(&mut self, scope: &str) -> bool {
        if self.scope == scope {
            return false;
        }
        self.scope = scope.to_owned();
        self.items.clear();
        self.notice = None;
        self.tactic = None;
        self.staged.clear();
        true
    }

    pub fn current(&self, scope: &str) -> bool {
        valid_scope(scope) && self.scope == scope
    }

    pub fn expire(&mut self, now: Instant) {
        self.staged.retain(|img| img.until > now);
        self.notice
            .take_if(|p| p.until.is_some_and(|until| until <= now));
        self.tactic
            .take_if(|p| p.until.is_some_and(|until| until <= now));
        self.items
            .retain(|p| p.until.is_none_or(|until| until > now));
    }

    pub fn hint(&mut self, scope: &str, text: &str, now: Instant) -> Result<(), &'static str> {
        if !self.current(scope) {
            return Err(STALE);
        }
        let text = text.trim();
        if text.is_empty()
            || text.chars().count() > 80
            || text.contains('\0')
            || looks_like_key(text)
        {
            return Err("提示内容无效。");
        }
        self.next = self.next.wrapping_add(1).max(1);
        self.notice = Some(Pin {
            id: self.next,
            content: Content::Text(text.to_owned()),
            style: Style {
                scale: 90,
                ..Style::default()
            },
            anchor: None,
            until: Some(now + Duration::from_secs(4)),
            visibility: Visibility::Waiting,
            shortened: false,
        });
        Ok(())
    }

    // Dedicated game-only prompt. It cannot replace a user pin, voice target
    // or the transient feedback. A deadline marks an explicit combat order.
    pub fn tactic(&mut self, scope: &str, line: Option<&str>, until: Option<Instant>) {
        if !self.current(scope) {
            return;
        }
        self.tactic = line.map(|text| {
            self.next = self.next.wrapping_add(1).max(1);
            Pin {
                id: self.next,
                content: Content::Text(text.to_owned()),
                style: Style {
                    scale: if until.is_some() { 94 } else { 84 },
                    opacity: if until.is_some() { 86 } else { 64 },
                    ..Style::default()
                },
                anchor: None,
                until,
                visibility: Visibility::Waiting,
                shortened: false,
            }
        });
    }

    pub fn leave_game(&mut self) {
        self.notice = None;
        self.tactic
            .take_if(|p| p.until.is_some() && p.visibility != Visibility::Waiting);
    }

    pub fn active(&self) -> bool {
        self.notice.is_some()
            || self.tactic.is_some()
            || self
                .items
                .iter()
                .any(|p| p.visibility != Visibility::Hidden)
    }

    pub fn next_wait(&self, now: Instant) -> Option<Duration> {
        if self.active() {
            return Some(Duration::from_millis(80));
        }
        self.staged
            .iter()
            .map(|s| s.until)
            .chain(self.items.iter().filter_map(|p| p.until))
            .min()
            .map(|until| until.saturating_duration_since(now))
    }

    fn get(&mut self, id: u32) -> Result<&mut Pin, &'static str> {
        self.items.iter_mut().find(|p| p.id == id).ok_or(GONE)
    }

    fn state(&self, now: Instant) -> Reply {
        let items = self
            .items
            .iter()
            .rev()
            .map(|p| Item {
                id: p.id,
                style: p.style,
                text: match &p.content {
                    Content::Text(text) => Some(text.clone()),
                    Content::Image(_) => None,
                },
                remaining: p
                    .until
                    .map(|t| (t.saturating_duration_since(now).as_millis() as u64).div_ceil(1000)),
                visibility: p.visibility,
                shortened: p.shortened,
            })
            .collect();
        Reply::State {
            state: PinState { items },
        }
    }

    pub fn hide_all(&mut self) {
        self.notice = None;
        self.tactic = None;
        for item in &mut self.items {
            item.visibility = Visibility::Hidden;
        }
    }

    pub fn apply(
        &mut self,
        scope: &str,
        op: Operation,
        anchor: Option<[i32; 2]>,
        image: Option<Image>,
        now: Instant,
    ) -> Result<(Reply, Vec<u8>), &'static str> {
        if !self.current(scope) {
            return Err(STALE);
        }
        self.expire(now);
        match op {
            Operation::Stage { width, height } => {
                let image = image
                    .filter(|i| i.width == width && i.height == height)
                    .ok_or(BAD_IMAGE)?;
                let handle = super::nonce()?;
                if self.staged.len() == 3 {
                    self.staged.remove(0);
                }
                self.staged.push(Staged {
                    image,
                    handle: handle.clone(),
                    until: now + STAGING_LIFETIME,
                });
                return Ok((Reply::Staged { image: handle }, Vec::new()));
            }
            Operation::Preview { id } => {
                return match &self.get(id)?.content {
                    Content::Image(image) => Ok(image.preview()),
                    _ => Err(GONE),
                };
            }
            Operation::List => {}
            Operation::Show { style, payload } => {
                if !style.valid() {
                    return Err("请检查贴屏设置。");
                }
                if self.items.len() == MAX_PINS {
                    return Err("最多保留 6 张，请先删除一张。");
                }
                let content = match payload {
                    Payload::Text { text } => {
                        let text = text.trim();
                        if text.is_empty() || text.chars().count() > 1200 || text.contains('\0') {
                            return Err("请选取 1–1200 字贴到屏幕上。");
                        }
                        if looks_like_key(text) {
                            return Err("含疑似密钥，已停止贴屏。");
                        }
                        Content::Text(
                            text.replace("\r\n", "\n")
                                .replace('\r', "\n")
                                .replace('\t', "  "),
                        )
                    }
                    Payload::Image { image } => {
                        let index = self
                            .staged
                            .iter()
                            .position(|s| s.handle == image)
                            .ok_or(EXPIRED)?;
                        Content::Image(self.staged.remove(index).image)
                    }
                };
                self.next = self.next.wrapping_add(1).max(1);
                self.items.push(Pin {
                    id: self.next,
                    content,
                    style,
                    anchor,
                    until: expiry(now, style),
                    visibility: Visibility::Waiting,
                    shortened: false,
                });
            }
            Operation::Edit { id, style } => {
                if !style.valid() {
                    return Err("请检查贴屏设置。");
                }
                let pin = self.get(id)?;
                if style.minutes != pin.style.minutes {
                    pin.until = expiry(now, style);
                }
                if style.desktop {
                    pin.anchor = anchor.or(pin.anchor);
                }
                pin.style = style;
                if pin.visibility != Visibility::Hidden {
                    pin.visibility = Visibility::Waiting;
                }
            }
            Operation::Toggle { id, hidden } => {
                if hidden {
                    self.get(id)?.visibility = Visibility::Hidden;
                } else {
                    // Reopening an earlier pin makes it the latest voice target.
                    let index = self.items.iter().position(|p| p.id == id).ok_or(GONE)?;
                    let mut pin = self.items.remove(index);
                    pin.visibility = Visibility::Waiting;
                    self.items.push(pin);
                }
            }
            Operation::Close {
                target: Target::Last,
            } => {
                let item = self
                    .items
                    .iter_mut()
                    .rev()
                    .find(|p| p.visibility != Visibility::Hidden)
                    .ok_or("当前没有展开的贴条。")?;
                item.visibility = Visibility::Hidden;
            }
            Operation::Close {
                target: Target::All,
            } => self.hide_all(),
            Operation::Delete { id } => self.items.retain(|p| p.id != id),
        }
        Ok((self.state(now), Vec::new()))
    }
}
