//! A separate, authenticated per-character file. The stable ID is minted and
//! retired by the journal owner; a slot number or display name is never used.
use super::{Result, new_id, plans::Book};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Write},
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
    },
    Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT,
};

pub const SAVE: &str = "无法保存这份 BD，原记录已保留。请检查磁盘和写入权限。";
pub const UNKNOWN: &str = "请先在档案中确认当前角色，避免记录到别的角色。";
pub const CORRUPT: &str = "本档的 BD 文件无法读取，已停止写入。可在管理中清空后重建。";
const MAX: u64 = 3 * 1024 * 1024;

#[derive(Clone, Eq, PartialEq)]
pub struct Owner(String);

impl Owner {
    pub fn parse(id: &str) -> Option<Self> {
        (id.len() == 32
            && id
                .bytes()
                .all(|ch| ch.is_ascii_digit() || (b'a'..=b'f').contains(&ch)))
        .then(|| Self(super::hex(&Sha256::digest(id.as_bytes()))))
    }
    fn path(&self, dir: &Path) -> PathBuf {
        dir.join(format!("bd-{}.dat", self.0))
    }

    fn protect(&self, source: &[u8], seal: bool) -> Result<Vec<u8>> {
        let error = if seal { SAVE } else { CORRUPT };
        if source.is_empty() || source.len() as u64 > MAX {
            return Err(error);
        }
        let entropy = format!("Campfire.Builds.v1.{}", self.0);
        let blob = |b: &[u8]| CRYPT_INTEGER_BLOB {
            cbData: b.len() as u32,
            pbData: b.as_ptr().cast_mut(),
        };
        let bytes = blob(source);
        let extra = blob(entropy.as_bytes());
        let mut output = CRYPT_INTEGER_BLOB::default();
        // SAFETY: all slices live for the duration of the DPAPI call. The result
        // is an owned LocalAlloc buffer. No UI, machine-wide key or roaming ID.
        unsafe {
            let ok = if seal {
                CryptProtectData(
                    &bytes,
                    null(),
                    &extra,
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            } else {
                CryptUnprotectData(
                    &bytes,
                    null_mut(),
                    &extra,
                    null(),
                    null(),
                    CRYPTPROTECT_UI_FORBIDDEN,
                    &mut output,
                )
            };
            if ok == 0 || output.pbData.is_null() {
                return Err(error);
            }
            let slice = std::slice::from_raw_parts_mut(output.pbData, output.cbData as usize);
            let result = if slice.len() as u64 <= MAX {
                Ok(slice.to_vec())
            } else {
                Err(error)
            };
            for v in slice {
                std::ptr::write_volatile(v, 0);
            }
            LocalFree(output.pbData.cast());
            result
        }
    }

    pub fn load(&self, dir: &Path) -> Result<Book> {
        let path = self.path(dir);
        match path.symlink_metadata() {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Book::default()),
            Ok(m)
                if m.is_file()
                    && m.len() <= MAX
                    && m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 => {}
            _ => return Err(CORRUPT),
        }
        let mut blob = vec![];
        File::open(path)
            .and_then(|f| f.take(MAX + 1).read_to_end(&mut blob))
            .map_err(|_| CORRUPT)?;
        let plain = self.protect(&blob, false)?;
        let mut book: Book = serde_json::from_slice(&plain).map_err(|_| CORRUPT)?;
        book.check().map_err(|_| CORRUPT)?;
        Ok(book)
    }

    pub fn save(&self, dir: &Path, book: &Book) -> Result<()> {
        let bytes = serde_json::to_vec(book).map_err(|_| SAVE)?;
        let sealed = self.protect(&bytes, true)?;
        let dest = self.path(dir);
        let temp = dir.join(format!(".bd-{}.tmp", new_id()?));
        let mut out = File::create_new(&temp).map_err(|_| SAVE)?;
        let written = out.write_all(&sealed).and_then(|_| out.sync_all());
        drop(out);
        if written.and_then(|_| fs::rename(&temp, &dest)).is_err() {
            let _ = fs::remove_file(temp);
            return Err(SAVE);
        }
        Ok(())
    }

    pub fn forget(&self, dir: &Path) -> Result<()> {
        match fs::remove_file(self.path(dir)) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(_) => Err("未能删除本地 BD 文件，请确认文件没有被占用。"),
            Ok(()) => Ok(()),
        }
    }
}
