use campfire_protocol::voice_input::{self, Control, Status};

#[tauri::command]
pub async fn voice_control(
    window: tauri::WebviewWindow,
    scope: String,
    control: Control,
) -> Result<Status, &'static str> {
    if window.label() != "main" || scope.is_empty() || scope.len() > 128 {
        return Err("请在主工作台设置语音。");
    }
    tauri::async_runtime::spawn_blocking(move || voice_input::invoke(scope, control))
        .await
        .map_err(|_| "语音后台无响应。")?
        .map_err(|_| "无法连接语音后台，请检查篝火版本或重新打开工作台。")
}
