//! Short-lived, non-interactive Windows processes. A calculator never receives
//! input until it is inside a one-process Job with a hard commit limit.
use super::{Result, Task};
use std::{
    ffi::OsString,
    mem::size_of,
    os::windows::{
        ffi::OsStringExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    ptr::null,
    thread,
    time::{Duration, Instant},
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::{JobObjects::*, Threading::CREATE_NO_WINDOW};

const FAILED: &str = "Windows 未能启动受限进程，已停止操作。";
const TIMEOUT: &str = "等待时间过长，已结束本次任务。请精简构筑或检查网络。";
pub const MEMORY: usize = 1280 * 1024 * 1024;

pub fn system_dir() -> Result<PathBuf> {
    let mut buf = [0u16; 512];
    // SAFETY: the wrapper passes the buffer size to Windows.
    let n = unsafe { GetSystemDirectoryW(Some(&mut buf)) } as usize;
    if n == 0 || n >= buf.len() {
        return Err(FAILED);
    }
    let path = PathBuf::from(OsString::from_wide(&buf[..n]));
    if !path.is_absolute() {
        return Err(FAILED);
    }
    Ok(path)
}

pub fn command(exe: &Path) -> Result<Command> {
    let dir = system_dir()?;
    let mut cmd = Command::new(exe);
    cmd.env_clear()
        .env("SystemRoot", dir.parent().ok_or(FAILED)?)
        .current_dir(&dir)
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

pub struct Isolated {
    pub process: Child,
    _job: OwnedHandle,
}

impl Isolated {
    pub fn start(mut command: Command, bytes: usize) -> Result<Self> {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
        limits.BasicLimitInformation.ActiveProcessLimit = 1;
        limits.ProcessMemoryLimit = bytes;
        // SAFETY: CreateJobObjectW returns a new, unnamed, non-inheritable kernel
        // handle. It is closed by OwnedHandle on all failure and return paths.
        let job = unsafe {
            let raw = CreateJobObjectW(null(), null());
            if raw.is_null() {
                return Err(FAILED);
            }
            let handle = OwnedHandle::from_raw_handle(raw);
            if SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(FAILED);
            }
            handle
        };
        let mut process = command.spawn().map_err(|_| FAILED)?;
        // SAFETY: both owned handles stay live through the call.
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) } == 0 {
            let _ = process.kill();
            let _ = process.wait();
            return Err(FAILED);
        }
        Ok(Self { process, _job: job })
    }

    pub(super) fn wait(
        &mut self,
        task: &Task,
        seconds: u64,
        mut tick: impl FnMut(),
    ) -> Result<bool> {
        let start = Instant::now();
        loop {
            task.check()?;
            if let Some(status) = self.process.try_wait().map_err(|_| FAILED)? {
                return Ok(status.success());
            }
            if start.elapsed() >= Duration::from_secs(seconds) {
                return Err(TIMEOUT);
            }
            tick();
            thread::sleep(Duration::from_millis(75));
        }
    }
}

impl Drop for Isolated {
    fn drop(&mut self) {
        if self.process.try_wait().ok().flatten().is_none() {
            let _ = self.process.kill();
        }
        let _ = self.process.wait();
    }
}

pub fn limited() -> bool {
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // SAFETY: a null job handle queries the calling process's current Job.
    let ok = unsafe {
        QueryInformationJobObject(
            std::ptr::null_mut(),
            JobObjectExtendedLimitInformation,
            (&mut limits as *mut JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            std::ptr::null_mut(),
        )
    };
    let needed = JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    ok != 0
        && limits.BasicLimitInformation.ActiveProcessLimit == 1
        && limits.BasicLimitInformation.LimitFlags & needed == needed
        && limits.ProcessMemoryLimit <= MEMORY
}
