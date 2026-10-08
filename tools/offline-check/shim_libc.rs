//! A `libc` stand-in with the four items the CLI's dev watcher uses, forwarded to
//! the real C library.
//!
//! These are not fakes: `setpgid` and `kill` are the same calls the real `libc`
//! crate declares, so the watcher's process-group handling — isolate the child,
//! signal the group, escalate to `SIGKILL` — is exercised for real by the CLI's
//! tests offline. Only the surface the crate uses is declared; anything else is
//! absent on purpose.

/// Terminate signal, the default request.
pub const SIGTERM: i32 = 15;
/// Kill signal, used when the child ignores the polite one.
pub const SIGKILL: i32 = 9;
/// The caller is not allowed to signal the process.
pub const EPERM: i32 = 1;

extern "C" {
    /// Puts `pid` in the process group `pgid`, as the C library does.
    ///
    /// # Safety
    ///
    /// Same contract as `libc::setpgid`: a raw syscall wrapper, and `pgid` must be
    /// a valid process-group id or zero.
    pub fn setpgid(pid: i32, pgid: i32) -> i32;
    /// Sends `signal` to `pid` (negative for a whole process group).
    ///
    /// # Safety
    ///
    /// Same contract as `libc::kill`: the signal number must be one this process
    /// can legally send.
    pub fn kill(pid: i32, signal: i32) -> i32;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_an_isolated_process_group() {
        // The real pattern the watcher uses, on a child of our own: put it in its
        // own group, then ask whether it is still alive. The group has to be set
        // *before* the exec — `setpgid(other, other)` from the parent fails with
        // `EACCES` once the child has called `execve`, which is exactly why
        // `dev.rs` installs it through `pre_exec`.
        use std::os::unix::process::CommandExt;

        let mut command = std::process::Command::new("sleep");
        command.arg("30");
        unsafe {
            command.pre_exec(|| {
                if setpgid(0, 0) == 0 {
                    Ok(())
                } else {
                    Err(std::io::Error::last_os_error())
                }
            });
        }
        let mut child = command.spawn().expect("spawning sleep");
        let pid = child.id() as i32;
        unsafe {
            assert_eq!(kill(-pid, 0), 0, "the child leads its own group");
            assert_eq!(kill(-pid, SIGTERM), 0);
        }
        for _ in 0..200 {
            if child.try_wait().expect("wait").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(child.try_wait().expect("wait").is_some(), "the child exits");
        // A group with nothing in it cannot be signalled.
        assert_eq!(unsafe { kill(-pid, 0) }, -1);
    }
}
