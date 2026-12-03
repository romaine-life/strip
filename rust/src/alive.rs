//! Whether a process is still running, on this PC; a test may stand in for it (alive_windows.go,
//! alive_other.go, review.go's Alive).

use std::sync::RwLock;

static ALIVE: RwLock<fn(i64) -> bool> = RwLock::new(running);

/// Says process pid is running, on this PC, or what a test put in its place.
pub fn alive(pid: i64) -> bool {
    let f = *ALIVE.read().unwrap_or_else(|e| e.into_inner());
    f(pid)
}

/// Puts f in alive's place, as a Go test sets `Alive`; set_alive(running) puts it back.
pub fn set_alive(f: fn(i64) -> bool) {
    *ALIVE.write().unwrap_or_else(|e| e.into_inner()) = f;
}

/// Says process pid is still running.
#[cfg(windows)]
pub fn running(pid: i64) -> bool {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    // Go's uint32(pid): a pid past 32 bits names whichever process its low bits do.
    if pid <= 0 {
        return false;
    }
    // SAFETY: a plain call; a null handle is checked before use.
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid as u32) };
    if h.is_null() {
        return false;
    }
    let mut code = 0u32;
    // SAFETY: h is the open handle, closed once below.
    let ok = unsafe { GetExitCodeProcess(h, &mut code) } != 0;
    // SAFETY: h is open and closed once.
    unsafe { CloseHandle(h) };
    ok && code == 259 // STILL_ACTIVE
}

/// Says process pid is still running.
#[cfg(not(windows))]
pub fn running(pid: i64) -> bool {
    if pid <= 0 {
        return false;
    }
    // SAFETY: signal 0 only asks whether the process exists.
    let r = unsafe { libc::kill(pid as libc::pid_t, 0) };
    r == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}
