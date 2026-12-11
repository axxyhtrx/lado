//! Drawing: header, two columns, folded runs, summary line.

use crate::diff::{self, Row, Spans};
use crate::term::{Depth, Theme};
use similar::{DiffOp, DiffTag, group_diff_ops};
use std::io::{self, Write};
use unicode_width::UnicodeWidthChar;

const NARROW: usize = 80;
const RESET: &str = "\x1b[0m";
/// Marks the rows that continue a wrapped line.
const WRAPPED: char = '↪';

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Same,
    Del,
    Add,
    Missing,
}

/// A color in two forms: truecolor and the closest of the 256.
#[derive(Clone, Copy)]
struct Color(u8, u8, u8, u8);

struct Palette {
    del: Color,
    del_hot: Color,
    add: Color,
    add_hot: Color,
    empty: Option<Color>,
    bar: Option<Color>,
    text: Color,
    hot_text: Color,
    dim: Color,
    line: Color,
    minus: Color,
    plus: Color,
}

fn palette(theme: Theme) -> Palette {
    let dark = Palette {
        del: Color(0x33, 0x19, 0x1d, 52),
        del_hot: Color(0x7a, 0x2d, 0x36, 95),
        add: Color(0x14, 0x30, 0x1f, 22),
        add_hot: Color(0x1f, 0x6a, 0x3f, 29),
        empty: Some(Color(0x1a, 0x1d, 0x23, 234)),
        bar: Some(Color(0x1d, 0x20, 0x27, 235)),
        text: Color(0xe3, 0xe6, 0xec, 254),
        hot_text: Color(0xff, 0xff, 0xff, 231),
        dim: Color(0x8d, 0x94, 0xa3, 245),
        line: Color(0x2c, 0x30, 0x3a, 237),
        minus: Color(0xff, 0x8a, 0x8f, 210),
        plus: Color(0x6f, 0xdc, 0x98, 78),
    };
    match theme {
        Theme::Dark => dark,
        Theme::Light => Palette {
            del: Color(0xff, 0xec, 0xee, 224),
            del_hot: Color(0xff, 0xc2, 0xc7, 217),
            add: Color(0xe6, 0xf7, 0xec, 194),
            add_hot: Color(0xae, 0xe6, 0xc0, 157),
            empty: Some(Color(0xf6, 0xf7, 0xf9, 255)),
            bar: Some(Color(0xf3, 0xf4, 0xf6, 255)),
            text: Color(0x1f, 0x23, 0x2b, 235),
            hot_text: Color(0x14, 0x16, 0x1b, 233),
            dim: Color(0x5f, 0x66, 0x73, 242),
            line: Color(0xdd, 0xe0, 0xe6, 253),
            minus: Color(0xb4, 0x23, 0x2f, 124),
            plus: Color(0x14, 0x6c, 0x37, 22),
        },
        // Unknown background: leave empty cells and bars unpainted.
        Theme::Unknown => Palette {
            empty: None,
            bar: None,
            dim: Color(0x80, 0x80, 0x80, 244),
            line: Color(0x80, 0x80, 0x80, 244),
            minus: Color(0xd7, 0x3a, 0x49, 167),
            plus: Color(0x28, 0xa7, 0x45, 35),
            ..dark
        },
    }
}

pub struct View {
    width: usize,
    depth: Depth,
    palette: Palette,
    /// Move the cursor to the right column explicitly: stays aligned even with complex emoji.
    jump: bool,
    digits: usize,
    /// Unchanged lines shown around each change.
    context: usize,
    tabs: usize,
}

impl View {
    pub fn new(
        width: usize,
        depth: Depth,
        theme: Theme,
        tty: bool,
        lines: usize,
        context: usize,
        tabs: usize,
    ) -> View {
        View {
            width: width.max(30),
            depth,
            palette: palette(theme),
            jump: tty && depth != Depth::None,
            digits: lines.max(1).to_string().len().max(3),
            context: context.min(lines),
            tabs,
        }
    }

    fn color(&self, c: Color, background: bool) -> String {
        let layer = if background { 48 } else { 38 };
        match self.depth {
            Depth::True => format!("\x1b[{layer};2;{};{};{}m", c.0, c.1, c.2),
            Depth::Ansi256 => format!("\x1b[{layer};5;{}m", c.3),
            _ => String::new(),
        }
    }

    fn dim(&self) -> String {
        match self.depth {
            Depth::None => String::new(),
            Depth::Ansi16 => "\x1b[2m".into(),
            _ => self.color(self.palette.dim, false),
        }
    }

    fn line(&self) -> String {
        match self.depth {
            Depth::True | Depth::Ansi256 => self.color(self.palette.line, false),
            _ => self.dim(),
        }
    }

