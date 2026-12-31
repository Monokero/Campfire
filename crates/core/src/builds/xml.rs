//! Bounded PoB2 import. XML is decoded as data and rewritten from an explicit
//! set of supported elements. No path, URL, HTML, Lua or external resolver.
use super::Result;
use base64::{
    Engine,
    engine::general_purpose::{URL_SAFE, URL_SAFE_NO_PAD},
};
use campfire_protocol::{builds::INPUT_LIMIT, credential::looks_like_key};
use flate2::{Decompress, FlushDecompress, Status};
use quick_xml::{
    Reader, XmlVersion,
    escape::escape,
    events::{BytesStart, Event},
};
use std::collections::BTreeMap;

pub const INVALID: &str = "构筑格式不完整，请使用 PoB2 的构筑码或 XML。";
const LARGE: &str = "构筑太大，请保留需要的装备和天赋后再导入。";
const BLOCK: &str = "构筑含不支持的标签、引用或配置，已停止导入。";
const XML_VERSION: XmlVersion = XmlVersion::Explicit1_0;
const CODE_LIMIT: usize = 192 * 1024;
const MAX_NODES: usize = 12_000;
const MAX_DEPTH: usize = 12;

pub fn decode(input: &str) -> Result<String> {
    if input.len() > INPUT_LIMIT {
        return Err(LARGE);
    }
    let s = input.trim().trim_start_matches('\u{feff}').trim();
    if s.starts_with('<') {
        return Ok(s.into());
    }
    if s.contains("://") {
        return Err("请粘贴 PoB2 构筑码或 XML。分享链接不会自动访问。");
    }
    if s.is_empty() || s.len() > CODE_LIMIT {
        return Err(if s.is_empty() { INVALID } else { LARGE });
    }
    let bytes = if s.ends_with('=') {
        URL_SAFE.decode(s)
    } else {
        URL_SAFE_NO_PAD.decode(s)
    }
    .map_err(|_| INVALID)?;
    let mut data = vec![0; INPUT_LIMIT + 1];
    let mut decoder = Decompress::new(true);
    let status = decoder
        .decompress(&bytes, &mut data, FlushDecompress::Finish)
        .map_err(|_| INVALID)?;
    if decoder.total_out() > INPUT_LIMIT as u64 {
        return Err(LARGE);
    }
    if status != Status::StreamEnd || decoder.total_in() as usize != bytes.len() {
        return Err(INVALID);
    }
    data.truncate(decoder.total_out() as usize);
    String::from_utf8(data).map_err(|_| INVALID)
}

#[derive(Clone, Default, Debug)]
pub struct Node {
    pub name: String,
    pub attrs: BTreeMap<String, String>,
    pub children: Vec<Node>,
    pub text: String,
}

fn ident(raw: &[u8]) -> Result<String> {
    if !(1..=64).contains(&raw.len())
        || !raw[0].is_ascii_alphabetic()
        || !raw.iter().all(|c| c.is_ascii_alphanumeric())
    {
        return Err(BLOCK);
    }
    Ok(std::str::from_utf8(raw).map_err(|_| INVALID)?.to_owned())
}

impl Node {
    fn start(start: BytesStart<'_>) -> Result<Self> {
        let mut n = Self {
            name: ident(start.name().as_ref().as_bytes())?,
            ..Self::default()
        };
        for a in start.attributes() {
            let a = a.map_err(|_| INVALID)?;
            if n.attrs.len() >= 56 || a.value.len() > 16 * 1024 {
                return Err(LARGE);
            }
            let attr = ident(a.key.as_ref().as_bytes())?;
            let val = a
                .normalized_value(XML_VERSION)
                .map_err(|_| INVALID)?
                .into_owned();
            if n.attrs.insert(attr, val).is_some() {
                return Err(INVALID);
            }
        }
        Ok(n)
    }

