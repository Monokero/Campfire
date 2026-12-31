//! Fixed LuaJIT ABI for the pinned Windows x64 build. No system Lua search.
//! This module only executes inside the short-lived Job process.
use super::{
    Result,
    runtime::{INVALID, Runtime},
};
use std::{
    ffi::{CString, c_char, c_void},
    os::windows::ffi::OsStrExt,
    path::Path,
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::HMODULE,
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};

type Ptr = *mut c_void;
const FAILED: &str = "PoB2 未能计算这份构筑。请检查版本、技能和装备词缀。";

fn module(dir: &Path, filename: &str) -> Result<HMODULE> {
    let path = dir.join(filename);
    let name = path
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect::<Vec<_>>();
    // SAFETY: the full path is fixed and the file is hash-verified and locked
    // for the rest of this process. Only system dependencies may be searched.
    let handle = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if handle.is_null() {
        return Err(INVALID);
    }
    Ok(handle)
}

macro_rules! symbol {
    ($handle:expr, $name:literal, $ty:ty) => {{
        let raw = GetProcAddress($handle, concat!($name, "\0").as_ptr().cast()).ok_or(INVALID)?;
        std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(raw)
    }};
}

pub fn execute(mut runtime: Runtime, payload: &[u8]) -> Result<Vec<u8>> {
    let _ = module(&runtime.dir, "vcruntime140.dll")?;
    let dll = module(&runtime.dir, "lua51.dll")?;
    let utf = module(&runtime.dir, "lua-utf8.dll")?;
    let script = include_bytes!("engine.lua");
    // SAFETY: every function pointer below is a symbol from the pinned DLL
    // with its Lua 5.1 C ABI. Lua copies each pushed buffer. We read the single
    // return while the state is alive, close it, then let the worker exit.
    unsafe {
        let new = symbol!(dll, "luaL_newstate", unsafe extern "C" fn() -> Ptr);
        let close = symbol!(dll, "lua_close", unsafe extern "C" fn(Ptr));
        let open = symbol!(dll, "luaL_openlibs", unsafe extern "C" fn(Ptr));
        let open_utf = symbol!(utf, "luaopen_utf8", unsafe extern "C" fn(Ptr) -> i32);
        let table = symbol!(dll, "lua_createtable", unsafe extern "C" fn(Ptr, i32, i32));
        let load = symbol!(
            dll,
            "luaL_loadbuffer",
            unsafe extern "C" fn(Ptr, *const u8, usize, *const c_char) -> i32
        );
        let push = symbol!(
            dll,
            "lua_pushlstring",
            unsafe extern "C" fn(Ptr, *const u8, usize)
        );
        let field = symbol!(
            dll,
            "lua_setfield",
            unsafe extern "C" fn(Ptr, i32, *const c_char)
        );
        let call = symbol!(
            dll,
            "lua_pcall",
            unsafe extern "C" fn(Ptr, i32, i32, i32) -> i32
        );
        let read = symbol!(
            dll,
            "lua_tolstring",
            unsafe extern "C" fn(Ptr, i32, *mut usize) -> *const u8
        );
        let state = new();
        if state.is_null() {
            return Err(FAILED);
        }
        let result = (|| {
            open(state);
            if load(state, script.as_ptr(), script.len(), c"@campfire".as_ptr()) != 0 {
                return Err(FAILED);
            }
            table(state, 0, runtime.assets.len() as i32);
            for (k, bytes) in runtime.assets.drain(..) {
                let key = CString::new(k).map_err(|_| INVALID)?;
                push(state, bytes.as_ptr(), bytes.len());
                field(state, -2, key.as_ptr());
            }
            if open_utf(state) != 1 {
                return Err(INVALID);
            }
            push(state, payload.as_ptr(), payload.len());
            if call(state, 3, 1, 0) != 0 {
                return Err(FAILED);
            }
            let mut length = 0usize;
            let p = read(state, -1, &mut length);
            if p.is_null() || length > 32 * 1024 {
                return Err(FAILED);
            }
            Ok(std::slice::from_raw_parts(p, length).to_vec())
        })();
        close(state);
        result
    }
}
