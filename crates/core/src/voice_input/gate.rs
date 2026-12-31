//! 20 ms mono frames, in memory only. No implicit conversation window.
//! A wake word on its own grants one short *draft*, never a hands-free action.
use campfire_protocol::{
    credential::looks_like_key,
    voice_input::{LocalAction, Side, Target, Wake},
};
use std::collections::VecDeque;

pub const FRAME: usize = 320;
pub type Audio = [i16; FRAME];

#[derive(Debug)]
pub struct Turn {
    pub text: String,
    pub action: Option<LocalAction>,
    pub direct: bool,
}

#[derive(Debug)]
pub enum Event {
    Awake,
    Waiting,
    Review(Turn),
    Hint(&'static str),
}
fn separator(c: char) -> bool {
    c.is_whitespace() || "，。,.！!、：:".contains(c)
}

fn strip_wake(text: &str, wake: Wake) -> Option<&str> {
    text.trim_start()
        .strip_prefix(wake.phrase())
        .map(|s| s.trim_matches(separator))
}

pub(super) fn revised_command(text: &str, wake: Wake) -> Option<LocalAction> {
    command(strip_wake(text, wake).unwrap_or(text))
}

pub(super) fn direct_hint(action: &LocalAction) -> Option<&'static str> {
    match action {
        LocalAction::Pin { count: Some(_), .. } => Some("装备属性"),
        LocalAction::Pin { .. } => Some("已贴到屏幕"),
        LocalAction::ReadItem {} => Some("装备查询"),
        LocalAction::BuildNext {} => Some("构筑下一步"),
        LocalAction::BuildAttributes {} => Some("构筑目标属性"),
        LocalAction::MapTodo {} => Some("本图待办"),
        LocalAction::HidePins { .. } => Some("已收起贴屏"),
        LocalAction::Memo { .. } => None, // free text always requires review
    }
}

pub fn command(text: &str) -> Option<LocalAction> {
    use LocalAction::*;
    let text = text.trim_matches(separator);
    // Only an imperative ending. In particular do not collapse 吗/嘛/呢
    // or guesses about homophones into authorisation.
    let phrase = text.strip_suffix('吧').unwrap_or(text);
    let side = match phrase {
        "这张图还有什么没做"
        | "这张图还有什么没拿"
        | "这张图还漏了什么"
        | "这张地图还有什么没做"
        | "这张地图还有什么没拿"
        | "当前地图还有什么没做"
        | "这张图还有哪些奖励没拿" => return Some(MapTodo {}),
        "看看装备" | "看刚复制的装备" | "帮我看看我刚复制的这件装备" => {
            return Some(ReadItem {});
        }
        "贴出下一步" | "贴出构筑下一步" | "下一步追什么" => {
            return Some(BuildNext {});
        }
        "把我接下来要追的三个属性贴在右边"
        | "把我接下来要追的三条属性贴在右边"
        | "贴出目标属性" => return Some(BuildAttributes {}),
        "把这三条属性留下" | "留下这三条属性" => {
            return Some(Pin {
                side: None,
                count: Some(3),
            });
        }
        "贴右边" | "贴到右边" | "贴在右边" | "把刚才那条贴在右边" | "把刚才那条贴到右边" => {
            Some(Side::Right)
        }
        "贴左边" | "贴到左边" | "贴在左边" | "把刚才那条贴在左边" | "把刚才那条贴到左边" => {
            Some(Side::Left)
        }
        "贴上去" | "把刚才那条贴上去" => None,
        "收起来" | "收起" | "收起刚才那张" | "收起最后一张" | "把刚才那个收起来" =>
        {
            return Some(HidePins {
                target: Target::Last,
            });
        }
        "全部收起" | "全部收起来" | "收起全部" => {
            return Some(HidePins {
                target: Target::All,
            });
        }
        _ => {
            let body = text
                .strip_prefix("帮我记一下")
                .or_else(|| text.strip_prefix("记一下"))?
                .trim_matches(separator);
            if !(2..=48).contains(&body.chars().count())
                || looks_like_key(body)
                || body
                    .chars()
                    .any(|c| c.is_control() || "？?。！!，,；;".contains(c))
                || [
                    "老婆",
                    "老公",
                    "小松",
                    "篝火",
                    "算了",
                    "不对",
                    "不要",
                    "改成",
                    "收起",
                    "然后",
                    "取消",
                    "发送",
                    "支付",
                    "密码",
                    "验证码",
                ]
                .iter()
                .any(|x| body.contains(x))
            {
                return None;
            }
            return Some(Memo {
                text: body.to_owned(),
            });
        }
    };
    Some(Pin { side, count: None })
}

