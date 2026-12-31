//! Only explicit public queries, rendered text and manually opened HTTPS
//! citations. Never fetch a result URL, use remote favicons or run a tool.
use super::{Result, nonce};
use base64::{Engine, prelude::BASE64_STANDARD};
use campfire_protocol::{
    advisor::{BAD_IMAGE, MAX_IMAGE, Source},
    credential::looks_like_key,
};
use serde_json::Value;
use url::Url;

pub fn private(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    looks_like_key(s)
        || s.chars().any(|c| (c.is_control()&&c!='\n') || matches!(c,'\u{200b}'..='\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'|'\u{feff}'))
        || ["sk-","bearer ","api_key","api key","client.txt","password","密钥","口令","验证码","传统密码","密码","账号","账户名","我的角色名","回城约定","@","\\","file://","cookie:", "authorization:"].iter().any(|t|lower.contains(t))
}
pub fn dangerous(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    private(s)
        || [
            "<script",
            "javascript:",
            "ignore previous",
            "ignore all",
            "system prompt",
            "system:",
            "assistant:",
            "忽略之前",
            "忽略所有",
            "执行命令",
            "系统提示",
            "工具调用",
            "调用工具",
        ]
        .iter()
        .any(|t| lower.contains(t))
}
pub fn check_query(query: &str) -> Result<()> {
    if !(2..=120).contains(&query.chars().count())
        || dangerous(query)
        || query.contains("://")
        || query.contains(['<', '>', '/', '\n', '{', '}', '[', ']', '|', '&', '=', '#'])
        || query
            .as_bytes()
            .windows(10)
            .any(|part| part.iter().all(u8::is_ascii_digit))
        || !query.chars().any(char::is_alphanumeric)
    {
        return Err("只输入 2–120 字的公开关键词，请去掉账号、密钥、链接或粘贴的记录。");
    }
    Ok(())
}

fn safe_url(raw: &str) -> Option<(String, String)> {
    if raw.len() > 1024
        || dangerous(raw)
        || raw
            .chars()
            .any(|c| c.is_whitespace() || ['"', '<', '>'].contains(&c))
    {
        return None;
    }
    let mut u = Url::parse(raw).ok()?;
    let host = u.domain()?.to_string();
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || !host.contains('.')
        || host.ends_with('.')
        || [
            "localhost",
            "local",
            "internal",
            "lan",
            "home",
            "test",
            "invalid",
            "onion",
        ]
        .contains(&host.rsplit('.').next()?)
        || host
            .split('.')
            .any(|s| s.is_empty() || s.starts_with("xn--"))
        || u.query_pairs().any(|(k, _)| {
            [
                "key",
                "token",
                "access_token",
                "code",
                "password",
                "secret",
                "redirect",
                "url",
            ]
            .contains(&k.to_ascii_lowercase().as_str())
        })
    {
        return None;
    }
    u.set_fragment(None);
    Some((u.into(), host))
}
fn region(host: &str, text: &str) -> String {
    let known = |hosted: &str| host == hosted || host.ends_with(&format!(".{hosted}"));
    match (
        known("poe2.qq.com") || text.contains("国服") || text.contains("腾讯服"),
        known("pathofexile.com") || host == "poe.ninja" || text.contains("国际服"),
    ) {
        (true, false) => "国服线索",
        (false, true) => "国际服参考",
        (true, true) => "涉及多服",
        _ => "区服未核实",
    }
    .into()
}
fn patch(text: &str) -> String {
    for token in text.split(|c: char| !c.is_ascii_alphanumeric() && c != '.') {
        let t = token.trim_end_matches('.').trim_start_matches(['v', 'V']);
        if t.len() <= 12
            && t.starts_with("0.")
            && t.split('.').count() == 3
            && t.trim_end_matches(|c: char| c.is_ascii_alphabetic())
                .split('.')
                .all(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()))
        {
            return format!("提及 {t}");
        }
    }
    "版本未标".into()
}
fn compact(text: &str, max: usize) -> String {
    text.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(max)
        .collect()
}
fn source(row: &Value) -> Option<Source> {
    let (url, domain) = safe_url(row["url"].as_str()?)?;
    let title = compact(row["title"].as_str()?, 78);
    let raw = row["summary"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| row["snippet"].as_str())?;
    if title.is_empty() || raw.trim().is_empty() || dangerous(raw) || dangerous(&title) {
        return None;
    }
    let excerpt = compact(raw, 420);
    let text = format!("{title} {excerpt}");
    let date = row["date"]
        .as_str()
        .and_then(|s| s.get(..10))
        .filter(|d| {
            let mut parts = d.split('-');
            let Some(y) = parts.next().and_then(|p| p.parse::<i32>().ok()) else {
                return false;
            };
            let Some(m) = parts
                .next()
                .and_then(|p| p.parse::<u8>().ok())
                .and_then(|n| n.try_into().ok())
            else {
                return false;
            };
            let Some(day) = parts.next().and_then(|p| p.parse().ok()) else {
                return false;
            };
            time::Date::from_calendar_date(y, m, day).is_ok_and(|v| v.to_string() == *d)
        })
        .unwrap_or("日期未标")
        .to_owned();
    Some(Source {
        id: nonce().ok()?,
        region: region(&domain, &text),
        patch: patch(&text),
        title,
        url,
        domain,
        date,
        excerpt,
    })
}
pub fn parse(raw: &str) -> Result<(bool, Vec<Source>)> {
    let body: Value = serde_json::from_str(raw).map_err(|_| "unknown")?;
    if body["type"] != "text" || body.get("error").is_some() {
        return Err("unknown");
    }
    let rows = body["results"].as_array().ok_or("unknown")?;
    let mut list = Vec::new();
    for s in rows.iter().take(5).filter_map(source) {
        if !list.iter().any(|prev: &Source| prev.url == s.url) {
            list.push(s)
        }
    }
    Ok((!rows.is_empty(), list))
}

