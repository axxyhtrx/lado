//! Comparison: lines, pairing of similar lines, changed words within a pair.

use similar::{Algorithm, DiffOp, DiffTag, capture_diff_slices_deadline};
use std::collections::HashMap;
use std::time::{Duration, Instant};

const INLINE_LIMIT: usize = 2000;
const PAIR_LIMIT: usize = 40_000;
const SIMILAR: f32 = 0.35;

/// Lines are replaced by ids: comparing numbers is much faster.
pub fn lines<'a>(old: &[&'a [u8]], new: &[&'a [u8]]) -> Vec<DiffOp> {
    let mut ids: HashMap<&'a [u8], u32> = HashMap::with_capacity(old.len());
    let mut intern = |lines: &[&'a [u8]]| -> Vec<u32> {
        lines
            .iter()
            .map(|&l| {
                let next = ids.len() as u32;
                *ids.entry(l).or_insert(next)
            })
            .collect()
    };
    let (a, b) = (intern(old), intern(new));
    // Deadline, so huge unrelated files cannot hang the terminal.
    let deadline = Instant::now() + Duration::from_millis(800);
    capture_diff_slices_deadline(Algorithm::Patience, &a, &b, Some(deadline))
}

/// Turns a file line into something safe to print; tabs expand to `tabs` columns.
pub fn visible(line: &[u8], tabs: usize) -> String {
    let line = line
        .strip_suffix(b"\r\n")
        .or_else(|| line.strip_suffix(b"\n"))
        .unwrap_or(line);
    let mut out = String::with_capacity(line.len());
    let mut column = 0;
    for c in String::from_utf8_lossy(line).chars() {
        let c = match c {
            '\t' => {
                let n = tabs - column % tabs;
                out.extend(std::iter::repeat_n(' ', n));
                column += n;
                continue;
            }
            '\0'..='\x1f' => char::from_u32(0x2400 + c as u32).unwrap_or('�'),
            '\x7f' => '␡',
            // Control characters and text direction overrides.
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => '�',
            c if c.is_control() => '�',
            c => c,
        };
        out.push(c);
        column += 1;
    }
    out
}

fn bigrams(line: &[u8]) -> Vec<u16> {
    let t = line.trim_ascii();
    let mut v: Vec<u16> = t
        .windows(2)
        .take(INLINE_LIMIT)
        .map(|w| u16::from_be_bytes([w[0], w[1]]))
        .collect();
    v.sort_unstable();
    v
}

fn dice(a: &[u16], b: &[u16]) -> f32 {
    let (mut i, mut j, mut same) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => (i, j, same) = (i + 1, j + 1, same + 1),
        }
    }
    if a.len() + b.len() == 0 {
        0.0
    } else {
        2.0 * same as f32 / (a.len() + b.len()) as f32
    }
}

/// A screen row inside a replaced block.
#[derive(Debug, PartialEq)]
pub enum Row {
    /// The line was edited: highlight words.
    Changed(usize, usize),
    /// Unrelated lines: removed on the left, added on the right, either may be absent.
    Apart(Option<usize>, Option<usize>),
}

fn apart(rows: &mut Vec<Row>, a: std::ops::Range<usize>, b: std::ops::Range<usize>) {
    for k in 0..a.len().max(b.len()) {
        rows.push(Row::Apart(
            (k < a.len()).then(|| a.start + k),
            (k < b.len()).then(|| b.start + k),
        ));
    }
}

/// Pairs similar lines, keeping their order.
pub fn align(old: &[&[u8]], new: &[&[u8]]) -> Vec<Row> {
    let (n, m) = (old.len(), new.len());
    let mut rows = Vec::new();
    if n == 0 || m == 0 {
        apart(&mut rows, 0..n, 0..m);
        return rows;
    }
    if n.saturating_mul(m) > PAIR_LIMIT {
        let k = n.min(m);
        rows.extend((0..k).map(|i| Row::Changed(i, i)));
        apart(&mut rows, k..n, k..m);
        return rows;
    }
    let a: Vec<_> = old.iter().map(|l| bigrams(l)).collect();
    let b: Vec<_> = new.iter().map(|l| bigrams(l)).collect();
    // One line against one line is always a pair.
    if n == 1 && m == 1 {
        return vec![Row::Changed(0, 0)];
    }
    let at = |i: usize, j: usize| i * (m + 1) + j;
    let mut best = vec![0f32; (n + 1) * (m + 1)];
    let mut take = vec![false; (n + 1) * (m + 1)];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            let mut score = best[at(i + 1, j)].max(best[at(i, j + 1)]);
            // Lines that differ only in surrounding whitespace or line ending are a pair.
            let s = if old[i].trim_ascii() == new[j].trim_ascii() {
                1.0
            } else {
                dice(&a[i], &b[j])
            };
            if s >= SIMILAR && best[at(i + 1, j + 1)] + s >= score {
                score = best[at(i + 1, j + 1)] + s;
                take[at(i, j)] = true;
            }
            best[at(i, j)] = score;
        }
    }
    let (mut i, mut j, mut from_i, mut from_j) = (0, 0, 0, 0);
    while i < n && j < m {
        if take[at(i, j)] {
            apart(&mut rows, from_i..i, from_j..j);
            rows.push(Row::Changed(i, j));
            (i, j) = (i + 1, j + 1);
            (from_i, from_j) = (i, j);
        } else if best[at(i + 1, j)] >= best[at(i, j + 1)] {
            i += 1;
        } else {
            j += 1;
        }
    }
    apart(&mut rows, from_i..n, from_j..m);
    rows
}

