//! POE Currency Watch documents these two anonymous endpoints at
//! https://poecurrency.top/api.html. Personal, non-commercial use only.
//! Fetch the same aggregate for every user. Never accept a URL, item or credentials.
use serde_json::{Value, json};
use std::{
    io::Read,
    process::{Command, Stdio},
    sync::Mutex,
    time::{Duration, Instant},
};

const SEASONS: &str = "https://poecurrency.top/api/season_list?version=poe2";
const SUMMARY: &str = "https://poecurrency.top/api/summary?version=2";
const INVALID: &str = "国服行情格式异常，请稍后再试或在游戏内核价。";
const OFFLINE: &str = "暂时无法连接国服通货站，请检查网络或在游戏内核价。";
const BUSY: &str = "通货行情正在更新，请稍后再试。";
const MAX_BYTES: u64 = 2 * 1024 * 1024;
type Board = Result<Value, &'static str>;

#[tauri::command]
pub async fn currency_board() -> Result<Value, String> {
    static CACHE: Mutex<Option<(Instant, Board)>> = Mutex::new(None);
    tauri::async_runtime::spawn_blocking(|| {
        let mut cache = CACHE.try_lock().map_err(|_| BUSY)?;
        cached(&mut cache, load)
    })
    .await
    .map_err(|_| OFFLINE)?
    .map_err(str::to_owned)
}

fn cached(cache: &mut Option<(Instant, Board)>, fetch: impl FnOnce() -> Board) -> Board {
    if let Some((time, board)) = cache {
        let seconds = if board.is_ok() { 3600 } else { 10 };
        if time.elapsed() < Duration::from_secs(seconds) {
            return board.clone().map(|mut data| {
                data["cached"] = Value::Bool(true);
                data
            });
        }
    }
    let board = fetch();
    *cache = Some((Instant::now(), board.clone()));
    board
}

fn load() -> Board {
    let seasons = get(SEASONS)?;
    let season = current_season(&seasons)?;
    parse_board(season, &get(SUMMARY)?)
}

fn current_season(seasons: &Value) -> Result<&str, &'static str> {
    // The service defaults to its first listed season when the season parameter
    // is absent. Never substitute a historical league or the PoE1 default.
    seasons[0]
        .as_str()
        .filter(|s| {
            !s.is_empty()
                && s.len() < 90
                && s.chars().all(|c| c.is_alphanumeric() || "._- ".contains(c))
        })
        .ok_or("无法核实国服当前赛季，暂不报价。")
}

fn price(v: &Value) -> Option<f64> {
    v.as_f64().filter(|p| p.is_finite() && *p > 0.)
}

fn parse_board(season: &str, summary: &Value) -> Board {
    let mut rows = Vec::new();
    for group in summary.as_array().ok_or(INVALID)? {
        for item in group["items"].as_array().ok_or(INVALID)? {
            let name = item["item_name"].as_str().unwrap_or_default().trim();
            let english = item["engname"].as_str().unwrap_or_default().trim();
            let at = item["latest_datetime"].as_str().unwrap_or_default();
            let unit = item["currency_unit"].as_str().unwrap_or_default();
            if name.is_empty()
                || name.len() > 240
                || english.len() > 160
                || at.len() > 32
                || !matches!(unit, "e" | "d" | "c")
            {
                continue;
            }
            let buy = price(&item["latest_buy1"]);
            let sell = price(&item["latest_sell1"]);
            let suspect =
                item["error"].as_bool() != Some(false) || buy.zip(sell).is_some_and(|(b, s)| b < s);
            rows.push(json!({
                "name": name, "english": english, "at": at, "unit": unit, "suspect": suspect,
                "buy": buy, "sell": sell,
            }));
        }
    }
    if rows.is_empty() {
        return Err("本赛季还没有国服通货数据，请稍后再试。");
    }
    Ok(json!({"season": season, "cached": false, "rows": rows}))
}

