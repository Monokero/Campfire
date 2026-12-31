//! Explicit desktop actions. Neither the model prompt nor the transcript
//! contains tool arguments, selected item data or transient map answers.
use super::{Adapter, Engine, chats};
use crate::{perception, pins, voice_input};
use campfire_protocol::{
    Action,
    chat::Operation,
    voice_input::{LocalAction, Side, Target},
};

// Only read access to already confirmed, scope-matched local goals.
// No model, web, game action, arbitrary text or owner ID crosses this seam.
pub trait BuildHints {
    fn next_hint(&self, scope: &str) -> Option<String>;
    fn attributes_hint(&self, scope: &str) -> Option<String>;
}
impl BuildHints for crate::builds::Controller {
    fn next_hint(&self, scope: &str) -> Option<String> {
        self.next_hint(scope)
    }
    fn attributes_hint(&self, scope: &str) -> Option<String> {
        self.attributes_hint(scope)
    }
}
pub struct LocalTools<'a> {
    pub pins: Option<&'a pins::Pins>,
    pub items: &'a perception::Controller,
    pub builds: Option<&'a dyn BuildHints>,
}

fn keyboard_intent(text: &str) -> Option<LocalAction> {
    let plain = text.trim();
    let stem = plain.trim_end_matches(['?', '？']);
    voice_input::command(stem).filter(|cmd| {
        !plain.ends_with(['?', '？'])
            || matches!(cmd, LocalAction::MapTodo {})
            || (matches!(cmd, LocalAction::BuildNext {}) && stem == "下一步追什么")
    })
}

impl<A: Adapter> Engine<A> {
    pub fn map_epoch(&self) -> u64 {
        self.notices.epoch
    }

    // Never try a local action to discover whether a search-looking string is
    // a command. Use the very same parsers as the normal, trusted input path.
    fn local_command(&self, text: &str) -> bool {
        self.game.parse(text).is_some() || keyboard_intent(text).is_some()
    }

    pub fn review_local(&self, action: &Action) -> Option<bool> {
        let Action::Chat(cmd) = action else {
            return None;
        };
        let Operation::Review { scope, text } = &cmd.operation else {
            return None;
        };
        if cmd.revision != self.threads.revision
            || *scope != self.scene_scope()
            || text.chars().count() > 320
        {
            return None;
        }
        Some(self.local_command(text.trim()))
    }

    // Consume a keyboard action or a reviewed local suggestion once. Only
    // ordinary, non-command typed questions may proceed to the chat engine.
    pub fn manual_tool(
        &mut self,
        action: &mut Action,
        tools: &LocalTools<'_>,
        now: u64,
    ) -> Option<String> {
        let Action::Chat(cmd) = action else {
            return None;
        };
        let scope = match &cmd.operation {
            Operation::Typed { scope, .. }
            | Operation::Local { scope, .. }
            | Operation::External { scope, .. } => scope,
            _ => return None,
        };
        if cmd.revision != self.threads.revision || *scope != self.scene_scope() {
            *action = Action::State;
            return None;
        }
        let intent = match &mut cmd.operation {
            Operation::External { text, .. } => {
                let input = text.trim().chars().take(320).collect::<String>();
                if campfire_protocol::credential::looks_like_key(&input)
                    || !self.local_command(&input)
                {
                    cmd.operation = Operation::Say { text: input };
                } else {
                    // External text is data, even when it is an exact match
                    // for a private reminder, checklist update or pin command.
                    let t = now.saturating_sub(self.since);
                    super::record(&mut self.history, t, "user", &input);
                    super::record(
                        &mut self.history,
                        t,
                        "evidence",
                        "这是粘贴或转写的文字，未执行指令，也没有发送给模型。需要操作时请手动输入。",
                    );
                    *action = Action::State;
                }
                return None;
            }
            Operation::Typed { text, .. } => {
                let Some(intent) = keyboard_intent(text) else {
                    cmd.operation = Operation::Say {
                        text: std::mem::take(text),
                    };
                    return None;
                };
                intent
            }
            Operation::Local { action, .. } => action.clone(),
            _ => unreachable!(),
        };
        *action = Action::State;
        Some(
            self.local_tool(intent, tools, now, false)
                .unwrap_or_else(str::to_owned),
        )
    }