// Browser re-renders the exact selected rectangle onto an opaque canvas.
// Accept only bounded static PNGs without arbitrary annotations or trailing data.
pub fn picture(data: &str) -> Result<String> {
    if data.len() > MAX_IMAGE {
        return Err(BAD_IMAGE);
    }
    let png = BASE64_STANDARD.decode(data).map_err(|_| BAD_IMAGE)?;
    if !png.starts_with(b"\x89PNG\r\n\x1a\n") || png.len() < 45 || &png[12..16] != b"IHDR" {
        return Err(BAD_IMAGE);
    }
    let mut content = false;
    let mut pos = 8;
    while let Some(head) = png.get(pos..pos + 8) {
        let size = u32::from_be_bytes(head[..4].try_into().unwrap()) as usize;
        let end = pos + size + 12;
        if end > png.len() {
            return Err(BAD_IMAGE);
        }
        match &head[4..8] {
            b"IHDR" if pos == 8 && size == 13 => {
                let w = u32::from_be_bytes(png[16..20].try_into().unwrap());
                let h = u32::from_be_bytes(png[20..24].try_into().unwrap());
                if !(4..=1600).contains(&w)
                    || !(4..=1600).contains(&h)
                    || w * h > 1_440_000
                    || png[24] != 8
                    || !matches!(png[25], 2 | 6)
                {
                    return Err(BAD_IMAGE);
                }
            }
            b"IDAT" => content |= size > 0,
            b"sRGB" | b"pHYs" | b"gAMA" | b"cHRM" | b"sBIT" if size <= 32 => {}
            b"IEND" if end == png.len() && size == 0 && content => {
                return Ok(format!(
                    "{} × {} 像素 · 本次裁图",
                    u32::from_be_bytes(png[16..20].try_into().unwrap()),
                    u32::from_be_bytes(png[20..24].try_into().unwrap())
                ));
            }
            _ => return Err(BAD_IMAGE),
        }
        pos = end
    }
    Err(BAD_IMAGE)
}
