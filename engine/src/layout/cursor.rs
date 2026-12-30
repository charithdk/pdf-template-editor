//! Where the cursor can stand in a paragraph, and how it moves.
//!
//! Where a line wraps, one place in the text is in two places on the page: at the end of a line and at the start of the
//! next. The same happens between Arabic and English. That's why a cursor belongs to one of the letters next to it.

use super::text::{Line, TextBlock};
use std::ops::Range;

/// How much wider a selection is drawn where it includes the end of a line or paragraph.
const LINE_END: f32 = 4.0;
/// Positions that differ by less are the same.
const SLACK: f32 = 0.05;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub byte: usize,
    /// It stands at the end of the letter before it, not at the start of the one after it.
    pub trailing: bool,
}

/// What to draw for a cursor, counted from the top left corner of the paragraph.
#[derive(Debug, Clone, Copy)]
pub struct Caret {
    pub line: usize,
    pub x: f32,
    pub top: f32,
    pub bottom: f32,
}

/// A letter, a picture, or a variable as a whole.
struct Letter {
    text: Range<usize>,
    left: f32,
    right: f32,
    is_rtl: bool,
    /// Number of the variable, or 0.
    chip: u16,
    ascent: f32,
    descent: f32,
}

impl Letter {
    fn edge(&self, right: bool) -> Cursor {
        if self.is_rtl == right {
            Cursor { byte: self.text.start, trailing: false }
        } else {
            Cursor { byte: self.text.end, trailing: true }
        }
    }
}

impl TextBlock {
    pub fn is_rtl(&self) -> bool {
        self.layout.is_rtl()
    }

    fn line_text(&self, line: usize) -> Range<usize> {
        self.layout.get(line).map_or(0..0, |line| line.text_range())
    }

    /// Where the line break at the end of a line is, if there is one in the text.
    fn line_break(&self, line: usize) -> Option<usize> {
        let text = &self.text[self.line_text(line)];
        text.ends_with('\n').then(|| self.line_text(line).end - 1)
    }

    /// The letters of a line from left to right, without a line break.
    fn letters(&self, line: usize) -> Vec<Letter> {
        let mut letters: Vec<Letter> = Vec::new();
        let (Some(line), Line { mut start, stretch, .. }) = (self.layout.get(line), self.lines[line]) else {
            return letters;
        };
        let x = &mut start;
        for run in line.runs() {
            let font = run.font_metrics();
            for cluster in run.visual_clusters() {
                let (ascent, descent) = match self.picture_of(&cluster) {
                    Some(picture) => (picture.ascent(), picture.depth),
                    None => (font.ascent, font.descent),
                };
                let left = *x;
                *x += cluster.advance() * stretch;
                if cluster.is_hard_line_break() {
                    continue;
                }
                let (text, chip) = (cluster.text_range(), cluster.style().brush.chip);
                match letters.last_mut() {
                    Some(last) if chip > 0 && last.chip == chip => {
                        last.text = last.text.start.min(text.start)..last.text.end.max(text.end);
                        last.right = *x;
                    }
                    _ => {
                        let is_rtl = if chip > 0 { self.is_rtl() } else { cluster.is_rtl() };
                        letters.push(Letter { text, left, right: *x, is_rtl, chip, ascent, descent });
                    }
                }
            }
        }
        letters
    }

    /// The line with the cursor, its letters, and how many of them are to the left of the cursor.
    fn locate(&self, cursor: Cursor) -> (usize, Vec<Letter>, usize) {
        let byte = cursor.byte;
        let last = self.lines.len() - 1;
        let is_on = |line: &usize| {
            let end = self.line_text(*line).end;
            byte < end || byte == end && cursor.trailing && self.line_break(*line).is_none()
        };
        let line = (0..last).find(is_on).unwrap_or(last);
        let letters = self.letters(line);
        let before = letters.iter().position(|l| l.text.end == byte).map(|i| i + usize::from(!letters[i].is_rtl));
        let after = letters.iter().position(|l| l.text.contains(&byte)).map(|i| i + usize::from(letters[i].is_rtl));
        let left = if cursor.trailing { before.or(after) } else { after.or(before) };
        (line, letters, left.unwrap_or(0))
    }

    pub fn caret(&self, cursor: Cursor) -> Caret {
        let (line, letters, left) = self.locate(cursor);
        let Line { baseline, start, .. } = self.lines[line];
        let x = match left.checked_sub(1).map(|i| &letters[i]) {
            Some(letter) => letter.right,
            None => letters.first().map_or(start, |letter| letter.left),
        };
        // As high as the text next to it, which matters where sizes are mixed or lines are far apart.
        let before = letters.iter().find(|letter| letter.text.end == cursor.byte);
        let (top, bottom) = match before.or_else(|| letters.iter().find(|letter| letter.text.contains(&cursor.byte))) {
            Some(letter) => (baseline - letter.ascent, baseline + letter.descent),
            None => {
                let metrics = *self.layout.get(line).expect("a paragraph has at least one line").metrics();
                let below = baseline - metrics.baseline;
                (metrics.content_block_min_coord + below, metrics.content_block_max_coord + below)
            }
        };
        Caret { line, x, top, bottom }
    }

