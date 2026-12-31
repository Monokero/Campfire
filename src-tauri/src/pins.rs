//! Trusted workbench only. No file paths, HTML, URLs, clipboard permissions
//! or generic commands. The price window cannot read pins or upload images.
use campfire_protocol::{
    directory,
    pins::{
        BAD_IMAGE, OFFLINE, Operation, PinState, Reply, STALE, exchange, rgba_len, valid_scope,
    },
};
use tauri::{
    WebviewWindow,
    ipc::{InvokeBody, Request, Response},
};

fn trusted(window: &WebviewWindow, scope: &str) -> Result<(), String> {
    if window.label() != "main" {
        return Err(OFFLINE.into());
    }
    if !valid_scope(scope) {
        return Err(STALE.into());
    }
    Ok(())
}

async fn send(
    scope: String,
    op: Operation,
    anchor: Option<[i32; 2]>,
    rgba: Vec<u8>,
) -> Result<(Reply, Vec<u8>), String> {
    let (reply, body) = tauri::async_runtime::spawn_blocking(move || {
        exchange(&directory(), scope, op, anchor, &rgba)
    })
    .await
    .map_err(|_| OFFLINE)?
    .map_err(|_| OFFLINE)?;
    match reply {
        Reply::Error { message } => Err(message),
        other => Ok((other, body)),
    }
}

#[tauri::command]
pub async fn pins_request(
    window: WebviewWindow,
    scope: String,
    op: Operation,
) -> Result<PinState, String> {
    trusted(&window, &scope)?;
    if matches!(op, Operation::Stage { .. } | Operation::Preview { .. }) {
        return Err(OFFLINE.into());
    }
    let anchor = match op {
        Operation::Show { style, .. } | Operation::Edit { style, .. } if style.desktop => {
            let pos = window.outer_position().map_err(|_| OFFLINE)?;
            let size = window.outer_size().map_err(|_| OFFLINE)?;
            Some([
                pos.x + (size.width / 2) as i32,
                pos.y + (size.height / 2) as i32,
            ])
        }
        _ => None,
    };
    match send(scope, op, anchor, Vec::new()).await?.0 {
        Reply::State { state } => Ok(state),
        _ => Err(OFFLINE.into()),
    }
}

#[tauri::command]
pub async fn pins_upload(window: WebviewWindow, request: Request<'_>) -> Result<String, String> {
    let header = |name: &str| {
        request
            .headers()
            .get(name)
            .and_then(|s| s.to_str().ok())
            .ok_or(BAD_IMAGE)
    };
    let scope = header("x-pin-scope")?.to_owned();
    trusted(&window, &scope)?;
    let width = header("x-pin-width")?.parse().map_err(|_| BAD_IMAGE)?;
    let height = header("x-pin-height")?.parse().map_err(|_| BAD_IMAGE)?;
    let rgba = match request.body() {
        InvokeBody::Raw(bytes) if rgba_len(width, height) == Some(bytes.len()) => bytes.clone(),
        _ => return Err(BAD_IMAGE.into()),
    };
    match send(scope, Operation::Stage { width, height }, None, rgba)
        .await?
        .0
    {
        Reply::Staged { image } => Ok(image),
        _ => Err(BAD_IMAGE.into()),
    }
}

#[tauri::command]
pub async fn pins_preview(
    window: WebviewWindow,
    scope: String,
    id: u32,
) -> Result<Response, String> {
    trusted(&window, &scope)?;
    match send(scope, Operation::Preview { id }, None, Vec::new()).await? {
        (Reply::Preview { .. }, bytes) => Ok(Response::new(bytes)),
        _ => Err(BAD_IMAGE.into()),
    }
}