    fn bold(&self) -> &'static str {
        if self.depth == Depth::None {
            ""
        } else {
            "\x1b[1m"
        }
    }

    fn reset(&self) -> &'static str {
        if self.depth == Depth::None { "" } else { RESET }
    }

    fn sign_color(&self, kind: Kind) -> String {
        match (self.depth, kind) {
            (Depth::None, _) => String::new(),
            (Depth::Ansi16, Kind::Del) => "\x1b[31m".into(),
            (Depth::Ansi16, Kind::Add) => "\x1b[32m".into(),
            (_, Kind::Del) => self.color(self.palette.minus, false),
            (_, Kind::Add) => self.color(self.palette.plus, false),
            _ => String::new(),
        }
    }

    /// Cell colors (background and text) for a plain or changed span.
    fn paint(&self, kind: Kind, hot: bool) -> String {
        let p = &self.palette;
        match (self.depth, kind) {
            (Depth::None, _) | (_, Kind::Same) => String::new(),
            (Depth::Ansi16, Kind::Del) => if hot { "\x1b[31;7m" } else { "\x1b[31m" }.into(),
            (Depth::Ansi16, Kind::Add) => if hot { "\x1b[32;7m" } else { "\x1b[32m" }.into(),
            (Depth::Ansi16, Kind::Missing) => String::new(),
            (_, Kind::Missing) => p.empty.map(|c| self.color(c, true)).unwrap_or_default(),
            (_, kind) => {
                let bg = match (kind, hot) {
                    (Kind::Del, false) => p.del,
                    (Kind::Del, true) => p.del_hot,
                    (_, false) => p.add,
                    (_, true) => p.add_hot,
                };
                self.color(bg, true) + &self.color(if hot { p.hot_text } else { p.text }, false)
            }
        }
    }

    /// Wraps spans to the width and pads with the cell color.
    fn wrap(&self, spans: &Spans, kind: Kind, width: usize) -> Vec<String> {
        let base = self.paint(kind, false);
        let mut rows = Vec::new();
        let (mut row, mut used) = (base.clone(), 0);
        let finish = |row: &mut String, used: usize| {
            row.push_str(self.reset());
            row.push_str(&base);
            row.extend(std::iter::repeat_n(' ', width.saturating_sub(used)));
            row.push_str(self.reset());
            std::mem::replace(row, base.clone())
        };
        for (text, hot) in spans {
            let style = self.paint(kind, *hot);
            row.push_str(self.reset());
            row.push_str(&style);
            for c in text.chars() {
                let w = c.width().unwrap_or(0);
                if used + w > width {
                    rows.push(finish(&mut row, used));
                    row.push_str(&style);
                    used = 0;
                }
                row.push(c);
                used += w;
            }
        }
        rows.push(finish(&mut row, used));
        rows
    }

    fn gutter(&self, n: Option<usize>, kind: Kind) -> String {
        let n = n.map(|n| n.to_string()).unwrap_or_default();
        let sign = match kind {
            Kind::Del => '−',
            Kind::Add => '+',
            _ => ' ',
        };
        let base = self.paint(kind, false);
        format!(
            "{base}{}{n:>w$} {}{}{sign}{}{base} ",
            self.dim(),
            self.reset().to_string() + &base,
            self.sign_color(kind) + self.bold(),
            self.reset(),
            w = self.digits,
        )
    }

    /// Gutter of a wrapped row: the marker under the line number.
    fn continued(&self, kind: Kind, width: usize) -> String {
        let base = self.paint(kind, false);
        format!(
            "{base}{}{WRAPPED:>w$}{}{base}{}{}",
            self.dim(),
            self.reset(),
            " ".repeat(width - self.digits),
            self.reset(),
            w = self.digits,
        )
    }

    fn separator(&self) -> String {
        format!("{}│{}", self.line(), self.reset())
    }

    fn left_width(&self) -> usize {
        (self.width - 1) / 2
    }

    fn pair(&self, out: &mut impl Write, left: Cell, right: Cell) -> io::Result<()> {
        let fixed = self.digits + 3; // number, space, sign, space
        let (lw, rw) = (self.left_width(), self.width - 1 - self.left_width());
        let l = self.wrap(&left.spans, left.kind, lw.saturating_sub(fixed).max(2));
        let r = self.wrap(&right.spans, right.kind, rw.saturating_sub(fixed).max(2));
        let blank = |kind, w: usize| {
            format!(
                "{}{}{}",
                self.paint(kind, false),
                " ".repeat(w),
                self.reset()
            )
        };
        for i in 0..l.len().max(r.len()) {
            for (side, rows, cell, w) in [(0, &l, &left, lw), (1, &r, &right, rw)] {
                if side == 1 {
                    if self.jump {
                        write!(out, "\x1b[{}G", lw + 1)?;
                    }
                    write!(out, "{}", self.separator())?;
                }
                match rows.get(i) {
                    Some(text) if i == 0 => {
                        write!(out, "{}{text}", self.gutter(cell.number, cell.kind))?
                    }
                    Some(text) => write!(out, "{}{text}", self.continued(cell.kind, fixed))?,
                    None => write!(out, "{}", blank(cell.kind, w))?,
                }
            }
            writeln!(out)?;
        }
        Ok(())
    }

    /// Narrow window: one column, old lines first, new lines below.
    fn single(
        &self,
        out: &mut impl Write,
        old: Option<usize>,
        new: Option<usize>,
        cell: &Cell,
    ) -> io::Result<()> {
        let fixed = 2 * self.digits + 4;
        let base = self.paint(cell.kind, false);
        let num = |n: Option<usize>| {
            format!(
                "{:>w$}",
                n.map(|n| n.to_string()).unwrap_or_default(),
                w = self.digits
            )
        };
        let sign = match cell.kind {
            Kind::Del => '−',
            Kind::Add => '+',
            _ => ' ',
        };
        for (i, row) in self
            .wrap(
                &cell.spans,
                cell.kind,
                self.width.saturating_sub(fixed).max(2),
            )
            .iter()
            .enumerate()
        {
            if i == 0 {
                writeln!(
                    out,
                    "{base}{}{} {} {}{}{sign}{} {row}",
                    self.dim(),
                    num(old),
                    num(new),
                    self.reset().to_string() + &base,
                    self.sign_color(cell.kind),
                    self.reset().to_string() + &base,
                )?;
            } else {
                writeln!(out, "{}{row}", self.continued(cell.kind, fixed))?;
            }
        }
        Ok(())
    }

    /// Full-width bar: a folded run or the summary.
    fn bar(&self, out: &mut impl Write, left: &str, right: &str) -> io::Result<()> {
        let bg = self
            .palette
            .bar
            .map(|c| self.color(c, true))
            .unwrap_or_default();
        let used = left.chars().count() + right.chars().count();
        let pad = self.width.saturating_sub(used);
        writeln!(
            out,
            "{bg}{}{left}{}{right}{}",
            self.dim(),
            " ".repeat(pad),
            self.reset()
        )
    }

    fn rule(&self, out: &mut impl Write, joint: char) -> io::Result<()> {
        let mut line: Vec<char> = vec!['─'; self.width];
        if self.width >= NARROW {
            line[self.left_width()] = joint;
        }
        writeln!(
            out,
            "{}{}{}",
            self.line(),
            line.iter().collect::<String>(),
            self.reset()
        )
    }

    fn header(
        &self,
        out: &mut impl Write,
        names: &[String],
        removed: usize,
        added: usize,
    ) -> io::Result<()> {
        let title = |name: &str, count: String, kind, width: usize| {
            // Cut a long path from the left: the file name matters most.
            let room = width.saturating_sub(count.chars().count() + 4).max(4);
            let total: usize = name.chars().map(|c| c.width().unwrap_or(0)).sum();
            let mut shown = name.to_string();
            if total > room {
                let mut used = 1;
                let mut tail: Vec<char> = name
                    .chars()
                    .rev()
                    .take_while(|c| {
                        used += c.width().unwrap_or(0);
                        used <= room
                    })
                    .collect();
                tail.reverse();
                shown = std::iter::once('…').chain(tail).collect();
            }
            let len: usize = shown.chars().map(|c| c.width().unwrap_or(0)).sum::<usize>()
                + count.chars().count()
                + 3;
            let text = format!(
                " {}{shown}{}  {}{count}{}",
                self.bold(),
                self.reset(),
                self.sign_color(kind) + self.bold(),
                self.reset()
            );
            (text, width.saturating_sub(len))
        };
        let (minus, plus) = (format!("−{removed}"), format!("+{added}"));
        if self.width >= NARROW {
            let (l, pad) = title(&names[0], minus, Kind::Del, self.left_width());
            let (r, _) = title(
                &names[1],
                plus,
                Kind::Add,
                self.width - 1 - self.left_width(),
            );
            write!(out, "{l}{}", " ".repeat(pad))?;
            if self.jump {
                write!(out, "\x1b[{}G", self.left_width() + 1)?;
            }
            writeln!(out, "{}{r}", self.separator())?;
        } else {
            writeln!(out, "{}", title(&names[0], minus, Kind::Del, self.width).0)?;
            writeln!(out, "{}", title(&names[1], plus, Kind::Add, self.width).0)?;
        }
        self.rule(out, '┼')
    }

    pub fn draw(
        &self,
        out: &mut impl Write,
        names: &[String],
        old: &[&[u8]],
        new: &[&[u8]],
    ) -> io::Result<()> {
        let ops = diff::lines(old, new);
        let changed = |range: fn(&DiffOp) -> std::ops::Range<usize>| {
            ops.iter()
                .filter(|op| op.tag() != DiffTag::Equal)
                .map(|op| range(op).len())
                .sum::<usize>()
        };
        let (removed, added) = (changed(DiffOp::old_range), changed(DiffOp::new_range));
        self.header(out, names, removed, added)?;

        let changes = ops.iter().filter(|op| op.tag() != DiffTag::Equal).count();
        let groups = group_diff_ops(ops, self.context);
        let mut shown = 0;
        for (n, group) in groups.iter().enumerate() {
            if n > 0 {
                self.bar(out, "   ⋯", "")?;
            }
            for op in group {
                let (a, b) = (op.old_range(), op.new_range());
                shown += a.len();
                if op.tag() == DiffTag::Equal {
                    for (i, j) in a.zip(b) {
                        let cell = |n: usize| {
                            Cell::new(
                                n + 1,
                                vec![(diff::visible(old[i], self.tabs), false)],
                                Kind::Same,
                            )
                        };
                        if self.width >= NARROW {
                            self.pair(out, cell(i), cell(j))?;
                        } else {
                            self.single(out, Some(i + 1), Some(j + 1), &cell(i))?;
                        }
                    }
                    continue;
                }
                let rows = diff::align(&old[a.clone()], &new[b.clone()]);
                let cells: Vec<(Cell, Cell)> = rows
                    .iter()
                    .map(|row| match *row {
                        Row::Changed(i, j) => {
                            changed_cells(old, new, a.start + i, b.start + j, self.tabs)
                        }
                        Row::Apart(i, j) => {
                            let one = |lines: &[&[u8]], n: Option<usize>, kind| match n {
                                Some(n) => Cell::new(
                                    n + 1,
                                    vec![(diff::visible(lines[n], self.tabs), false)],
                                    kind,
                                ),
                                None => Cell {
                                    number: None,
                                    spans: Vec::new(),
                                    kind: Kind::Missing,
                                },
                            };
                            (
                                one(old, i.map(|i| a.start + i), Kind::Del),
                                one(new, j.map(|j| b.start + j), Kind::Add),
                            )
                        }
                    })
                    .collect();
                if self.width >= NARROW {
                    for (l, r) in cells {
                        self.pair(out, l, r)?;
                    }
                } else {
                    for (l, _) in cells.iter().filter(|c| c.0.number.is_some()) {
                        self.single(out, l.number, None, l)?;
                    }
                    for (_, r) in cells.iter().filter(|c| c.1.number.is_some()) {
                        self.single(out, None, r.number, r)?;
                    }
                }
            }
        }

        self.rule(out, '┴')?;
        let places = format!(" {changes} {}", plural(changes, "change", "changes"));
        let hidden = match old.len().saturating_sub(shown) {
            0 => String::new(),
            n => format!("{n} identical {} hidden ", plural(n, "line", "lines")),
        };
        self.bar(out, &places, &hidden)
    }
}

struct Cell {
    number: Option<usize>,
    spans: Spans,
    kind: Kind,
}

impl Cell {
    fn new(number: usize, spans: Spans, kind: Kind) -> Cell {
        Cell {
            number: Some(number),
            spans,
            kind,
        }
    }
}

fn changed_cells(old: &[&[u8]], new: &[&[u8]], i: usize, j: usize, tabs: usize) -> (Cell, Cell) {
    let (x, y) = (diff::visible(old[i], tabs), diff::visible(new[j], tabs));
    let (mut l, mut r) = diff::words(&x, &y);
    // Differences that the text itself does not show: line endings first.
    let ending = |line: &[u8]| {
        if line.ends_with(b"\r\n") {
            "\u{240d}\u{23ce}"
        } else if line.ends_with(b"\n") {
            "\u{23ce}"
        } else {
            ""
        }
    };
    let (e, f) = (ending(old[i]), ending(new[j]));
    if e != f {
        l.push((e.into(), true));
        r.push((f.into(), true));
    } else if x == y {
        (l, r) = (vec![(x, true)], vec![(y, true)]);
    }
    (
        Cell::new(i + 1, l, Kind::Del),
        Cell::new(j + 1, r, Kind::Add),
    )
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}
