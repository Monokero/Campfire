#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use campfire_protocol::{Action, Snapshot, invoke};
use std::{env, process::Command, time::Duration};
mod advisor;
mod builds;
#[cfg(windows)]
mod install;
mod perception;
mod pins;
mod price_window;
mod prices;
mod tactics;
mod voice;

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
async fn dispatch(
    action: Action,
    app: tauri::AppHandle,
    window: tauri::WebviewWindow,
) -> Result<Snapshot, String> {
    if window.label() != "main" {
        return Err("请在主工作台操作。".into());
    }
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
    let price = env::args_os().nth(1).is_some_and(|a| a == "--price");
    #[cfg(windows)]
    if !price {
        let arg = env::args_os().nth(1);
        let background = arg.as_ref().is_some_and(|v| v == "--background");
        let install_only = arg.as_ref().is_some_and(|v| v == "--install-only");
        match install::launch(background, install_only) {
            Ok(true) => return,
            Ok(false) => {}
            Err(_) => install::failed(background || install_only),
        }
    }
    let mut context = tauri::generate_context!();
    if price {
        let config = &mut context.config_mut().app.windows[0];
        config.label = "price".to_owned();
        config.title = "篝火 · 快速查价".to_owned();
        config.width = 432.;
        config.height = 605.;
        config.min_width = None;
        config.min_height = None;
        config.resizable = false;
        config.decorations = false;
        config.always_on_top = true;
        config.skip_taskbar = true;
        config.focus = false;
    }
    tauri::Builder::default()
        .manage(price_window::Inbox::default())
        .setup(move |app| {
            use tauri::Manager;
            if price {
                price_window::receive(app.handle().clone());
                return Ok(());
            }
            if let Some(window) = app.get_webview_window("main") {
                // A visible window must already be discoverable by the tray.
                #[cfg(windows)]
                campfire_protocol::desktop::register(window.hwnd()?.0 as isize)?;
                window.show()?;
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            voice::voice_control,
            attach,
            dispatch,
            reference,
            tactics::tactics_request,
            deepseek,
            perception::perception_request,
            advisor::advisor_request,
            builds::builds_request,
            pins::pins_request,
            pins::pins_upload,
            pins::pins_preview,
            prices::currency_board,
            price_window::price_next,
            price_window::price_prefs,
            price_window::move_price,
            price_window::close_price,
            price_window::open_market,
            price_window::pin_price,
            price_window::expand_price
        ])
        .run(context)
        .expect("Campfire UI failed");
}