/// A piece of a line: text and a "this part changed" flag.
pub type Spans = Vec<(String, bool)>;

fn tokens(s: &str) -> Vec<&str> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = Vec::new();
    let mut start = 0;
    let mut prev = None;
    for (i, c) in s.char_indices() {
        if let Some(p) = prev
            && !(word(p) && word(c))
        {
            out.push(&s[start..i]);
            start = i;
        }
        prev = Some(c);
    }
    if !s.is_empty() {
        out.push(&s[start..]);
    }
    out
}

fn spans(tokens: &[&str], hot: &[bool]) -> Spans {
    let mut out: Spans = Vec::new();
    for (i, t) in tokens.iter().enumerate() {
        // Highlight the space between two changed words too, to avoid speckle.
        let bridge = t.trim().is_empty() && i > 0 && hot[i - 1] && hot.get(i + 1) == Some(&true);
        let h = hot[i] || bridge;
        match out.last_mut() {
            Some((text, last)) if *last == h => text.push_str(t),
            _ => out.push((t.to_string(), h)),
        }
    }
    out
}

pub fn words(old: &str, new: &str) -> (Spans, Spans) {
    let plain = |s: &str| vec![(s.to_string(), false)];
    if old.len() > INLINE_LIMIT || new.len() > INLINE_LIMIT {
        return (plain(old), plain(new));
    }
    let (a, b) = (tokens(old), tokens(new));
    let ops = capture_diff_slices_deadline(Algorithm::Myers, &a, &b, None);
    let (mut ha, mut hb) = (vec![true; a.len()], vec![true; b.len()]);
    let mut same = 0;
    for op in ops.iter().filter(|op| op.tag() == DiffTag::Equal) {
        for i in op.old_range() {
            ha[i] = false;
            same += a[i].trim().len();
        }
        for j in op.new_range() {
            hb[j] = false;
        }
    }
    // Almost nothing in common: word highlighting would only distract.
    let solid = |s: &str| {
        s.chars()
            .filter(|c| !c.is_whitespace())
            .map(char::len_utf8)
            .sum::<usize>()
    };
    if same * 4 < solid(old).max(solid(new)) {
        return (plain(old), plain(new));
    }
    (spans(&a, &ha), spans(&b, &hb))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hot(s: &Spans) -> Vec<&str> {
        s.iter().filter(|x| x.1).map(|x| x.0.as_str()).collect()
    }

    #[test]
    fn highlights_only_changed_words() {
        let (a, b) = words("    for user in users:", "    for user in sorted(users):");
        assert!(hot(&a).is_empty());
        assert_eq!(hot(&b), ["sorted(", ")"]);
    }

    #[test]
    fn pairs_the_similar_line_after_insertions() {
        let old: [&[u8]; 1] = [b"    for user in users:\n"];
        let new: [&[u8]; 3] = [
            b"    if not users:\n",
            b"        return 1\n",
            b"    for user in sorted(users):\n",
        ];
        assert_eq!(
            align(&old, &new),
            [
                Row::Apart(None, Some(0)),
                Row::Apart(None, Some(1)),
                Row::Changed(0, 2)
            ]
        );
    }

    #[test]
    fn short_lines_differing_in_ending_are_paired() {
        let old: [&[u8]; 2] = [b"a\r\n", b"b\r\n"];
        let new: [&[u8]; 2] = [b"a\n", b"b\n"];
        assert_eq!(align(&old, &new), [Row::Changed(0, 0), Row::Changed(1, 1)]);
    }

    #[test]
    fn terminal_escapes_are_defused() {
        let shown = visible(b"\x1b[2J\xe2\x80\xae\x07\r\n", 4);
        assert_eq!(shown, "\u{241b}[2J\u{fffd}\u{2407}");
        assert_eq!(visible(b"a\r\n", 4), "a");
        assert_eq!(visible(b"a\rb\n", 4), "a\u{240d}b");
        assert!(!shown.chars().any(char::is_control));
    }

    #[test]
    fn tabs_stop_at_the_given_width() {
        assert_eq!(visible(b"\tx", 4), "    x");
        assert_eq!(visible(b"ab\tx", 8), "ab      x");
        assert_eq!(visible(b"\tx", 1), " x");
    }

    #[test]
    fn reads_background_reply() {
        use crate::term::{Theme, parse_background};
        assert_eq!(
            parse_background("\x1b]11;rgb:1d1d/2020/2727\x07"),
            Some(Theme::Dark)
        );
        assert_eq!(
            parse_background("\x1b]11;rgb:ff/ff/ff\x1b\\"),
            Some(Theme::Light)
        );
        assert_eq!(parse_background("\x1b[?62;22c"), None);
    }
}
