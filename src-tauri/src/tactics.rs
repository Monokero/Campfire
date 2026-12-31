use campfire_protocol::{
    pins::valid_scope,
    tactics::{self, Operation, Response},
};

#[tauri::command]
pub async fn tactics_request(
    window: tauri::WebviewWindow,
    scope: String,
    op: Operation,
) -> Response {
    if window.label() != "main" || !valid_scope(&scope) {
        return Err("请在当前工作台核对战术。".into());
    }
    if matches!(&op, Operation::Select {map, ..} if map.len() > 80) {
        return Err("战场名称无效。".into());
    }
    tauri::async_runtime::spawn_blocking(move || tactics::invoke(scope, op))
        .await
        .map_err(|_| "战术服务无响应。")?
        .map_err(|_| "战术服务未连接，请确认后台版本。")?
}
