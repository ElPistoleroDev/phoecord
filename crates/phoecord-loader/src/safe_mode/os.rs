//! What safe mode asks of the system about the client it watches.

use super::Look;

/// A look at the windows of the client `pid`.
#[cfg(windows)]
pub fn look(pid: u32) -> Look {
    use windows_sys::Win32::Foundation::{HWND, LPARAM, TRUE};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowThreadProcessId, IsHungAppWindow, IsWindowVisible,
    };
    use windows_sys::core::BOOL;

    struct Seen {
        pid: u32,
        windows: u32,
        hung: bool,
    }

    unsafe extern "system" fn each(window: HWND, seen: LPARAM) -> BOOL {
        // SAFETY: `seen` is the `Seen` below, alive and not used elsewhere while `EnumWindows`
        // runs; the calls take any window handle, also one that is gone by now.
        unsafe {
            let seen = &mut *(seen as *mut Seen);
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner == seen.pid && IsWindowVisible(window) != 0 {
                seen.windows += 1;
                seen.hung |= IsHungAppWindow(window) != 0;
            }
        }
        TRUE
    }

    let mut seen = Seen {
        pid,
        windows: 0,
        hung: false,
    };
    // SAFETY: the callback has the signature asked for and gets the pointer to `seen`, which lives
    // until the call returns.
    let ok = unsafe { EnumWindows(Some(each), &raw mut seen as LPARAM) };
    Look {
        hung: seen.hung,
        // Without a desktop to look at nothing is said about windows.
        window: (ok != 0).then_some(seen.windows > 0),
    }
}

/// Linux and macOS: only crashes are seen there, no freezes.
#[cfg(not(windows))]
pub fn look(_pid: u32) -> Look {
    Look::default()
}

/// Whether Windows is shutting down or the user is signing out.
#[cfg(windows)]
pub fn shutting_down() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    // SAFETY: a plain call without pointers.
    unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) != 0 }
}

/// A shutdown ends programs with SIGTERM and SIGKILL there, which are no crash.
#[cfg(not(windows))]
pub fn shutting_down() -> bool {
    false
}

/// Whether the process `pid` runs.
#[cfg(windows)]
pub fn process_alive(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: the handle is checked before it is used and closed once.
    unsafe {
        let process = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if process.is_null() {
            return false;
        }
        let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
        CloseHandle(process);
        running
    }
}

/// Whether the process `pid` runs.
#[cfg(unix)]
pub fn process_alive(pid: u32) -> bool {
    let Ok(pid) = libc::pid_t::try_from(pid) else {
        return false;
    };
    // SAFETY: signal 0 only asks whether the process exists.
    pid > 0 && unsafe { libc::kill(pid, 0) == 0 }
}

/// Neither Windows nor Unix.
#[cfg(not(any(windows, unix)))]
pub fn process_alive(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_runs_and_a_made_up_one_does_not() {
        assert!(process_alive(std::process::id()));
        assert!(!process_alive(u32::MAX - 1));
    }

    #[test]
    fn a_process_without_windows_is_not_hung() {
        let look = look(u32::MAX - 1);
        assert!(!look.hung);
        assert_ne!(look.window, Some(true));
    }
}
