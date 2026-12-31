//! Only a focused workbench may confirm a billable request or open a link.
use campfire_protocol::advisor::{self, OFFLINE, Op, State};

#[tauri::command]
pub async fn advisor_request(
    window: tauri::WebviewWindow,
    scope: String,
    op: Op,
    image: Option<String>,
) -> Result<State, &'static str> {
    let open = matches!(op, Op::OpenSource { .. });
    if window.label() != "main" || !campfire_protocol::pins::valid_scope(&scope) {
        return Err(OFFLINE);
    }
    if (open
        || matches!(
            op,
            Op::Confirm { .. } | Op::Preference { .. } | Op::BuildDraft { .. }
        ))
        && !window.is_focused().unwrap_or(false)
    {
        return Err("请回到篝火前台再确认。");
    }
    if image.as_ref().is_some_and(|s| s.len() > advisor::MAX_IMAGE) {
        return Err(advisor::BAD_IMAGE);
    }
    let mut result =
        tauri::async_runtime::spawn_blocking(move || advisor::invoke(scope, op, image))
            .await
            .map_err(|_| OFFLINE)?
            .map_err(|_| OFFLINE)?;
    if open && let Some(raw) = result.open.take() {
        let invalid = "无法打开来源，请核对地址。";
        let url = tauri::Url::parse(&raw).map_err(|_| invalid)?;
        if !window.is_focused().unwrap_or(false)
            || url.scheme() != "https"
            || url.domain().is_none()
            || !url.username().is_empty()
            || url.password().is_some()
            || url.port().is_some()
            || url.as_str() != raw
        {
            return Err(invalid);
        }
        let explorer = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(invalid)?)
            .join("explorer.exe");
        std::process::Command::new(explorer)
            .arg(raw)
            .spawn()
            .map_err(|_| invalid)?;
    }
    Ok(result)
}
