//! The one Linux call a headless server's owner needs. Under Wine the server is a Windows process in a job of its own
//! (`win::Leash`), and what holds that job is a process started from here: it is told to end when its starter does.
#![allow(unsafe_code)]

use std::os::unix::process::CommandExt;
use std::process::Command;

extern "C" {
    fn prctl(option: i32, a: usize, b: usize, c: usize, d: usize) -> i32;
}

/// Have the process `cmd` starts killed when the thread that starts it ends, however it ends.
pub fn ends_with_us(cmd: &mut Command) {
    const PR_SET_PDEATHSIG: i32 = 1;
    const SIGKILL: usize = 9;
    // SAFETY: runs between fork and exec, where prctl is allowed: it takes numbers and touches no memory of ours.
    unsafe {
        cmd.pre_exec(|| if prctl(PR_SET_PDEATHSIG, SIGKILL, 0, 0, 0) == 0 { Ok(()) } else { Err(std::io::Error::last_os_error()) });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_ends_with_the_thread_that_started_it() {
        let mut child = std::thread::spawn(|| {
            let mut c = Command::new("sleep");
            c.arg("60");
            ends_with_us(&mut c);
            c.spawn().unwrap()
        })
        .join()
        .unwrap();
        for _ in 0..100 {
            if let Some(s) = child.try_wait().unwrap() {
                assert!(!s.success());
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        let _ = child.kill();
        panic!("it went on by itself");
    }
}