    pub fn local_tool(
        &self,
        intent: LocalAction,
        tools: &LocalTools<'_>,
        now: u64,
        hands_free: bool,
    ) -> Result<String, &'static str> {
        let scope = self.scene_scope();
        let perception = tools.items;
        let board = || tools.pins.ok_or("贴屏暂不可用，请在篝火工作台查看。");
        let brief = |text: String| {
            if hands_free {
                board()?.hint(&scope, &text)?;
            }
            Ok(text)
        };
        match intent {
            LocalAction::MapTodo {} => brief(self.map_todo(now)),
            LocalAction::BuildNext {} | LocalAction::BuildAttributes {} => {
                if self.journal.tool_profile().is_none() {
                    return brief("请先在角色档案中确认本人，再查看构筑目标。".into());
                }
                let attrs = matches!(intent, LocalAction::BuildAttributes {});
                let Some(text) = tools.builds.and_then(|builds| {
                    if attrs {
                        builds.attributes_hint(&scope)
                    } else {
                        builds.next_hint(&scope)
                    }
                }) else {
                    return brief(
                        if attrs {
                            "本阶段暂无目标属性，请先在「BD 顾问」补充。"
                        } else {
                            "还没有本档的下一步，请先在「BD 顾问」设置路线。"
                        }
                        .into(),
                    );
                };
                board()?.show_text(&scope, &text, pins::Side::Right)?;
                Ok(if attrs {
                    "已贴本阶段的目标属性。"
                } else {
                    "已贴构筑下一步。"
                }
                .into())
            }
            LocalAction::ReadItem {} => {
                let Some(text) = perception.item_hint(&scope) else {
                    return brief(perception.handoff_help(&scope).into());
                };
                if !hands_free {
                    return Ok(text);
                }
                let panel = board()?;
                // A queued hint can fail to draw or be shortened. Only a real,
                // fully rendered review may authorize "keep those three".
                if perception.review_item(&scope, |text| panel.review(&scope, text)) {
                    Ok("已展示本件装备。".into())
                } else {
                    brief("无法完整显示，请打开「截图与装备」查看。".into())
                }
            }
            LocalAction::Pin { side, count } => {
                if let Some(count) = count {
                    if count != 3 {
                        return Err("请只选择三条属性。");
                    }
                    let Some(text) = perception
                        .selected_attrs(&scope, count)
                        .or_else(|| perception.displayed_attrs(&scope, count))
                    else {
                        return brief(
                            "请先查看当前装备，或在「截图与装备」中勾选要留下的三条属性。".into(),
                        );
                    };
                    let panel = board()?;
                    panel.show_text(&scope, &text, pins::Side::Right)?;
                    panel.dismiss_hint();
                    return Ok("已贴三条装备属性，回到游戏可见。".into());
                }
                // The reply is data only. Never parse a message, model output or
                // a private return-to-town note as another command.
                let latest = self
                    .history
                    .last()
                    .filter(|line| {
                        matches!(line.kind.as_str(), "evidence" | "coach")
                            && line.text != chats::WELCOME
                    })
                    .ok_or("还没有可贴的回答。")?;
                let side = if matches!(side, Some(Side::Left)) {
                    pins::Side::Left
                } else {
                    pins::Side::Right
                };
                board()?.show_text(&scope, &latest.text, side)?;
                Ok("已贴上条回答，回到游戏可见。".into())
            }
            LocalAction::Memo { text } => {
                if hands_free || !(2..=48).contains(&text.trim().chars().count()) {
                    return Err("请在语音面板中核对便签。");
                }
                board()?.show_text(&scope, &text, pins::Side::Right)?;
                Ok("已贴临时便签，回到游戏可见。".into())
            }
            LocalAction::HidePins { target } => {
                let id = match target {
                    Target::Last => pins::Target::Last,
                    Target::All => pins::Target::All,
                };
                board()?.close(&scope, id)?;
                Ok("已收起贴条。".into())
            }
        }
    }

    fn map_todo(&self, now: u64) -> String {
        let (state, _, filtered) = self.checklist_summary(now);
        if !self.journal.verified_character() {
            return "请先在篝火中确认角色档案，再核对本图待办。".into();
        }
        let name = &self.sensing.area;
        match state {
            "ready" => {}
            "empty" | "undo" if filtered == 0 => return format!("{name} · 清单暂无待核对项。"),
            "empty" | "filtered" | "undo" => {
                return format!("{name} · 还有 {filtered} 项待办未选入浮窗。");
            }
            "quiet" | "unlisted" => return format!("{name} · 本图暂无单列待办。"),
            "town" => return "已在城镇，进入野外后再查本图待办。".into(),
            _ => return "还无法确认本图待办，请先核对区域与日志监听。".into(),
        }
        let Some(map) = self.checklist(now) else {
            return "当前地图待办已变化，请再问一次。".into();
        };
        let mut rows: Vec<_> = map
            .rows
            .iter()
            .filter(|row| !row.done)
            .map(|row| row.label.as_str())
            .collect();
        let total = rows.len();
        rows.truncate(3);
        let filtered_note = if filtered > 0 {
            format!(" · 已筛掉 {filtered} 项")
        } else {
            String::new()
        };
        while !rows.is_empty() {
            let suffix = if rows.len() < total { "…" } else { "" };
            let line = format!(
                "{name} · 待核对 {total} 项{filtered_note}\n{}{suffix}",
                rows.join("\n")
            );
            if line.chars().count() <= 80 {
                return line;
            }
            rows.pop();
        }
        format!("{name} · 还有 {total} 项待核对，请查看地图清单。")
    }
}
