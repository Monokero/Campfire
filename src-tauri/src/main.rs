#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use campfire_protocol::{Action, Snapshot, invoke};
use std::{env, process::Command, time::Duration};
#[cfg(windows)]
mod install;

fn connect() -> Result<Snapshot, String> {
    if let Ok(snapshot) = invoke(Action::State) {
        return Ok(snapshot);
    }
    let mut exe = env::current_exe().map_err(|e| e.to_string())?;
    exe.set_file_name(format!("campfire-core{}", env::consts::EXE_SUFFIX));
    if !exe.is_file() {
        return Err("未找到同目录下的 campfire-core，请保留两个程序。".into());
    }
    let mut daemon = Command::new(exe);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        daemon.creation_flags(0x08000000);
    }
    let mut child = daemon.spawn().map_err(|e| e.to_string())?;
    #[cfg(not(windows))]
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    #[cfg(windows)]
    let _ = child.try_wait();
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(100));
        if let Ok(snapshot) = invoke(Action::State) {
            return Ok(snapshot);
        }
    }
    Err("无法连接篝火后台，请检查文件权限后重试。".into())
}

#[tauri::command]
async fn attach() -> Result<Snapshot, String> {
    tauri::async_runtime::spawn_blocking(connect)
        .await
        .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn dispatch(action: Action, app: tauri::AppHandle) -> Result<Snapshot, String> {
    let stop = matches!(action, Action::Stop);
    let snapshot = tauri::async_runtime::spawn_blocking(move || invoke(action))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    if stop {
        app.exit(0);
    }
    Ok(snapshot)
}
/// Encrypt typed credentials before the local daemon connection. Do not stringify
/// untrusted inputs or propagate transport diagnostics across the WebView bridge.
#[tauri::command]
async fn deepseek(operation: String, key: String) -> Result<Snapshot, &'static str> {
    tauri::async_runtime::spawn_blocking(move || {
        let change = campfire_protocol::credential::Change::new(&operation, &key)?;
        invoke(Action::Deepseek(change)).map_err(|_| "设置未送达，请确认后台和工作台是同一版本。")
    })
    .await
    .map_err(|_| "无法处理密钥设置。")?
}

/// Open only a single PoE2DB Chinese data page on an explicit reference click.
#[tauri::command]
fn reference(page: String) -> Result<(), String> {
    if page.is_empty()
        || page.len() > 80
        || !page.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
    {
        return Err("无效的资料页".into());
    }
    let url = format!("https://poe2db.tw/cn/{page}");
    let explorer = std::path::PathBuf::from(env::var_os("SystemRoot").ok_or("未找到系统目录")?)
        .join("explorer.exe");
    Command::new(explorer)
        .arg(url)
        .spawn()
        .map_err(|_| "请在浏览器中打开资料页".to_string())?;
    Ok(())
}
fn main() {
    #[cfg(windows)]
    {
        let arg = env::args_os().nth(1);
        let background = arg.as_ref().is_some_and(|v| v == "--background");
        let install_only = arg.as_ref().is_some_and(|v| v == "--install-only");
        match install::launch(background, install_only) {
            Ok(true) => return,
            Ok(false) => {}
            Err(_) => install::failed(background || install_only),
        }
    }
    tauri::Builder::default()
        .setup(|app| {
            use tauri::Manager;
            if let Some(window) = app.get_webview_window("main") {
                // A visible window must already be discoverable by the tray.
                #[cfg(windows)]
                campfire_protocol::desktop::register(window.hwnd()?.0 as isize)?;
                window.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            attach, dispatch, reference, deepseek
        ])
        .run(tauri::generate_context!())
        .expect("Campfire UI failed");
}
