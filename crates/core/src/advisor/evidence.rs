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
        || raw.contains(char::REPLACEMENT_CHARACTER)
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
    // “韩国服” and “美国服” contain 国服 but are not mainland references.
    // A version number alone never establishes the region.
    let mainland = text.match_indices("国服").any(|(offset, _)| {
        let before = text[..offset].trim_end();
        !before.ends_with(['韩', '美', '泰', '英', '德', '法', '外', '非'])
            && !["不适用", "不适用于", "不支持", "不是"]
                .iter()
                .any(|s| before.ends_with(s))
    });
    let other = [
        "国际服",
        "韩服",
        "韩国服",
        "美服",
        "美国服",
        "台服",
        "日服",
        "欧服",
        "海外服",
    ]
    .iter()
    .any(|s| text.contains(s));
    match (
        known("poe2.qq.com") || mainland || text.contains("腾讯服"),
        known("pathofexile.com") || known("poe.ninja") || other,
    ) {
        (true, false) => "国服线索",
        (false, true) => "国际服参考",
        (true, true) => "涉及多服",
        _ => "区服未核实",
    }
    .into()
}
fn version(word: &str, left: &str, right: &str) -> Option<String> {
    let value = word.strip_prefix(['v', 'V']).unwrap_or(word);
    let num = value
        .strip_suffix(|c: char| c.is_ascii_alphabetic())
        .unwrap_or(value);
    let mut parts = num.split('.');
    let valid = |n: &str| {
        (1..=2).contains(&n.len())
            && (n == "0" || !n.starts_with('0'))
            && n.bytes().all(|b| b.is_ascii_digit())
    };
    if !matches!(parts.next(), Some("0" | "1")) || !valid(parts.next()?) {
        return None;
    }
    let last = parts.next();
    if last.is_some_and(|n| !valid(n)) || parts.next().is_some() {
        return None;
    }
    let left = left.trim_end_matches([' ', ':', '：']);
    let right = right.trim_start();
    if [
        "价格", "售价", "报价", "等级", "物等", "倍率", "尺寸", "规格", "时间", "耗时", "攻速",
    ]
    .iter()
    .any(|s| left.ends_with(s))
        || [
            "神圣石",
            "崇高石",
            "混沌石",
            "%",
            "％",
            "倍",
            "级",
            "秒",
            "分钟",
            "小时",
            "元",
            "万元",
            "毫秒",
            "厘米",
            "米",
            "×",
            "…",
        ]
        .iter()
        .any(|s| right.starts_with(s))
    {
        return None;
    }
    // A two-part decimal needs explicit version context. A complete patch
    // (e.g. 1.0.0b) stands alone. Dates and four-part addresses are not patches.
    if last.is_none()
        && (num != value
            || (value == word
                && !["版本", "版本为", "补丁", "赛季", "版号"]
                    .iter()
                    .any(|s| left.ends_with(s))
                && !["版", "补丁", "赛季"].iter().any(|s| right.starts_with(s))))
    {
        return None;
    }
    Some(value.to_ascii_lowercase())
}
fn patch(title: &str, summary: &str) -> String {
    let mut versions = Vec::new();
    let boundary = |c: char| !c.is_ascii_alphanumeric() && c != '.';
    // Never link a bare price at the end of a title to a cue in its summary.
    for text in [title, summary] {
        let mut index = 0;
        for part in text.split_inclusive(boundary) {
            let start = index;
            index += part.len();
            let word = part.trim_end_matches(boundary).trim_end_matches('.');
            if word.contains('.')
                && let Some(v) = version(word, &text[..start], &text[start + word.len()..])
                && !versions.contains(&v)
            {
                if versions.len() == 3 {
                    return format!("提及 {} 等", versions.join("、"));
                }
                versions.push(v);
            }
        }
    }
    if versions.is_empty() {
        "版本未标".into()
    } else {
        format!("提及 {}", versions.join("、"))
    }
}
fn compact(text: &str, max: usize) -> String {
    let clean = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if clean.chars().count() > max {
        clean.chars().take(max - 1).chain(['…']).collect()
    } else {
        clean
    }
}
fn source(row: &Value) -> Option<Source> {
    let (url, domain) = safe_url(row["url"].as_str()?)?;
    let raw_title = row["title"].as_str()?;
    let raw = row["summary"]
        .as_str()
        .filter(|t| !t.trim().is_empty())
        .or_else(|| row["snippet"].as_str())?;
    if [raw_title, raw]
        .iter()
        .any(|s| s.trim().is_empty() || s.contains(char::REPLACEMENT_CHARACTER) || dangerous(s))
    {
        return None;
    }
    let title = compact(raw_title, 78);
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
    let patch = patch(&title, &excerpt);
    Some(Source {
        id: nonce().ok()?,
        region: region(&domain, &text),
        patch,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample(title: &str, summary: &str) -> Value {
        json!({"title":title,"summary":summary,"url":"https://guide.example.com/item"})
    }

    #[test]
    fn version_and_region_are_independent_hints() {
        for (title, summary, region, patch) in [
            ("国服 1.0 赛季攻略", "刷图用", "国服线索", "提及 1.0"),
            ("国服 1.0.0 赛季", "说明", "国服线索", "提及 1.0.0"),
            ("v1.0.0b 补丁", "国服", "国服线索", "提及 1.0.0b"),
            (
                "国际服 0.5.0 与国服 1.0.0 对照",
                "混合资料",
                "涉及多服",
                "提及 0.5.0、1.0.0",
            ),
            ("2027年01月01日 12345", "无标记", "区服未核实", "版本未标"),
            ("装备倍率 1.0 倍", "不标版本", "区服未核实", "版本未标"),
            ("1.0 神圣石价格", "未标版本", "区服未核实", "版本未标"),
            ("国际服攻略 0.5.0", "首领", "国际服参考", "提及 0.5.0"),
            (
                "国际服 射手改动",
                "腾讯服 1.0.0b 对照",
                "涉及多服",
                "提及 1.0.0b",
            ),
            ("2026.12.01 数据整理", "资料", "区服未核实", "版本未标"),
            (
                "国服 1.0.0b 与 0.5.0 总结",
                "国际服数据",
                "涉及多服",
                "提及 1.0.0b、0.5.0",
            ),
            ("国服", "版本 1.0", "国服线索", "提及 1.0"),
            ("未确认服区", "装备分值 0.5", "区服未核实", "版本未标"),
            ("首领", "本次版本为 1.0.1", "区服未核实", "提及 1.0.1"),
            ("PoE2 0.5.0b 资料", "无后续", "区服未核实", "提及 0.5.0b"),
            ("韩国服 1.0.0", "版本 1.0.0", "国际服参考", "提及 1.0.0"),
            ("装备 1.0", "版本对照", "区服未核实", "版本未标"),
            (
                "国服与国际服",
                "V1.0.0B / 1.0.0b",
                "涉及多服",
                "提及 1.0.0b",
            ),
        ] {
            let s = source(&sample(title, summary)).unwrap();
            assert_eq!(
                (&*s.region, &*s.patch),
                (region, patch),
                "{title} / {summary}"
            );
        }
    }
    #[test]
    fn numbers_and_specs_are_not_patches() {
        for title in [
            "20:30:42",
            "1.0",
            "2026.1.01",
            "角色等级 90",
            "1.0.0.1",
            "1.00.0",
            "国服 1.0 神圣石",
            "版本 1.0 秒",
            "国服 1.0 倍伤害",
            "攻速 0.5/s",
            "成交价 0.5 崇高石",
            "1.0.0mm",
            "尺寸 1.0.0",
            "1.0.0%",
            "2.0×1.0",
            "1.0.0 秒",
            "1.0.0万元",
            "等级：1.0.0",
            "1.0.0级",
            "x1.0.0b",
        ] {
            let s = source(&sample(title, "资料")).unwrap();
            assert_eq!(s.patch, "版本未标", "{title}");
        }
    }
    #[test]
    fn garbled_sources_are_skipped_and_long_sources_remain_bounded() {
        assert!(source(&sample("错误\u{fffd}", "正常")).is_none());
        assert!(source(&sample("标题", "乱码\u{fffd}")).is_none());
        assert!(source(&sample(&format!("{}密钥", "合成".repeat(80)), "摘要")).is_none());
        let s = source(&sample(&"合成".repeat(900), &"模拟".repeat(900))).unwrap();
        assert!(s.title.chars().count() <= 78 && s.excerpt.chars().count() <= 420);
        assert!(s.title.ends_with('…') && s.excerpt.ends_with('…'));
        assert!(parse(r#"{"type":"text","results":[{"title":"\ud800"}]}"#).is_err());
    }
}
