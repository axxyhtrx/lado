//! Terminal capabilities: width, color depth, light or dark background.

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Depth {
    None,
    Ansi16,
    Ansi256,
    True,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Theme {
    Dark,
    Light,
    /// No answer from the terminal: colored cells set both background and text.
    Unknown,
}

pub fn depth(tty: bool) -> Depth {
    let var = |k| std::env::var(k).unwrap_or_default();
    let forced = !var("CLICOLOR_FORCE").is_empty() && var("CLICOLOR_FORCE") != "0";
    let term = var("TERM");
    if !var("NO_COLOR").is_empty() || (!forced && (!tty || term == "dumb")) {
        return Depth::None;
    }
    // Windows consoles set neither TERM nor COLORTERM; they need ANSI switched on.
    #[cfg(windows)]
    if term.is_empty() {
        return if windows::enable_ansi() || forced {
            Depth::True
        } else {
            Depth::None
        };
    }
    let colorterm = var("COLORTERM");
    if colorterm == "truecolor" || colorterm == "24bit" {
        Depth::True
    } else if term.contains("256color") || term.contains("kitty") || term.contains("alacritty") {
        Depth::Ansi256
    } else {
        Depth::Ansi16
    }
}

pub fn width() -> usize {
    terminal_size::terminal_size()
        .map(|(w, _)| w.0 as usize)
        .or_else(|| std::env::var("COLUMNS").ok()?.parse().ok())
        .filter(|&w| w > 0)
        .unwrap_or(120)
}

/// Parses an OSC 11 reply such as `]11;rgb:1d1d/2020/2727`.
#[cfg_attr(not(unix), allow(dead_code))]
pub fn parse_background(reply: &str) -> Option<Theme> {
    let rgb = &reply[reply.find("]11;rgb")? + 7..];
    let rgb = &rgb[rgb.find(':')? + 1..];
    let mut parts = rgb
        .split(|c: char| !c.is_ascii_hexdigit() && c != '/')
        .next()?
        .split('/');
    let mut channel = || {
        let hex = parts.next()?;
        if hex.is_empty() || hex.len() > 4 {
            return None;
        }
        let max = (1u32 << (4 * hex.len())) - 1;
        Some(u32::from_str_radix(hex, 16).ok()? as f64 / max as f64)
    };
    let (r, g, b) = (channel()?, channel()?, channel()?);
    let light = 0.2126 * r + 0.7152 * g + 0.0722 * b > 0.5;
    Some(if light { Theme::Light } else { Theme::Dark })
}

pub fn theme() -> Theme {
    query_background()
        .or_else(|| {
            let v = std::env::var("COLORFGBG").ok()?;
            let bg: u8 = v.rsplit(';').next()?.parse().ok()?;
            Some(if bg == 7 || bg == 15 {
                Theme::Light
            } else {
                Theme::Dark
            })
        })
        .unwrap_or(Theme::Unknown)
}

#[cfg(windows)]
mod windows {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetStdHandle(which: u32) -> *mut c_void;
        fn GetConsoleMode(handle: *mut c_void, mode: *mut u32) -> i32;
        fn SetConsoleMode(handle: *mut c_void, mode: u32) -> i32;
    }

    const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
    const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;

    /// True if the console now understands ANSI escape sequences.
    pub fn enable_ansi() -> bool {
        // SAFETY: plain Win32 calls; `mode` is only used after a successful read.
        unsafe {
            let handle = GetStdHandle(STD_OUTPUT_HANDLE);
            let mut mode = 0;
            GetConsoleMode(handle, &mut mode) != 0
                && SetConsoleMode(
                    handle,
                    mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING,
                ) != 0
        }
    }
}

#[cfg(not(unix))]
fn query_background() -> Option<Theme> {
    None
}

/// Asks the terminal for its background color. A DA1 request follows: every
/// terminal answers it, so old ones do not make us wait for the timeout.
#[cfg(unix)]
fn query_background() -> Option<Theme> {
    use std::io::{Read, Write};
    use std::os::fd::AsRawFd;

    let mut tty = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("/dev/tty")
        .ok()?;
    let fd = tty.as_raw_fd();
    // SAFETY: fd is open, termios is filled by tcgetattr before use.
    unsafe {
        // Changing terminal mode from a background group would stop the process.
        if libc::tcgetpgrp(fd) != libc::getpgrp() {
            return None;
        }
        let mut old: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(fd, &mut old) != 0 {
            return None;
        }
        let mut raw = old;
        raw.c_lflag &= !(libc::ICANON | libc::ECHO);
        raw.c_cc[libc::VMIN] = 0;
        raw.c_cc[libc::VTIME] = 3; // 0.3 s of silence
        if libc::tcsetattr(fd, libc::TCSANOW, &raw) != 0 {
            return None;
        }
        let mut reply = Vec::new();
        if tty.write_all(b"\x1b]11;?\x07\x1b[c").is_ok() {
            let mut buf = [0u8; 64];
            while reply.len() < 512 {
                match tty.read(&mut buf) {
                    Ok(n) if n > 0 => reply.extend_from_slice(&buf[..n]),
                    _ => break,
                }
                let text = String::from_utf8_lossy(&reply);
                if text.find("\x1b[?").is_some_and(|i| text[i..].contains('c')) {
                    break;
                }
            }
        }
        libc::tcsetattr(fd, libc::TCSANOW, &old);
        parse_background(&String::from_utf8_lossy(&reply))
    }
}