pub struct Gate {
    wake: Wake,
    lead: VecDeque<i16>,
    audio: Vec<i16>,
    floor: f32,
    voiced: usize,
    loud: usize,
    clipped: usize,
    quiet: usize,
    armed: usize,
    prefix: bool,
    ignoring: bool,
}

impl Gate {
    pub fn new(wake: Wake) -> Self {
        Self {
            wake,
            lead: VecDeque::new(),
            audio: Vec::new(),
            floor: 80.,
            voiced: 0,
            loud: 0,
            clipped: 0,
            quiet: 0,
            armed: 0,
            prefix: false,
            ignoring: false,
        }
    }

    // A transcript never becomes a command unless the full utterance itself
    // begins with the configured phrase and matches an exact reversible form.
    fn finish(&mut self, text: &str) -> Event {
        let addressed = strip_wake(text, self.wake);
        let prefix = std::mem::take(&mut self.prefix);
        let standalone = self.armed > 0;
        self.armed = 0;
        let Some(body) = addressed.or_else(|| (standalone || prefix).then_some(text.trim())) else {
            return Event::Waiting;
        };
        if body.is_empty() {
            if addressed.is_some() {
                self.armed = 7 * 50;
                return Event::Awake;
            }
            return Event::Waiting;
        }
        if body.chars().count() > 300 || body.chars().any(char::is_control) || looks_like_key(body)
        {
            return Event::Hint("内容过长或含敏感信息，已丢弃。");
        }
        if matches!(body, "算了" | "取消" | "没叫你") {
            return Event::Waiting;
        }
        let action = command(body);
        let direct = action.as_ref().and_then(direct_hint).is_some()
            && addressed.is_some()
            && prefix
            && self.loud >= 12
            && self.clipped <= 2
            && self.voiced < 300;
        Event::Review(Turn {
            text: body.to_owned(),
            action,
            direct,
        })
    }

