//! Only an explicit action in the main workbench can start the optional
//! download or commit local character data. Polls can continue out of focus.
use campfire_protocol::{
    builds::{OFFLINE, Operation, Reply, State, exchange},
    pins::valid_scope,
};

#[tauri::command]
pub async fn builds_request(
    window: tauri::WebviewWindow,
    scope: String,
    op: Operation,
) -> Result<Box<State>, String> {
    if window.label() != "main" || !valid_scope(&scope) {
        return Err(OFFLINE.to_owned());
    }
    if !matches!(
        op,
        Operation::Status | Operation::Next | Operation::Cancel { .. }
    ) && !window.is_focused().unwrap_or(false)
    {
        return Err("请回到篝火窗口后再操作。".into());
    }
    let reply = tauri::async_runtime::spawn_blocking(move || exchange(scope, op))
        .await
        .map_err(|_| OFFLINE.to_owned())?
        .map_err(|_| OFFLINE.to_owned())?;
    match reply {
        Reply::State { state } => Ok(state),
        Reply::Error { message } => Err(message),
    }
}