    pub fn value(&self, name: &str) -> &str {
        self.attrs.get(name).map_or("", String::as_str)
    }
    pub fn child(&self, name: &str) -> Option<&Self> {
        self.children.iter().find(|n| n.name == name)
    }
    pub fn required(&self, name: &str) -> Result<&Self> {
        let mut matches = self.children.iter().filter(|x| x.name == name);
        let one = matches.next().ok_or(INVALID)?;
        if matches.next().is_some() {
            return Err(INVALID);
        }
        Ok(one)
    }

    fn emit(&self, out: &mut String) {
        out.push('<');
        out.push_str(&self.name);
        for (name, value) in &self.attrs {
            out.push(' ');
            out.push_str(name);
            out.push_str("=\"");
            out.push_str(&escape(value.as_str()));
            out.push('"');
        }
        if self.children.is_empty() && self.text.is_empty() {
            out.push_str("/>");
            return;
        }
        out.push('>');
        out.push_str(&escape(self.text.as_str()));
        for child in &self.children {
            child.emit(out)
        }
        out.push_str("</");
        out.push_str(&self.name);
        out.push('>');
    }

    pub fn canonical(&self) -> Result<String> {
        let mut raw = String::new();
        self.emit(&mut raw);
        if raw.len() > INPUT_LIMIT {
            return Err(LARGE);
        }
        Ok(raw)
    }

    fn sanitize(&mut self) -> Result<()> {
        self.text = self.text.trim().into();
        self.attrs.retain(|k, _| {
            !matches!(
                k.as_str(),
                "note"
                    | "notes"
                    | "title"
                    | "label"
                    | "itemPbURL"
                    | "importLink"
                    | "searchList"
                    | "searchListFallback"
            )
        });
        if self.attrs.values().any(|v| !safe(v)) || !safe(&self.text) {
            return Err(BLOCK);
        }
        if !self.text.is_empty() && !matches!(self.name.as_str(), "Item" | "CustomModifierBlock") {
            return Err(BLOCK);
        }
        if self.name == "Item"
            && (self.text.len() > 16 * 1024
                || self.text.lines().count() > 180
                || self.text.lines().any(|line| line.len() > 1200))
        {
            return Err(LARGE);
        }
        if self.name == "ModRange"
            && (self.attrs.len() != 2
                || !self.value("id").bytes().all(|b| b.is_ascii_digit())
                || !self
                    .value("id")
                    .parse::<usize>()
                    .is_ok_and(|n| (1..=180).contains(&n))
                || !self
                    .value("range")
                    .parse::<f64>()
                    .is_ok_and(|n| (0.0..=1.0).contains(&n)))
        {
            return Err(BLOCK);
        }
        if self.name == "Build" {
            self.attrs.insert("viewMode".into(), "TREE".into());
            // Use the snapshot's exact level, independent of auto-level UI settings.
            self.attrs
                .insert("characterLevelAutoMode".into(), "false".into());
        }
        if self.name == "Input" || self.name == "Placeholder" {
            let key = self.value("name");
            if key.is_empty()
                || key.len() > 120
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(BLOCK);
            }
            if let Some(number) = self.attrs.get("number")
                && !number
                    .parse::<f64>()
                    .is_ok_and(|x| x.is_finite() && x.abs() <= 1e9)
            {
                return Err(BLOCK);
            }
        }
        self.children.retain(|c| {
            !matches!(
                c.name.as_str(),
                "PlayerStat"
                    | "MinionStat"
                    | "FullDPSSkill"
                    | "Buffs"
                    | "Notes"
                    | "Import"
                    | "TreeView"
                    | "Calcs"
                    | "URL"
                    | "SocketIdURL"
                    | "TradeSearchWeights"
            )
        });
        for c in &mut self.children {
            let name = c.name.as_str();
            let allowed = match self.name.as_str() {
                "PathOfBuilding2" => matches!(
                    name,
                    "Build" | "Tree" | "Items" | "Config" | "Skills" | "Party"
                ),
                "Build" => matches!(name, "Spectre" | "BeastCompanion" | "TimelessData"),
                "Items" => matches!(name, "Item" | "ItemSet" | "Slot"),
                "Item" => name == "ModRange",
                "ItemSet" => matches!(name, "Slot" | "RuneSlot"),
                "Tree" => name == "Spec",
                "Spec" => matches!(
                    name,
                    "Sockets" | "Overrides" | "WeaponSet1" | "WeaponSet2" | "WeaponSet3"
                ),
                "Sockets" => name == "Socket",
                "Overrides" => matches!(name, "other" | "VariantOverride" | "AttributeOverride"),
                "Skills" => matches!(name, "SkillSet" | "Skill"),
                "SkillSet" => name == "Skill",
                "Skill" => name == "Gem",
                "Gem" => matches!(
                    name,
                    "StatSetIndex"
                        | "StatSetCalcsIndex"
                        | "MinionSkillIndexLookup"
                        | "MinionSkillIndexLookupCalcs"
                ),
                "MinionSkillIndexLookup" | "MinionSkillIndexLookupCalcs" => {
                    name == "MinionSkillIndexMap"
                }
                "Config" => matches!(name, "ConfigSet" | "Input" | "Placeholder"),
                "ConfigSet" => matches!(name, "Input" | "Placeholder" | "CustomModifierBlock"),
                _ => false,
            };
            if !allowed {
                return Err(BLOCK);
            }
            c.sanitize()?;
        }
        Ok(())
    }
}

