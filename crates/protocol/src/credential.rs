//! A credential never travels in a regular action as a plaintext string.
//! The authenticated daemon sees only a per-user DPAPI envelope for its data directory.
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Serialize, Deserialize)]
pub struct Info {
    pub enabled: bool,
    pub saved: bool,
    pub status: String,
    // Absence identifies an older background process.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<bool>,
    #[serde(default, rename = "contextSaveError")]
    pub context_save_error: bool,
    #[serde(default, rename = "contextTurns")]
    pub context_turns: usize,
    #[serde(default, rename = "contextHint")]
    pub context_hint: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Operation {
    Test,
    Enable,
    EnableAuto,
    EnableContext,
    EnableAutoContext,
    Delete,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Change {
    pub operation: Operation,
    pub sealed: Vec<u8>,
}

impl std::fmt::Debug for Change {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Change")
            .field("operation", &self.operation)
            .finish_non_exhaustive()
    }
}

pub fn valid(key: &str) -> bool {
    (16..=256).contains(&key.len())
        && key.starts_with("sk-")
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn looks_like_key(text: &str) -> bool {
    text.as_bytes().windows(11).any(|part| {
        part[..3].eq_ignore_ascii_case(b"sk-")
            && part[3..]
                .iter()
                .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
    })
}

impl Change {
    pub fn new(operation: &str, key: &str) -> Result<Self, &'static str> {
        let operation = match operation {
            "test" => Operation::Test,
            "enable" => Operation::Enable,
            "enable_auto" => Operation::EnableAuto,
            "enable_context" => Operation::EnableContext,
            "enable_auto_context" => Operation::EnableAutoContext,
            "delete" => Operation::Delete,
            _ => return Err("未知设置。"),
        };
        let key = key.trim();
        let sealed = if key.is_empty() || matches!(operation, Operation::Delete) {
            Vec::new()
        } else if valid(key) {
            transform(key.as_bytes(), &super::directory(), true)
                .ok_or("Windows 未能加密密钥，请检查本机账户。")?
        } else {
            return Err("请填写完整的 DeepSeek API Key，以 sk- 开头且不含空格。");
        };
        Ok(Self { operation, sealed })
    }
}

pub fn open(blob: &[u8], directory: &Path) -> Option<String> {
    if blob.is_empty() || blob.len() > 1024 {
        return None;
    }
    let key = String::from_utf8(transform(blob, directory, false)?).ok()?;
    valid(&key).then_some(key)
}

#[cfg(not(windows))]
fn transform(_: &[u8], _: &Path, _: bool) -> Option<Vec<u8>> {
    None
}

#[cfg(windows)]
fn transform(bytes: &[u8], directory: &Path, seal: bool) -> Option<Vec<u8>> {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::LocalFree,
        Security::Cryptography::{
            CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
        },
    };
    let mut context = b"Campfire.DeepSeek.v1\0".to_vec();
    context.extend_from_slice(directory.as_os_str().as_encoded_bytes());
    let blob = |s: &[u8]| CRYPT_INTEGER_BLOB {
        cbData: s.len() as u32,
        pbData: s.as_ptr().cast_mut(),
    };
    let data = blob(bytes);
    let extra = blob(&context);
    let mut result = CRYPT_INTEGER_BLOB::default();
    // SAFETY: data and entropy are immutable for both calls. No UI or machine-wide
    // sharing. DPAPI owns the result allocation until LocalFree.
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &data,
                null(),
                &extra,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                &extra,
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut result,
            )
        };
        if ok == 0 || result.pbData.is_null() {
            return None;
        }
        let raw = std::slice::from_raw_parts_mut(result.pbData, result.cbData as usize);
        let copy = raw.to_vec();
        for b in raw {
            std::ptr::write_volatile(b, 0);
        }
        LocalFree(result.pbData.cast());
        Some(copy)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_line_breaks_and_masks_pastes() {
        assert!(!valid("sk-test-abcde\nInjected: header"));
        assert!(looks_like_key("复制 sk-test-0123456789 到这里"));
        assert!(looks_like_key("sk-test-sk-only-sk-fake"));
        assert!(!looks_like_key("帮我查一下克斯"));
    }
    #[cfg(windows)]
    #[test]
    fn envelope_roundtrip_and_wrong_scope() {
        let key = "sk-test-abcdef0123456789";
        let dir = std::env::temp_dir().join("Campfire synthetic A");
        let sealed = transform(key.as_bytes(), &dir, true).unwrap();
        assert!(!sealed.windows(key.len()).any(|x| x == key.as_bytes()));
        assert!(open(&sealed, &dir).is_some_and(|s| s == key));
        assert!(open(&sealed, &dir.join("other")).is_none());
        assert!(open(b"damaged", &dir).is_none());
    }
}
