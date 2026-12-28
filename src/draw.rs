use super::*;
use alacritty_terminal::{
    term::{TermDamage, cell::Flags},
    vte::ansi::{Color, CursorShape},
};
use randy_wayland::paint::{BG, mix};

pub fn palette(i: usize) -> u32 {
    const COLORS: [u32; 16] = [
        0x28282a, 0xe06c75, 0x98c379, 0xe5c07b, 0x61afef, 0xc678dd, 0x56b6c2, 0xd4d4d8, 0x5c6370,
        0xf47067, 0xa8d886, 0xf0d18a, 0x79c0ff, 0xd2a8ff, 0x76d6e2, 0xffffff,
    ];
    match i {
        0..=15 => COLORS[i],
        16..=231 => {
            let f = |x: usize| [0u32, 95, 135, 175, 215, 255][x % 6];
            let n = i - 16;
            (f(n / 36) << 16) | (f(n / 6) << 8) | f(n)
        }
        232..=255 => (8 + 10 * (i as u32 - 232)) * 0x10101,
        257 => BG,
        258 => 0xffffff,
        _ => 0xf0f0f0,
    }
}
fn color(c: Color) -> u32 {
    match c {
        Color::Named(n) => palette(n as usize),
        Color::Indexed(n) => palette(n as usize),
        Color::Spec(rgb) => ((rgb.r as u32) << 16) | ((rgb.g as u32) << 8) | rgb.b as u32,
    }
}
fn cross(c: &mut Canvas, x: i32, y: i32, r: i32, col: u32) {
    c.line(x - r, y - r, x + r, y + r, 1.4, col);
    c.line(x + r, y - r, x - r, y + r, 1.4, col);
}
pub fn bar(app: &mut Terminal, u: &Ui, c: &mut Canvas) {
    let w = u.width;
    let mut x = 44;
    let (mx, my) = u.cursor;
    c.rect(Rect(0, 0, w, 38), BG);
    c.rect(Rect(0, 38, w, 1), 0x262628);
    app.chips.clear();
    let max_tabs = ((w - 240) / 60).max(1) as usize;
    let offset = app.active.saturating_sub(max_tabs - 1);
    for (i, t) in app.tabs.iter().enumerate().skip(offset).take(max_tabs) {
        let on = i == app.active;
        let width = if on {
            (78 + c.width(&t.name, 112)).min((w - 100 - x).max(76))
        } else {
            56
        };
        let r = Rect(x, 5, width, 28);
        app.chips.push((i, r));
        let dot = match t.state {
            TabState::Idle => 0xf0f0f2,
            TabState::Running => 0x58a6ff,
            TabState::Password => 0xf5b041,
        };
        let border = if t.state != TabState::Idle {
            mix(BG, dot, 150)
        } else if on {
            0x3a3a40
        } else {
            0x2c2c30
        };
        c.rounded(r, 14, border);
        c.rounded(
            r.inset(1),
            13,
            if r.has(mx, my) {
                0x303033
            } else if on {
                0x27272a
            } else {
                0x232326
            },
        );
        c.center(
            Rect(
                x + if on { 22 } else { 0 },
                5,
                if on { 21 } else { width },
                28,
            ),
            &format!("{:02}", i + 1),
            112,
            if on {
                0xe8e8ec
            } else if t.state == TabState::Idle {
                0xc8c8cc
            } else {
                dot
            },
        );
        if on {
            c.rounded(Rect(x + 10, 15, 7, 7), 4, dot);
            c.left(Rect(x + 49, 5, width - 75, 28), &t.name, 112, 0xe2e2e6);
            if Rect(x + width - 25, 10, 18, 18).has(mx, my) {
                c.rounded(Rect(x + width - 25, 10, 18, 18), 9, 0x494950)
            }
            cross(c, x + width - 16, 19, 3, 0xa8a8b0);
        }
        x += width + 4;
    }
    for (i, x) in [23, w - 79, w - 51, w - 23].into_iter().enumerate() {
        let hover = Rect(x - 13, 6, 26, 26).has(mx, my);
        if hover {
            c.rounded(Rect(x - 13, 6, 26, 26), 7, 0x2c2c2f)
        }
        let col = if hover { 0xffffff } else { 0xc8c8cc };
        match i {
            0 | 1 => {
                c.line(x - 5, 19, x + 5, 19, 1.4, col);
                if i == 0 {
                    c.line(x, 14, x, 24, 1.4, col)
                }
            }
            2 => {
                for a in [-4, 4] {
                    c.line(x + a, 15, x + a, 23, 1.25, col);
                    c.line(x - 4, 19 + a, x + 4, 19 + a, 1.25, col)
                }
            }
            _ => cross(c, x, 19, 4, col),
        }
    }
}