    /// The next place to the left or right, or `None` at the edge of the paragraph.
    pub fn step(&self, cursor: Cursor, right: bool) -> Option<Cursor> {
        let (line, letters, left) = self.locate(cursor);
        let forward = right != self.is_rtl();
        let crossed = if right { left } else { left.wrapping_sub(1) };
        if let Some(letter) = letters.get(crossed) {
            let next = letter.edge(right);
            let is_last = crossed == if right { letters.len() - 1 } else { 0 };
            // The end of a line and the start of the next are the same place in the text, so one step is enough.
            let wraps = forward && is_last && next.byte == self.line_text(line).end && line + 1 < self.lines.len();
            return Some(Cursor { trailing: next.trailing && !wraps, ..next });
        }
        if forward {
            return (line + 1 < self.lines.len()).then(|| self.line_edge(line + 1, false));
        }
        let previous = line.checked_sub(1)?;
        let end = self.line_edge(previous, true);
        if self.line_break(previous).is_some() { Some(end) } else { self.step(end, right) }
    }

    /// The start of the next word or the one before, or the end of the text. `None` at the edge of the paragraph.
    pub fn step_word(&self, cursor: Cursor, right: bool) -> Option<Cursor> {
        let mut words = Vec::new();
        for run in self.layout.lines().flat_map(|line| line.runs()) {
            let clusters = run.clusters().filter(|cluster| !self.is_tab(cluster.style().brush.chip));
            let starts = clusters.filter(|cluster| cluster.is_word_boundary()).map(|c| c.text_range().start);
            words.extend(starts.filter(|start| !self.text[*start..].starts_with(char::is_whitespace)));
        }
        let byte = if right != self.is_rtl() {
            words.push(self.text.len());
            words.into_iter().filter(|start| *start > cursor.byte).min()
        } else {
            words.push(0);
            words.into_iter().filter(|start| *start < cursor.byte).max()
        };
        byte.map(|byte| Cursor { byte, trailing: false })
    }

    /// What is at a horizontal position of a line: 0 for a letter, or the number of a variable, page number or picture as
    /// [`Brush::chip`](super::text::Brush::chip). There's nothing where a tab leaves a gap.
    pub fn chip_at(&self, line: usize, x: f32) -> Option<u16> {
        let letters = self.letters(line);
        let chip = letters.iter().find(|letter| x >= letter.left && x < letter.right).map(|letter| letter.chip);
        chip.filter(|chip| !self.is_tab(*chip))
    }

    /// Where the letters of a line stand.
    pub fn baseline(&self, line: usize) -> f32 {
        self.lines[line].baseline
    }

    /// The left and right end of a line, for the cursor and for selections. Spaces at the end of a line can reach into the
    /// margin, and those don't count. Letters that are wider than the line do.
    pub fn ends(&self, line: usize) -> (f32, f32) {
        let Line { left, right, start, stretch, .. } = self.lines[line];
        let Some(metrics) = self.layout.get(line).map(|line| *line.metrics()) else { return (left, right) };
        if self.is_rtl() {
            (left.min(start + metrics.hanging_advance), right)
        } else {
            (left, right.max(start + (metrics.advance - metrics.hanging_advance) * stretch))
        }
    }

    /// Where the letters of a line start and end.
    pub fn reach(&self, line: usize) -> (f32, f32) {
        let Line { start, stretch, .. } = self.lines[line];
        let Some(metrics) = self.layout.get(line).map(|line| *line.metrics()) else { return (start, start) };
        let hanging = metrics.hanging_advance * stretch;
        let end = start + metrics.advance * stretch;
        if self.is_rtl() { (start + hanging, end) } else { (start, end - hanging) }
    }

    pub fn line_edge(&self, line: usize, end: bool) -> Cursor {
        let text = self.line_text(line);
        let byte = if end { self.line_break(line).unwrap_or(text.end) } else { text.start };
        Cursor { byte, trailing: end }
    }

    /// The place on a line that is closest to a horizontal position.
    pub fn nearest(&self, line: usize, x: f32) -> Cursor {
        let letters = self.letters(line);
        // In the margin, that's the end of the line, even if there are spaces that reach into it.
        let (left, right) = self.ends(line);
        let x = match self.is_rtl() {
            true if x <= left + SLACK => f32::MIN,
            false if x >= right - SLACK => f32::MAX,
            _ => x,
        };
        match letters.iter().find(|letter| x < letter.right).or(letters.last()) {
            Some(letter) => letter.edge(x > (letter.left + letter.right) / 2.0),
            None => self.line_edge(line, false),
        }
    }

    /// The selected parts of a line as their left and right ends. `with_end` says that the selection goes on in the next
    /// paragraph.
    pub fn selected(&self, line: usize, bytes: &Range<usize>, with_end: bool) -> Vec<(f32, f32)> {
        let mut parts: Vec<(f32, f32)> = Vec::new();
        let mut add = |left: f32, right: f32| match parts.last_mut() {
            Some(last) if last.1 == left => last.1 = right,
            _ => parts.push((left, right)),
        };
        for letter in self.letters(line).iter().filter(|letter| bytes.contains(&letter.text.start)) {
            add(letter.left, letter.right);
        }
        let is_last = line == self.lines.len() - 1;
        if self.line_break(line).is_some_and(|at| bytes.contains(&at)) || is_last && with_end {
            let x = self.caret(self.line_edge(line, true)).x;
            if self.is_rtl() { add(x - LINE_END, x) } else { add(x, x + LINE_END) }
        }
        parts
    }
}