    pub fn push(
        &mut self,
        frame: &Audio,
        mut recognize: impl FnMut(&[i16]) -> Result<String, &'static str>,
    ) -> Result<Option<Event>, &'static str> {
        let level =
            (frame.iter().map(|&x| f32::from(x).powi(2)).sum::<f32>() / FRAME as f32).sqrt();
        let talking = level > (self.floor * 2.8).clamp(190., 1350.);
        if self.audio.is_empty() && !self.ignoring {
            if self.armed > 0 {
                self.armed -= 1;
                if self.armed == 0 {
                    self.lead.clear();
                    return Ok(Some(Event::Waiting));
                }
            }
            if !talking {
                self.floor = self.floor * 0.98 + level * 0.02
            }
            self.lead.extend(frame);
            if self.lead.len() > FRAME * 10 {
                self.lead.drain(..FRAME);
            }
            self.voiced = if talking { self.voiced + 1 } else { 0 };
            if self.voiced < 3 {
                return Ok(None);
            }
            self.audio.extend(self.lead.drain(..));
            self.loud = 0;
            self.clipped = 0;
            self.quiet = 0;
            self.prefix = false;
        } else if !self.ignoring {
            self.audio.extend(frame);
            if talking {
                self.voiced += 1
            }
        }
        if level > self.floor * 5.0 && level > 650. {
            self.loud += 1
        }
        if frame.iter().any(|x| x.unsigned_abs() >= 32760) {
            self.clipped += 1
        }
        self.quiet = if talking { 0 } else { self.quiet + 1 };
        let frames = self.audio.len() / FRAME;
        if self.quiet >= 34 {
            let event = if !self.ignoring && self.voiced >= 8 {
                // Keep the original, untrimmed wake check. For an already
                // addressed utterance, remove at most 80 ms of quiet pre-roll
                // before decoding the complete sentence. Preserve >=60 ms
                // before the first VAD hit. Never rewrite a mistaken wake.
                let skip = if self.prefix {
                    self.audio
                        .as_chunks::<FRAME>()
                        .0
                        .iter()
                        .take(4)
                        .take_while(|f| f.iter().all(|x| x.unsigned_abs() < 190))
                        .count()
                        * FRAME
                } else {
                    0
                };
                let raw = recognize(&self.audio[skip..self.audio.len() - 20 * FRAME])?;
                Some(self.finish(&raw))
            } else {
                None
            };
            self.audio.clear();
            self.voiced = 0;
            self.ignoring = false;
            return Ok(event);
        }
        if self.ignoring {
            self.floor = self.floor * 0.96 + level.clamp(35., 440.) * 0.04;
            return Ok(None);
        }
        if frames >= 750 {
            self.audio.clear();
            self.ignoring = true;
            self.armed = 0;
            return Ok(Some(Event::Hint("这句话太长，请重新唤醒并分开说。")));
        }
        // A short preview gives feedback before the end of a continuous
        // question. A disputed wake can at most produce a reviewable draft.
        if self.armed == 0 && !self.prefix {
            let window = if self.wake == Wake::Campfire { 65 } else { 95 };
            if frames == window || frames == 140 {
                self.prefix = strip_wake(&recognize(&self.audio)?, self.wake).is_some();
                if self.prefix {
                    return Ok(Some(Event::Awake));
                }
                if frames == 140 {
                    // Ignore a long unaddressed conversation until it stops.
                    self.audio.clear();
                    self.ignoring = true;
                }
            }
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_whole_reversible_commands_after_the_exact_wake_word() {
        let mut gate = Gate::new(Wake::Campfire);
        gate.loud = 50;
        for bad in [
            "收起来",
            "他说篝火收起来",
            "你好小松贴到右边",
            "勾火贴到右边",
            "我问篝火贴到右边",
        ] {
            assert!(matches!(gate.finish(bad), Event::Waiting))
        }
        for s in [
            "篝火，替我发消息",
            "篝火，读取剪贴板上的装备",
            "篝火，帮我截图",
            "篝火，收起来吗",
            "篝火，贴右边，算了",
            "篝火，帮我记一下密码123",
        ] {
            assert!(matches!(
                gate.finish(s),
                Event::Review(Turn { action: None, .. })
            ))
        }
        assert_eq!(
            command("收起来"),
            Some(LocalAction::HidePins {
                target: Target::Last
            })
        );
        assert_eq!(
            command("全部收起来"),
            Some(LocalAction::HidePins {
                target: Target::All
            })
        );
        gate.prefix = true;
        assert!(matches!(
            gate.finish("篝火，帮我记一下，回城换戒指"),
            Event::Review(Turn {
                direct: false,
                action: Some(LocalAction::Memo { .. }),
                ..
            })
        ));
        gate.clipped = 10;
        assert!(matches!(
            gate.finish("篝火，贴左边"),
            Event::Review(Turn { direct: false, .. })
        ));
        assert!(matches!(gate.finish("篝火"), Event::Awake));
        assert!(matches!(
            gate.finish("收起来"),
            Event::Review(Turn { direct: false, .. })
        ));
        assert!(matches!(gate.finish("收起来"), Event::Waiting));
    }
    #[test]
    fn local_commands_reject_guesses_multistep_and_private_text() {
        let mut gate = Gate::new(Wake::Campfire);
        gate.loud = 13;
        for voice in [
            "看看装备",
            "看看装备吧",
            "看刚复制的装备",
            "帮我看看我刚复制的这件装备",
        ] {
            gate.prefix = true;
            assert!(matches!(
                gate.finish(&format!("篝火，{voice}。")),
                Event::Review(Turn {
                    action: Some(LocalAction::ReadItem {}),
                    direct: true,
                    ..
                })
            ));
        }
        for phrase in [
            "看看装备吗",
            "看看装备嘛",
            "查看截图",
            "我说看看装备",
            "不要看看装备",
            "抗钢复制的装备",
            "贴右边不对",
            "贴到右边吧算了",
            "帮我把这件装备拿去查价",
            "看刚复制的装备并发给别人",
            "把这两条属性留下",
            "把三条留给我",
            "把刚才那个收起来吧不要",
            "把刚才那张收起来吗",
        ] {
            gate.prefix = true;
            assert!(
                matches!(
                    gate.finish(&format!("篝火，{phrase}")),
                    Event::Review(Turn {
                        action: None,
                        direct: false,
                        ..
                    })
                ),
                "{phrase}"
            );
        }
        for phrase in ["勾火看看装备", "刚才说篝火看看装备", "你好小松看看装备"]
        {
            gate.prefix = true;
            assert!(matches!(
                gate.finish(phrase),
                Event::Review(Turn { direct: false, .. })
            ));
        }
        assert_eq!(
            command("把这三条属性留下"),
            Some(LocalAction::Pin {
                side: None,
                count: Some(3)
            })
        );
        assert_eq!(
            command("把刚才那个收起来"),
            Some(LocalAction::HidePins {
                target: Target::Last
            })
        );
        assert_eq!(
            command("记一下回城吧"),
            Some(LocalAction::Memo {
                text: "回城吧".into()
            })
        );
    }
    #[test]
    fn silence_does_not_decode_and_an_empty_wake_expires() {
        let mut gate = Gate::new(Wake::Pine);
        assert!(matches!(gate.finish("篝火"), Event::Waiting));
        assert!(matches!(gate.finish("你好小松"), Event::Awake));
        for _ in 0..400 {
            gate.push(&[0; FRAME], |_| unreachable!()).unwrap();
        }
        assert!(matches!(gate.finish("贴右边"), Event::Waiting));
    }
}