// One logical pixel, painted last so row damage cannot erase the outline.
fn outline(c: &mut Canvas, maximized: bool) {
    let (w, h, k) = (c.w, c.h, c.k);
    let stride = c.stride();
    let ink = if maximized { BG } else { 0 };
    for r in [
        Rect(0, 0, w, 1),
        Rect(0, h - 1, w, 1),
        Rect(0, 0, 1, h),
        Rect(w - 1, 0, 1, h),
    ] {
        c.rect(r, ink);
    }
    let r = 12 * k;
    for y in 0..r {
        for x in 0..r {
            let dx = (r - x) as f32 - 0.5;
            let dy = (r - y) as f32 - 0.5;
            let d = (dx * dx + dy * dy).sqrt();
            let outer = (r as f32 + 0.5 - d).clamp(0., 1.);
            let inner = ((r - k) as f32 + 0.5 - d).clamp(0., 1.);
            let pixel = if maximized {
                0xff181818
            } else {
                (((outer * 255.).round() as u32) << 24) | (inner * 24.).round() as u32 * 0x010101
            };
            for row in [y, h * k - 1 - y] {
                for col in [x, stride - 1 - x] {
                    c.p[(row * stride + col) as usize] = pixel;
                }
            }
        }
    }
}
pub fn screen(t: &mut Tab, u: &Ui, c: &mut Canvas, slot: usize, fresh: bool) {
    let Size {
        rows,
        cols,
        cw,
        ch,
        px,
    } = t.size;
    for v in &mut t.changed {
        v.resize(rows as usize, true)
    }
    if fresh {
        t.changed[slot].fill(true);
        c.rect(Rect(0, 39, u.width, u.height - 39), BG);
    }
    match t.grid.damage() {
        TermDamage::Full => {
            for v in &mut t.changed {
                v.fill(true)
            }
        }
        TermDamage::Partial(iter) => {
            for damage in iter {
                for v in &mut t.changed {
                    if let Some(flag) = v.get_mut(damage.line) {
                        *flag = true
                    }
                }
            }
        }
    }
    t.grid.reset_damage();
    let content = t.grid.renderable_content();
    for y in 0..rows {
        if !std::mem::take(&mut t.changed[slot][y as usize]) {
            continue;
        }
        let yy = 47 + y * ch;
        c.rect(Rect(0, yy, u.width, ch), BG);
        for x in 0..cols {
            let point = Point::new(Line(y - content.display_offset as i32), Column(x as usize));
            let cell = &t.grid.grid()[point];
            let xx = 12 + cw * x;
            let f = cell.flags;
            let mut fg = color(cell.fg);
            let mut bg = color(cell.bg);
            if f.contains(Flags::INVERSE) {
                std::mem::swap(&mut fg, &mut bg)
            }
            if f.contains(Flags::DIM) {
                fg = mix(bg, fg, 145)
            }
            if content.selection.is_some_and(|s| s.contains(point)) {
                bg = 0x345a85;
                fg = 0xffffff
            }
            if point == content.cursor.point && content.cursor.shape != CursorShape::Hidden {
                bg = 0xffffff;
                fg = BG;
            }
            if bg != BG {
                c.rect(Rect(xx, yy, cw, ch), bg);
            }
            if f.intersects(Flags::HIDDEN | Flags::WIDE_CHAR_SPACER) {
                continue;
            }
            if cell.c != ' ' {
                let base = yy + (ch + px * 7 / 10) / 2;
                c.glyph(
                    xx,
                    base,
                    cell.c,
                    px,
                    fg,
                    f.contains(Flags::BOLD),
                    f.contains(Flags::ITALIC),
                );
                if let Some(extra) = cell.zerowidth() {
                    for &ch in extra {
                        c.glyph(xx, base, ch, px, fg, false, false);
                    }
                }
            }
            if f.intersects(Flags::ALL_UNDERLINES) {
                c.rect(Rect(xx, yy + ch - 2, cw, 1), fg)
            }
            if f.contains(Flags::STRIKEOUT) {
                c.rect(Rect(xx, yy + ch / 2, cw, 1), fg)
            }
        }
    }
    outline(c, u.max);
}
