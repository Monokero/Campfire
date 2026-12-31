//! Minimal Win64 C ABI for the pinned sherpa-onnx 1.12.23 DLL only.
//! https://github.com/k2-fsa/sherpa-onnx/blob/v1.12.23/sherpa-onnx/c-api/c-api.h
use super::pack;
use std::{
    ffi::{CStr, CString, c_char, c_void},
    os::windows::ffi::OsStrExt,
    path::Path,
};
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HMODULE},
    System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
};

type Ptr = *const c_void;
type Str = *const c_char;
type Res<T> = Result<T, &'static str>;
const DLL_ERROR: &str = "无法加载离线语音库，请检查语音包和 Windows x64 VC++ 运行库。";
const MODEL_ERROR: &str = "本机中文模型加载失败，请核对语音包。";
const DECODE_ERROR: &str = "本机听写未完成，请重试。";

// Only SenseVoice fields are populated. Unused model configurations are zeroed
// pointer-sized slots including padding, matching the versioned x64 C header.
#[repr(C)]
struct Config {
    rate: i32,
    dimensions: i32,
    transducer_paraformer_nemo_whisper_tdnn: [usize; 11],
    tokens: Str,
    threads: i32,
    debug: i32,
    provider: Str,
    other_token_options: [usize; 4],
    model: Str,
    language: Str,
    itn: i32,
    moonshine_through_funasr_nano: [usize; 24],
    lm: [usize; 2],
    method: Str,
    paths: i32,
    hotwords_rules_penalty_hr: [usize; 8],
}
const _: () = assert!(size_of::<Config>() == 464);

struct Library(HMODULE);
impl Library {
    fn open(path: &Path) -> Res<Self> {
        let wide = path
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<u16>>();
        // SAFETY: The path is absolute and its file was hash-checked. No
        // implicit search in the application's current directory or PATH.
        let h = unsafe {
            LoadLibraryExW(
                wide.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            )
        };
        if h.is_null() {
            Err(DLL_ERROR)
        } else {
            Ok(Self(h))
        }
    }
}
impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: all child objects are destroyed before their owning library.
        unsafe {
            FreeLibrary(self.0);
        }
    }
}

type Create = unsafe extern "C" fn(*const Config) -> Ptr;
type Destroy = unsafe extern "C" fn(Ptr);
type Stream = unsafe extern "C" fn(Ptr) -> Ptr;
type Accept = unsafe extern "C" fn(Ptr, i32, *const f32, i32);
type Decode = unsafe extern "C" fn(Ptr, Ptr);
type Text = unsafe extern "C" fn(Ptr) -> Str;
type Release = unsafe extern "C" fn(Str);

pub struct Sense {
    recognizer: Ptr,
    free: Destroy,
    stream: Stream,
    accept: Accept,
    decode: Decode,
    json: Text,
    release: Release,
    end: Destroy,
    _api: Library,
    _runtime: Library,
}

impl Sense {
    pub fn open(root: &Path) -> Res<Self> {
        if !cfg!(target_arch = "x86_64") {
            return Err(DLL_ERROR);
        }
        pack::verify(root)?;
        let runtime = Library::open(&root.join("onnxruntime.dll"))?;
        let api = Library::open(&root.join("sherpa-onnx-c-api.dll"))?;
        macro_rules! symbol {
            ($name:literal,$ty:ty) => {{
                // SAFETY: names and exact signatures from the pinned C header.
                // Libraries remain live for at least as long as these pointers.
                unsafe {
                    let p = GetProcAddress(api.0, concat!("SherpaOnnx", $name, "\0").as_ptr())
                        .ok_or(DLL_ERROR)?;
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(p)
                }
            }};
        }
        let create = symbol!("CreateOfflineRecognizer", Create);
        let free = symbol!("DestroyOfflineRecognizer", Destroy);
        let stream = symbol!("CreateOfflineStream", Stream);
        let accept = symbol!("AcceptWaveformOffline", Accept);
        let decode = symbol!("DecodeOfflineStream", Decode);
        let json = symbol!("GetOfflineStreamResultAsJson", Text);
        let release = symbol!("DestroyOfflineStreamResultJson", Release);
        let end = symbol!("DestroyOfflineStream", Destroy);
        let path = |file: &str| {
            CString::new(root.join(file).to_str().ok_or(MODEL_ERROR)?).map_err(|_| MODEL_ERROR)
        };
        let tokens = path("tokens.txt")?;
        let model = path("model.int8.onnx")?;
        let config = Config {
            rate: 16000,
            dimensions: 80,
            tokens: tokens.as_ptr(),
            threads: 1,
            provider: c"cpu".as_ptr(),
            model: model.as_ptr(),
            language: c"zh".as_ptr(),
            method: c"greedy_search".as_ptr(),
            paths: 4,
            // SAFETY: a zero-initialized config (integers and raw pointers only)
            // is the documented C API default for all unused options.
            ..unsafe { std::mem::zeroed() }
        };
        // SAFETY: strings live through the synchronous model constructor.
        let recognizer = unsafe { create(&config) };
        if recognizer.is_null() {
            return Err(MODEL_ERROR);
        }
        Ok(Self {
            recognizer,
            free,
            stream,
            accept,
            decode,
            json,
            release,
            end,
            _api: api,
            _runtime: runtime,
        })
    }

    pub fn recognize(&self, samples: &[i16]) -> Res<String> {
        if samples.is_empty() || samples.len() > 16_000 * 20 {
            return Err(DECODE_ERROR);
        }
        // Even bypassing the energy gate, a silent buffer must not yield a
        // hallucinated transcript from the offline decoder.
        if samples.iter().all(|&x| x == 0) {
            return Ok(String::new());
        }
        let audio: Vec<f32> = samples.iter().map(|&x| f32::from(x) / 32768.).collect();
        // SAFETY: each call owns a fresh stream. Input is valid for the entire
        // decode. The C string is parsed and released before the stream.
        let data = unsafe {
            let stream = (self.stream)(self.recognizer);
            if stream.is_null() {
                return Err(DECODE_ERROR);
            }
            (self.accept)(stream, 16000, audio.as_ptr(), audio.len() as i32);
            (self.decode)(self.recognizer, stream);
            let ptr = (self.json)(stream);
            let data = if ptr.is_null() {
                None
            } else {
                let value =
                    serde_json::from_slice::<serde_json::Value>(CStr::from_ptr(ptr).to_bytes())
                        .ok();
                (self.release)(ptr);
                value
            };
            (self.end)(stream);
            data.ok_or(DECODE_ERROR)?
        };
        if data["event"] != "<|Speech|>" || data["lang"] != "<|zh|>" {
            return Ok(String::new());
        }
        Ok(data["text"].as_str().unwrap_or_default().trim().to_owned())
    }
}
impl Drop for Sense {
    fn drop(&mut self) {
        // SAFETY: this is the only owner and there are no outstanding streams.
        unsafe { (self.free)(self.recognizer) }
    }
}
