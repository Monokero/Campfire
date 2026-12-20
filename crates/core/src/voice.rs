//! One SAPI object on the daemon's main thread. Never opens a microphone.
#[cfg(windows)]
use windows::{
    Win32::{Media::Speech::*, System::Com::*},
    core::{PCWSTR, w},
};

#[derive(Default)]
pub struct Speaker {
    #[cfg(windows)]
    voice: Option<ISpVoice>,
    #[cfg(windows)]
    initialized: bool,
}
impl Speaker {
    #[cfg(windows)]
    pub fn enable(&mut self) -> bool {
        if self.voice.is_some() {
            return true;
        }
        // SAFETY: created, used and released on this one thread; all strings are NUL terminated.
        unsafe {
            if !self.initialized {
                if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
                    return false;
                }
                self.initialized = true;
            }
            let Ok(voice): windows::core::Result<ISpVoice> =
                CoCreateInstance(&SpVoice, None, CLSCTX_INPROC_SERVER)
            else {
                return false;
            };
            let tok: windows::core::Result<ISpObjectToken> =
                CoCreateInstance(&SpObjectToken, None, CLSCTX_INPROC_SERVER);
            if let Ok(token) = tok {
                let huihui = w!(
                    "HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Speech\\Voices\\Tokens\\TTS_MS_ZH-CN_HUIHUI_11.0"
                );
                if token.SetId(PCWSTR::null(), huihui, false).is_ok() {
                    let _ = voice.SetVoice(&token);
                }
            }
            self.voice = Some(voice);
            true
        }
    }
    #[cfg(not(windows))]
    pub fn enable(&mut self) -> bool {
        false
    }

    pub fn say(&self, _text: &str) {
        #[cfg(windows)]
        if let Some(voice) = &self.voice {
            let text: Vec<u16> = _text.encode_utf16().chain([0]).collect();
            let flags = SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0 | SPF_IS_NOT_XML.0;
            // SAFETY: SAPI copies the input before the asynchronous call returns.
            unsafe {
                let _ = voice.Speak(PCWSTR(text.as_ptr()), flags as u32, None);
            }
        }
    }
    pub fn stop(&self) {
        #[cfg(windows)]
        if let Some(voice) = &self.voice {
            // SAFETY: null input with the purge flag cancels current and queued speech.
            unsafe {
                let _ = voice.Speak(
                    PCWSTR::null(),
                    (SPF_ASYNC.0 | SPF_PURGEBEFORESPEAK.0) as u32,
                    None,
                );
            }
        }
    }
}
#[cfg(windows)]
impl Drop for Speaker {
    fn drop(&mut self) {
        self.voice.take();
        // SAFETY: paired with successful initialization on the owning thread.
        if self.initialized {
            unsafe { CoUninitialize() }
        }
    }
}
