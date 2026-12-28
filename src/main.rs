mod args;
mod draw;
mod process;
mod pty;
use alacritty_terminal::{
    grid::{Dimensions, Scroll},
    index::{Column, Line, Point, Side},
    selection::{Selection, SelectionType},
    term::TermMode,
};
use process::*;
use pty::{Size, Tab};
use randy_wayland::{
    Action, App, Input, Options, Ui,
    paint::{Canvas, Rect},
};
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
struct Terminal {
    tabs: Vec<Tab>,
    active: usize,
    serial: u64,
    next: Instant,
    chips: Vec<(usize, Rect)>,
    dragging: bool,
    last: [u64; 2],
    buffer: Box<[u8]>,
}
impl Terminal {
    fn add(&mut self, u: &mut Ui) {
        let cwd = self.tabs[self.active].cwd();
        self.serial += 1;
        match Tab::new(self.serial, cwd, &[], Size::new(u.width, u.height, 1.)) {
            Ok(t) => {
                self.active = self.tabs.len();
                self.tabs.push(t);
            }
            Err(e) => eprintln!("No se pudo abrir la pestaña: {e}"),
        }
    }
    fn close(&mut self, i: usize, u: &mut Ui) {
        self.tabs.remove(i);
        if self.tabs.is_empty() {
            u.quit = true;
            return;
        }
        if self.active > i || self.active >= self.tabs.len() {
            self.active -= 1
        }
        u.dirty();
    }
    fn key(&mut self, u: &mut Ui, k: u32, text: String) {
        let n = self.tabs.len();
        let t = &mut self.tabs[self.active];
        if u.ctrl() && !u.alt() {
            match k {
                46 => {
                    if let Some(s) = t.grid.selection_to_string() {
                        u.action = Action::Copy(s)
                    }
                    return;
                }
                47 => {
                    u.action = Action::Paste;
                    return;
                }
                16 => {
                    t.send(&[3]);
                    return;
                }
                20 => {
                    self.add(u);
                    return;
                }
                17 => {
                    self.close(self.active, u);
                    return;
                }
                15 => {
                    self.active =
                        args::next_tab_index(self.active, n, if u.shift() { -1 } else { 1 });
                    return;
                }
                13 | 78 | 12 | 74 | 11 | 82 => {
                    t.zoom = clamp_font_scale(
                        t.zoom,
                        match k {
                            13 | 78 => 0.1,
                            12 | 74 => -0.1,
                            _ => 0.,
                        },
                    );
                    self.last = [0; 2];
                    return;
                }
                _ => (),
            }
        }
        if u.alt() && !u.ctrl() && (2..=10).contains(&k) {
            let i = k as usize - 2;
            if i < n {
                self.active = i
            }
            return;
        }
        if u.shift() && matches!(k, 104 | 109) {
            t.grid.scroll_display(if k == 104 {
                Scroll::PageUp
            } else {
                Scroll::PageDown
            });
            t.invalidate();
            return;
        }
        let app = t.grid.mode().contains(TermMode::APP_CURSOR);
        let seq = sequence(k, &text, app, u.shift(), u.ctrl(), u.alt());
        if !seq.is_empty() {
            t.send(seq.as_bytes())
        }
    }
    fn point(t: &Tab, u: &Ui) -> Point {
        let (x, y) = u.cursor;
        Point::new(
            Line(
                ((y - 47) / t.size.ch).clamp(0, t.size.rows - 1)
                    - t.grid.grid().display_offset() as i32,
            ),
            Column(((x - 12) / t.size.cw).clamp(0, t.size.cols - 1) as usize),
        )
    }
    fn bar_click(&mut self, u: &mut Ui, b: u32) {
        let (x, y) = u.cursor;
        if let Some(&(i, r)) = self.chips.iter().find(|(_, r)| r.has(x, y)) {
            if b == 274 || (b == 272 && self.active == i && x >= r.0 + r.2 - 25) {
                self.close(i, u)
            } else if b == 272 {
                self.active = i
            }
        } else if b == 272 {
            if x < 40 {
                self.add(u)
            } else if x >= u.width - 37 {
                u.quit = true
            } else if x >= u.width - 65 {
                u.action = Action::Max
            } else if x >= u.width - 93 {
                u.action = Action::Min
            } else {
                u.action = Action::Move
            }
        }
    }
    fn mouse(&mut self, u: &Ui, button: u32, down: bool) {
        let t = &mut self.tabs[self.active];
        let p = Self::point(t, u);
        let col = p.column.0 + 1;
        let row = (p.line.0 + t.grid.grid().display_offset() as i32 + 1) as usize;
        if t.grid.mode().contains(TermMode::SGR_MOUSE) {
            t.send(format!("\x1b[<{button};{col};{row}{}", if down { 'M' } else { 'm' }).as_bytes())
        } else if row <= 223 && col <= 223 {
            t.send(&[
                27,
                91,
                77,
                if down { 32 + button as u8 } else { 35 },
                32 + col as u8,
                32 + row as u8,
            ])
        }
    }
}
fn sequence(k: u32, text: &str, app: bool, shift: bool, ctrl: bool, alt: bool) -> String {
    let modifier = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl);
    let tail = match k {
        103 => "A",
        108 => "B",
        106 => "C",
        105 => "D",
        102 => "H",
        107 => "F",
        59 => "P",
        60 => "Q",
        61 => "R",
        62 => "S",
        _ => "",
    };
    if !tail.is_empty() {
        if modifier > 1 {
            return format!("\x1b[1;{modifier}{tail}");
        }
        return format!("\x1b{}{tail}", if app || k < 63 { 'O' } else { '[' });
    }
    let code = match k {
        110 => 2,
        111 => 3,
        104 => 5,
        109 => 6,
        63 => 15,
        64 => 17,
        65 => 18,
        66 => 19,
        67 => 20,
        68 => 21,
        87 => 23,
        88 => 24,
        _ => 0,
    };
    if code != 0 {
        return if modifier > 1 {
            format!("\x1b[{code};{modifier}~")
        } else {
            format!("\x1b[{code}~")
        };
    }
    let s = match k {
        28 | 96 => "\r",
        14 => "\x7f",
        1 => "\x1b",
        15 if shift => "\x1b[Z",
        15 => "\t",
        _ => text,
    };
    if alt && !s.is_empty() {
        format!("\x1b{s}")
    } else {
        s.into()
    }
}
impl App for Terminal {
    fn input(&mut self, u: &mut Ui, e: Input) {
        if u.quit {
            return;
        }
        let t = &mut self.tabs[self.active];
        let mode = *t.grid.mode();
        let report = mode.intersects(TermMode::MOUSE_MODE) && !u.shift() && u.cursor.1 >= 39;
        match e {
            Input::Key(k, s) => self.key(u, k, s),
            Input::Paste(s) => {
                let s = s.replace("\r\n", "\n").replace('\n', "\r");
                if mode.contains(TermMode::BRACKETED_PASTE) {
                    t.send(
                        format!("\x1b[200~{}\x1b[201~", s.replace(['\x1b', '\x03'], "")).as_bytes(),
                    )
                } else {
                    t.send(s.as_bytes())
                }
            }
            Input::Focus(on) => {
                if mode.contains(TermMode::FOCUS_IN_OUT) {
                    t.send(if on { b"\x1b[I" } else { b"\x1b[O" })
                }
            }
            Input::Button(b, true) if u.cursor.1 < 39 => self.bar_click(u, b),
            Input::Button(b, d) if report => {
                self.dragging = d;
                self.mouse(
                    u,
                    match b {
                        272 => 0,
                        274 => 1,
                        _ => 2,
                    },
                    d,
                )
            }
            Input::Button(272, true) => {
                self.dragging = true;
                t.grid.selection = Some(Selection::new(
                    SelectionType::Simple,
                    Self::point(t, u),
                    Side::Left,
                ));
                t.invalidate();
            }
            Input::Button(_, false) => self.dragging = false,
            Input::Motion
                if report
                    && (mode.contains(TermMode::MOUSE_MOTION)
                        || self.dragging && mode.contains(TermMode::MOUSE_DRAG)) =>
            {
                self.mouse(u, if self.dragging { 32 } else { 35 }, true)
            }
            Input::Motion if self.dragging => {
                let p = Self::point(t, u);
                if let Some(s) = &mut t.grid.selection {
                    s.update(p, Side::Right)
                }
                t.invalidate();
            }
            Input::Motion if u.cursor.1 >= 39 => return,
            Input::Wheel(d) if report => self.mouse(u, if d < 0 { 64 } else { 65 }, true),
            Input::Wheel(d) if mode.contains(TermMode::ALT_SCREEN) && !u.shift() => {
                t.send(if d < 0 { b"\x1bOA" } else { b"\x1bOB" })
            }
            Input::Wheel(d) => {
                t.grid.scroll_display(Scroll::Delta(-d * 3));
                t.invalidate();
            }
            _ => (),
        }
        u.dirty();
    }
    fn tick(&mut self, u: &mut Ui, now: Instant, fds: &mut Vec<libc::pollfd>) -> Instant {
        let poll = now >= self.next;
        if poll {
            self.next = now + Duration::from_millis(250);
        }
        for i in (0..self.tabs.len()).rev() {
            let t = &mut self.tabs[i];
            t.resize(u.width, u.height);
            if poll && t.status() {
                u.dirty()
            }
            match t.pump(&mut self.buffer, fds) {
                Some(true) if i == self.active => u.dirty(),
                None => self.close(i, u),
                _ => (),
            }
        }
        self.next
    }
    fn draw(&mut self, u: &Ui, c: &mut Canvas, slot: usize, fresh: bool) {
        draw::bar(self, u, c);
        let t = &mut self.tabs[self.active];
        draw::screen(t, u, c, slot, fresh || self.last[slot] != t.number);
        self.last[slot] = t.number;
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let args = args::parse_args(std::env::args_os().skip(1)).unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2)
    });
    let t = Tab::new(1, args.initial_dir, &args.command, Size::new(820, 559, 1.))?;
    let terminal = Terminal {
        tabs: vec![t],
        active: 0,
        serial: 1,
        next: start + Duration::from_millis(250),
        dragging: false,
        chips: vec![],
        last: [0; 2],
        buffer: vec![0; 65536].into_boxed_slice(),
    };
    randy_wayland::run(
        terminal,
        Options {
            title: "Terminal",
            id: "term",
            size: (820, 559),
            min: (300, 135),
            fixed: false,
            bench: args.bench.then_some(start),
            preview: std::env::var("ZERO_SNAPSHOT")
                .ok()
                .map(|p| (start + Duration::from_millis(450), p)),
        },
    )
}

