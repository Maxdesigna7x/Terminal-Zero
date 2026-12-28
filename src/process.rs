use std::ffi::c_int;
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TabState {
    Idle,
    Running,
    Password,
}

/// Inspect the PTY master fd to determine whether a foreground command is running
/// or waiting for password input (ICANON on, ECHO off).
pub fn inspect_pty_state(fd: c_int, shell_pid: i32) -> (TabState, Option<i32>) {
    if fd < 0 || shell_pid <= 0 {
        return (TabState::Idle, None);
    }

    let fg_pgid = unsafe { libc::tcgetpgrp(fd) };
    let running = fg_pgid > 0 && fg_pgid != shell_pid;

    let mut termios: libc::termios = unsafe { std::mem::zeroed() };
    let got_attr = unsafe { libc::tcgetattr(fd, &mut termios) == 0 };
    if got_attr {
        let echo_off = (termios.c_lflag & libc::ECHO) == 0;
        let canonical = (termios.c_lflag & libc::ICANON) != 0;
        if running && echo_off && canonical {
            return (TabState::Password, Some(fg_pgid));
        }
    }

    if running {
        (TabState::Running, Some(fg_pgid))
    } else {
        (TabState::Idle, Some(shell_pid))
    }
}

pub fn process_name(pid: i32, buf: &mut [u8; 256]) -> Option<&str> {
    use std::io::{Read, Write};
    if pid <= 0 {
        return None;
    }
    let mut path = [0; 40];
    let mut w = &mut path[..];
    write!(w, "/proc/{pid}/comm").ok()?;
    let len = 40 - w.len();
    let n = std::fs::File::open(std::str::from_utf8(&path[..len]).ok()?)
        .ok()?
        .read(buf)
        .ok()?;
    let name = std::str::from_utf8(&buf[..n]).ok()?.trim();
    if name.is_empty() {
        return None;
    }
    Some(&name[..name.char_indices().nth(14).map_or(name.len(), |x| x.0)])
}
pub fn cwd_of(pid: i32) -> Option<std::path::PathBuf> {
    if pid <= 0 {
        return None;
    }
    std::fs::read_link(format!("/proc/{pid}/cwd")).ok()
}

pub(crate) fn clamp_font_scale(cur: f64, delta: f64) -> f64 {
    if delta == 0.0 {
        1.0
    } else {
        (cur + delta).clamp(0.6, 2.5)
    }
}
