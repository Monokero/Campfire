//! The price popup has no access to this route. There is no "read clipboard"
//! IPC operation: only an explicit, verified game shortcut can make a receipt.
use campfire_protocol::perception::{Control, Status, UNAVAILABLE, invoke};

#[tauri::command]
pub async fn perception_request(
    window: tauri::WebviewWindow,
    scope: String,
    op: Control,
) -> Result<Status, &'static str> {
    if window.label() != "main"
        || scope.is_empty()
        || scope.len() > 100
        || !scope
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b":_-.".contains(&b))
        || (matches!(op, Control::Look | Control::Quick { enabled: true })
            && !window.is_focused().unwrap_or(false))
    {
        return Err(UNAVAILABLE);
    }
    tauri::async_runtime::spawn_blocking(move || invoke(scope, op))
        .await
        .map_err(|_| UNAVAILABLE)?
        .map_err(|_| UNAVAILABLE)
}