#[cfg(test)]
mod integration {
    use super::*;
    #[test]
    fn bulk_output_keeps_the_last_ten_thousand_lines() {
        let mut t = Tab::new(
            1,
            None,
            &["seq".into(), "1".into(), "200000".into()],
            Size::new(820, 559, 1.),
        )
        .unwrap();
        let mut buf = [0; 16384];
        let mut fds = vec![];
        let deadline = Instant::now() + Duration::from_secs(12);
        loop {
            fds.clear();
            if t.pump(&mut buf, &mut fds).is_none() {
                break;
            }
            assert!(Instant::now() < deadline);
            unsafe {
                libc::poll(fds.as_mut_ptr(), fds.len() as _, 100);
            }
        }
        let grid = t.grid.grid();
        assert_eq!(grid.history_size(), 10000);
        let text = |line: i32| {
            (0..6)
                .map(|x| grid[Point::new(Line(line), Column(x))].c)
                .collect::<String>()
        };
        assert_eq!(text(t.size.rows - 2), "200000");
        assert_eq!(text(-10000), (200002 - 10000 - t.size.rows).to_string());
    }
    #[test]
    fn application_keys_and_modifiers() {
        assert_eq!(sequence(103, "", true, false, false, false), "\x1bOA");
        assert_eq!(sequence(106, "", false, false, true, false), "\x1b[1;5C");
        assert_eq!(sequence(15, "", false, true, false, false), "\x1b[Z");
        assert_eq!(sequence(57, "ñ", false, false, false, false), "ñ");
    }
}
