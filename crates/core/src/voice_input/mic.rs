//! The sole audio source. Windows' default recording endpoint, never a
//! loopback device selected by the app. No files or detached capture threads.
use super::gate::Audio;
use std::{
    cell::UnsafeCell,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use windows_sys::Win32::Media::Audio::*;

const OPEN: &str = "无法打开默认麦克风，请检查 Windows 麦克风权限、输入设备和占用。";
const LOST: &str = "麦克风中断，请检查设备后重新开启。";
const HEADER: u32 = size_of::<WAVEHDR>() as u32;
const BYTES: u32 = size_of::<Audio>() as u32;

struct Buffer {
    header: UnsafeCell<WAVEHDR>,
    pcm: UnsafeCell<Audio>,
    ready: AtomicBool,
}

// A WinMM callback must not allocate, block or call another multimedia API.
unsafe extern "system" fn done(_: HWAVEIN, msg: u32, _: usize, header: usize, _: usize) {
    if msg == 0x3c0 && header != 0 {
        // WIM_DATA
        // SAFETY: dwUser points to this header's live, boxed completion flag.
        let ready = unsafe { (*(header as *const WAVEHDR)).dwUser as *const AtomicBool };
        unsafe { (*ready).store(true, Ordering::Release) }
    }
}

pub struct Device {
    handle: HWAVEIN,
    #[expect(
        clippy::vec_box,
        reason = "WinMM retains stable pointers to registered buffers and completion flags"
    )]
    buffers: Vec<Box<Buffer>>,
    next: usize,
    last: Instant,
}

impl Device {
    #[cfg(test)]
    pub fn standin() -> Self {
        Self {
            handle: ptr::null_mut(),
            buffers: Vec::new(),
            next: 0,
            last: Instant::now(),
        }
    }
    pub fn open() -> Result<Self, &'static str> {
        if cfg!(test) {
            return Err(OPEN);
        }
        let format = WAVEFORMATEX {
            wFormatTag: WAVE_FORMAT_PCM as u16,
            nChannels: 1,
            nSamplesPerSec: 16000,
            nAvgBytesPerSec: 32000,
            nBlockAlign: 2,
            wBitsPerSample: 16,
            cbSize: 0,
        };
        let mut handle = ptr::null_mut();
        // SAFETY: valid format and callback, no device opened until explicit
        // opt-in plus a matching foreground game. No callback reads stack data.
        if unsafe {
            waveInOpen(
                &mut handle,
                WAVE_MAPPER,
                &format,
                done as *const () as usize,
                0,
                CALLBACK_FUNCTION,
            )
        } != 0
        {
            return Err(OPEN);
        }
        let mut input = Self {
            handle,
            buffers: Vec::with_capacity(32),
            next: 0,
            last: Instant::now(),
        };
        for _ in 0..32 {
            let buf = Box::new(Buffer {
                header: UnsafeCell::new(WAVEHDR::default()),
                pcm: UnsafeCell::new([0; super::gate::FRAME]),
                ready: AtomicBool::new(false),
            });
            let p = buf.header.get();
            // SAFETY: each box stays at the same address until unprepared.
            unsafe {
                (*p).lpData = buf.pcm.get().cast();
                (*p).dwBufferLength = BYTES;
                (*p).dwUser = ptr::addr_of!(buf.ready) as usize;
                if waveInPrepareHeader(handle, p, HEADER) != 0 {
                    return Err(OPEN);
                }
                input.buffers.push(buf);
                if waveInAddBuffer(handle, p, HEADER) != 0 {
                    return Err(OPEN);
                }
            }
        }
        // SAFETY: the device owns queued, pinned buffers and its matching handle.
        if unsafe { waveInStart(handle) } != 0 {
            return Err(OPEN);
        }
        Ok(input)
    }

    pub fn read(&mut self) -> Result<Option<Audio>, &'static str> {
        #[cfg(test)]
        if self.handle.is_null() {
            return Ok(None);
        }
        let buf = &self.buffers[self.next];
        if !buf.ready.swap(false, Ordering::Acquire) {
            return if self.last.elapsed() > Duration::from_secs(2) {
                Err(LOST)
            } else {
                Ok(None)
            };
        }
        let p = buf.header.get();
        // SAFETY: WIM_DATA returns ownership. Copy just one complete frame,
        // then return its still-prepared header to the queue.
        let pcm = unsafe {
            if (*p).dwBytesRecorded != BYTES {
                return Err(LOST);
            }
            let pcm = *buf.pcm.get();
            (*p).dwBytesRecorded = 0;
            if waveInAddBuffer(self.handle, p, HEADER) != 0 {
                return Err(LOST);
            }
            pcm
        };
        self.next = (self.next + 1) % self.buffers.len();
        self.last = Instant::now();
        Ok(Some(pcm))
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        #[cfg(test)]
        if self.handle.is_null() {
            return;
        }
        // SAFETY: reset first returns all pending buffers. If a broken driver
        // still owns one, never free that buffer out from under the driver.
        unsafe {
            waveInReset(self.handle);
            for buf in &self.buffers {
                waveInUnprepareHeader(self.handle, buf.header.get(), HEADER);
            }
            if waveInClose(self.handle) != 0 {
                std::mem::forget(std::mem::take(&mut self.buffers));
            }
        }
    }
}