fn get(url: &'static str) -> Board {
    #[cfg(windows)]
    let mut cmd = {
        use std::os::windows::process::CommandExt;
        let system = std::env::var_os("SystemRoot").ok_or(OFFLINE)?;
        let mut command = Command::new(std::path::Path::new(&system).join("System32/curl.exe"));
        command.creation_flags(0x08000000);
        command
    };
    #[cfg(not(windows))]
    let mut cmd = Command::new("curl");
    let mut child = cmd
        .args([
            "-q",
            "--silent",
            "--noproxy",
            "*",
            "--proto",
            "=https",
            "--no-location",
            "--max-redirs",
            "0",
            "--connect-timeout",
            "3",
            "--max-time",
            "7",
            "--max-filesize",
            &MAX_BYTES.to_string(),
            "--user-agent",
            "Campfire-price/1.0",
            "--write-out",
            "\n%{http_code}",
            "--url",
            url,
        ])
        .env_remove("SSLKEYLOGFILE")
        .env_remove("QLOGDIR")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| OFFLINE)?;
    let mut bytes = Vec::new();
    let result = child
        .stdout
        .take()
        .ok_or(OFFLINE)?
        .take(MAX_BYTES + 5)
        .read_to_end(&mut bytes);
    if result.is_err() || bytes.len() > MAX_BYTES as usize + 4 {
        let _ = child.kill();
        let _ = child.wait();
        return Err(INVALID);
    }
    match child.wait().map_err(|_| OFFLINE)?.code() {
        Some(0) => decode(&bytes),
        Some(28) => Err("国服行情请求超时，请稍后再试。"),
        _ => Err(OFFLINE),
    }
}

fn decode(bytes: &[u8]) -> Board {
    let mut parts = bytes.rsplitn(2, |&b| b == b'\n');
    match parts.next() {
        Some(b"200") => serde_json::from_slice(parts.next().ok_or(INVALID)?).map_err(|_| INVALID),
        Some(b"429") => Err("通货站当前请求较多，请稍后再试。"),
        _ => Err(OFFLINE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_season_transport_and_untrusted_data() {
        assert_eq!(
            current_season(&json!(["new_league", "old"])),
            Ok("new_league")
        );
        for v in [
            json!([]),
            json!([null]),
            json!([{}]),
            json!([""]),
            json!(["<html>"]),
        ] {
            assert!(current_season(&v).is_err());
        }
        for response in [&b"[]\n302"[..], b"{} catch\n200", b"[]\n429", b"[]\n401"] {
            assert!(decode(response).is_err());
        }
        assert_eq!(decode(b"[]\n200"), Ok(json!([])));
        for v in [
            json!([]),
            json!({"items":[]}),
            json!([{}]),
            json!([{"items":[null]}]),
        ] {
            assert!(parse_board("league", &v).is_err());
        }
    }

    #[test]
    fn keeps_only_price_fields_and_preserves_partial_sides() {
        let rows = json!([{"items":[
            {"item_name":"甲", "currency_unit":"e", "latest_buy1":9, "latest_sell1":0, "error":false,
             "item_icon":"https://example.invalid", "latest_datetime":"2020-10-11 00:00:00"},
            {"item_name":"乙", "currency_unit":"d", "latest_buy1":2, "latest_sell1":5, "error":false},
            {"item_name":"丙", "currency_unit":"e", "latest_buy1":3, "latest_sell1":1, "error":true},
            {"item_name":"丁", "currency_unit":"usd", "latest_buy1":3},
            {"item_name":"戊", "currency_unit":"e", "latest_buy1":-2, "latest_sell1":"1"}
        ]}]);
        let board = parse_board("league", &rows).unwrap();
        assert_eq!(board["rows"].as_array().unwrap().len(), 4);
        assert_eq!(
            board["rows"][0],
            json!({
                "name":"甲", "english":"", "unit":"e", "at":"2020-10-11 00:00:00",
                "buy":9., "sell":null, "suspect":false
            })
        );
        assert_eq!(board["rows"][1]["suspect"], true);
        assert_eq!(board["rows"][2]["suspect"], true);
        assert!(board["rows"][3]["buy"].is_null() && board["rows"][3]["sell"].is_null());
    }

    #[test]
    fn cache_never_relabels_old_quotes_as_live() {
        let mut cache = None;
        let board = json!({"cached":false,"season":"new"});
        assert_eq!(cached(&mut cache, || Ok(board.clone())), Ok(board));
        assert_eq!(
            cached(&mut cache, || unreachable!()).unwrap()["cached"],
            true
        );
        cache.as_mut().unwrap().0 -= Duration::from_secs(3601);
        assert_eq!(cached(&mut cache, || Err(OFFLINE)), Err(OFFLINE));
        assert_eq!(cached(&mut cache, || unreachable!()), Err(OFFLINE));
    }

    #[test]
    #[ignore = "manual anonymous public request only"]
    fn anonymous_live_board() {
        let board = load().unwrap();
        let rows = board["rows"].as_array().unwrap();
        assert!(rows.iter().any(|row| row["name"] == "神圣石"));
        eprintln!(
            "season={} rows={} valid_two_sided={}",
            board["season"],
            rows.len(),
            rows.iter()
                .filter(|r| r["suspect"] == false && r["buy"].is_number() && r["sell"].is_number())
                .count()
        );
    }
}