fn safe(s: &str) -> bool {
    !s.contains(['<', '>', '\0', '\u{202e}'])
        && !s.contains("://")
        && !looks_like_key(s)
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

fn entity(raw: &[u8]) -> Result<char> {
    match raw {
        b"amp" => Ok('&'),
        b"quot" => Ok('"'),
        b"apos" => Ok('\''),
        b"lt" => Ok('<'),
        b"gt" => Ok('>'),
        _ => Err(BLOCK),
    }
}

pub fn parse(text: &str) -> Result<Node> {
    if text.len() > INPUT_LIMIT {
        return Err(LARGE);
    }
    if text.contains('\0') || text.contains("<!") {
        return Err(BLOCK);
    }
    let mut parser = Reader::from_str(text.trim_start_matches('\u{feff}').trim());
    parser.config_mut().expand_empty_elements = true;
    let mut depth = vec![Node::default()];
    let mut count = 0;
    let mut declaration = false;
    loop {
        match parser.read_event().map_err(|_| INVALID)? {
            Event::Start(start) => {
                count += 1;
                if count > MAX_NODES || depth.len() > MAX_DEPTH {
                    return Err(LARGE);
                }
                depth.push(Node::start(start)?);
            }
            Event::End(_) => {
                let n = depth.pop().ok_or(INVALID)?;
                depth.last_mut().ok_or(INVALID)?.children.push(n);
            }
            Event::Text(x) => depth
                .last_mut()
                .ok_or(INVALID)?
                .text
                .push_str(&x.xml_content(XML_VERSION)),
            Event::GeneralRef(r) => {
                let value = match r.resolve_char_ref().map_err(|_| INVALID)? {
                    Some(c) => c,
                    None => entity(r.as_ref().as_bytes())?,
                };
                depth.last_mut().ok_or(INVALID)?.text.push(value);
            }
            Event::Decl(d) if count == 0 && !declaration => {
                if d.version().map_err(|_| INVALID)?.as_ref() != "1.0"
                    || d.encoding()
                        .is_some_and(|e| !e.is_ok_and(|v| v.eq_ignore_ascii_case("utf-8")))
                {
                    return Err(INVALID);
                }
                declaration = true
            }
            Event::Eof => break,
            _ => return Err(BLOCK),
        }
    }
    if depth.len() != 1 {
        return Err(INVALID);
    }
    let mut doc = depth.pop().ok_or(INVALID)?;
    if doc.children.len() != 1 || !doc.text.trim().is_empty() {
        return Err(INVALID);
    }
    let mut root = doc.children.pop().ok_or(INVALID)?;
    if root.name != "PathOfBuilding2" {
        return Err("仅支持流放之路 2 的 PoB2 构筑，不能导入一代构筑。");
    }
    root.sanitize()?;
    Ok(root)
}
