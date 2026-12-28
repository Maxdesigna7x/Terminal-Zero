use super::*;
use alacritty_terminal::{
    Term,
    event::{Event, EventListener, WindowSize},
    term::Config,
    vte::ansi::{Processor, Rgb},
};
use std::{
    cell::RefCell,
    fs::File,
    io::{self, Read, Write},
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    process::{Child, Command},
    rc::Rc,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub cols: i32,
    pub rows: i32,
    pub cw: i32,
    pub ch: i32,
    pub px: i32,
}
impl Size {
    pub fn new(w: i32, h: i32, zoom: f64) -> Self {
        let px = (14.67 * zoom).round() as i32;
        let cw = (0.60 * px as f64).round() as i32;
        let ch = (1.24 * px as f64).round() as i32;
        Self {
            cols: ((w - 22) / cw).max(2),
            rows: ((h - 57) / ch).max(1),
            cw,
            ch,
            px,
        }
    }
    fn tty(self) -> libc::winsize {
        libc::winsize {
            ws_col: self.cols as _,
            ws_row: self.rows as _,
            ws_xpixel: (self.cols * self.cw) as _,
            ws_ypixel: (self.rows * self.ch) as _,
        }
    }
}
impl Dimensions for Size {
    fn total_lines(&self) -> usize {
        self.rows as _
    }
    fn screen_lines(&self) -> usize {
        self.rows as _
    }
    fn columns(&self) -> usize {
        self.cols as _
    }
}
#[derive(Clone)]
pub struct Reply(Rc<RefCell<Vec<u8>>>, Rc<RefCell<Size>>);
impl EventListener for Reply {
    fn send_event(&self, e: Event) {
        let message = match e {
            Event::PtyWrite(s) => s,
            Event::TextAreaSizeRequest(f) => {
                let s = self.1.borrow();
                f(WindowSize {
                    num_lines: s.rows as _,
                    num_cols: s.cols as _,
                    cell_width: s.cw as _,
                    cell_height: s.ch as _,
                })
            }
            Event::ColorRequest(i, f) => {
                let c = crate::draw::palette(i);
                f(Rgb {
                    r: (c >> 16) as _,
                    g: (c >> 8) as _,
                    b: c as _,
                })
            }
            _ => return,
        };
        self.0.borrow_mut().extend_from_slice(message.as_bytes())
    }
}
pub struct Tab {
    pub grid: Term<Reply>,
    parser: Processor,
    master: File,
    child: Child,
    reply: Reply,
    pub size: Size,
    pub name: String,
    pub state: TabState,
    pub zoom: f64,
    pub changed: [Vec<bool>; 2],
    pub number: u64,
}
impl Tab {
    pub fn new(
        number: u64,
        dir: Option<PathBuf>,
        cmd: &[std::ffi::OsString],
        size: Size,
    ) -> io::Result<Self> {
        let shell = std::env::var_os("SHELL").unwrap_or_else(|| "/bin/bash".into());
        let mut process = Command::new(cmd.first().unwrap_or(&shell));
        process
            .args(cmd.iter().skip(1))
            .env("TERM", "xterm-256color")
            .env("COLORTERM", "truecolor")
            .env_remove("VTE_VERSION");
        if let Some(d) = dir {
            let abs = d.canonicalize()?;
            process.current_dir(&abs).env("PWD", &abs);
        }
        let (mut m, mut s) = (-1, -1);
        // openpty supplies two fresh file descriptors. The master is never inherited at exec.
        let (master, slave) = unsafe {
            if libc::openpty(
                &mut m,
                &mut s,
                std::ptr::null_mut(),
                std::ptr::null(),
                &size.tty(),
            ) != 0
            {
                return Err(io::Error::last_os_error());
            }
            let pair = (File::from_raw_fd(m), File::from_raw_fd(s));
            if libc::fcntl(m, libc::F_SETFD, libc::FD_CLOEXEC) < 0
                || libc::fcntl(m, libc::F_SETFL, libc::O_NONBLOCK) < 0
                || libc::fcntl(s, libc::F_SETFD, libc::FD_CLOEXEC) < 0
            {
                return Err(io::Error::last_os_error());
            }
            pair
        };
        process
            .stdin(slave.try_clone()?)
            .stdout(slave.try_clone()?)
            .stderr(slave);
        // Only async-signal-safe operations between fork and exec.
        unsafe {
            process.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = process.spawn()?;
        let reply = Reply(Rc::default(), Rc::new(RefCell::new(size)));
        let grid = Term::new(
            Config {
                scrolling_history: 10_000,
                ..Config::default()
            },
            &size,
            reply.clone(),
        );
        let name = std::path::Path::new(&shell)
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        Ok(Self {
            number,
            grid,
            parser: Processor::new(),
            master,
            child,
            size,
            name,
            reply,
            state: TabState::Idle,
            zoom: 1.,
            changed: [vec![], vec![]],
        })
    }
    pub fn resize(&mut self, w: i32, h: i32) {
        let s = Size::new(w, h, self.zoom);
        if s == self.size {
            return;
        }
        self.grid.resize(s);
        self.size = s;
        *self.reply.1.borrow_mut() = s;
        unsafe {
            libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &s.tty());
        }
        self.invalidate();
    }
    pub fn invalidate(&mut self) {
        for v in &mut self.changed {
            v.resize(self.size.rows as usize, true);
            v.fill(true);
        }
    }
    pub fn cwd(&self) -> Option<PathBuf> {
        let pid = self.child.id() as i32;
        inspect_pty_state(self.master.as_raw_fd(), pid)
            .1
            .and_then(cwd_of)
            .or_else(|| cwd_of(pid))
    }
    pub fn status(&mut self) -> bool {
        let (state, fg) = inspect_pty_state(self.master.as_raw_fd(), self.child.id() as i32);
        let mut changed = self.state != state;
        self.state = state;
        if let Some(pid) = fg
            && let Some(name) = process_name(pid, &mut [0; 256])
            && self.name != name
        {
            self.name.clear();
            self.name.push_str(name);
            changed = true;
        }
        changed
    }
    pub fn send(&mut self, bytes: &[u8]) {
        self.reply.0.borrow_mut().extend_from_slice(bytes);
        if self.grid.grid().display_offset() != 0 {
            self.grid.scroll_display(Scroll::Bottom);
            self.invalidate();
        }
        if self.grid.selection.take().is_some() {
            self.invalidate();
        }
    }
    pub fn pump(&mut self, buffer: &mut [u8], fds: &mut Vec<libc::pollfd>) -> Option<bool> {
        let mut changed = false;
        // Bound work per dispatch to keep the UI responsive under continuous output.
        for _ in 0..64 {
            match self.master.read(buffer) {
                Ok(0) => return None,
                Ok(n) => {
                    self.parser.advance(&mut self.grid, &buffer[..n]);
                    changed = true;
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return None,
            }
        }
        if !changed && self.child.try_wait().ok().flatten().is_some() {
            return None;
        }
        let mut q = self.reply.0.borrow_mut();
        if !q.is_empty()
            && let Ok(n) = self.master.write(&q)
        {
            q.drain(..n);
        }
        fds.push(libc::pollfd {
            fd: self.master.as_raw_fd(),
            events: libc::POLLIN | if q.is_empty() { 0 } else { libc::POLLOUT },
            revents: 0,
        });
        Some(changed)
    }
}
impl Drop for Tab {
    fn drop(&mut self) {
        if self.child.try_wait().ok().flatten().is_none() {
            // Close just the session owned by this tab, never the caller's group.
            unsafe {
                libc::kill(self.child.id() as i32, libc::SIGHUP);
            }
            let pid = self.child.id() as i32;
            std::thread::spawn(move || unsafe {
                libc::waitpid(pid, std::ptr::null_mut(), 0);
            });
        }
    }
}
