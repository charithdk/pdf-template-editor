//! Puts lines of text together to paragraphs, the way that people see them.

use super::drawn::Drawn;
use super::text::{Segment, Text};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
    Justify,
}

pub struct Paragraph {
    /// Counts in `Text::segments`.
    pub lines: Vec<usize>,
    pub align: Align,
    /// Between these, the text goes on in the next line.
    pub left: f64,
    pub right: f64,
    /// Where the first line starts, compared to the others.
    pub first_line: f64,
    /// From one line to the next.
    pub line_height: f64,
    /// How many words at the start are a bullet or a number, and where the text after it starts.
    pub label: Option<(usize, f64)>,
}

impl Paragraph {
    pub fn top(&self, text: &Text) -> f64 {
        text.segments[self.lines[0]].y - BASELINE * self.line_height
    }

    pub fn bottom(&self, text: &Text) -> f64 {
        text.segments[self.lines[self.lines.len() - 1]].y + (1.0 - BASELINE) * self.line_height
    }
}

/// Where letters stand in a line, in parts of its height.
pub const BASELINE: f64 = 0.8;

/// Characters that start the entries of lists.
fn is_bullet(char: char) -> bool {
    matches!(
        char,
        '•' | '●'
            | '○'
            | '▪'
            | '■'
            | '□'
            | '◦'
            | '‣'
            | '⁃'
            | '∙'
            | '·'
            | '►'
            | '▶'
            | '➢'
            | '➤'
            | '✓'
            | '✔'
    ) || matches!(char, '\u{F000}'..='\u{F0FF}')
}

/// Whether a word is what an entry of a list starts with: a bullet, a dash, or a number such as `1.`, `a)` or `(iv)`.
pub fn is_label(word: &str) -> bool {
    let mut chars = word.chars();
    if let (Some(char), None) = (chars.next(), chars.next()) {
        return is_bullet(char) || matches!(char, '–' | '—' | '-' | '*');
    }
    let inner = word.strip_suffix(['.', ')']).unwrap_or("");
    let inner = inner.strip_prefix('(').unwrap_or(inner);
    let is_number =
        inner.split('.').all(|part| !part.is_empty() && part.len() < 3 && part.chars().all(|c| c.is_ascii_digit()));
    let is_letter = inner.len() == 1 && inner.chars().all(|c| c.is_ascii_alphabetic());
    let is_roman = inner.len() < 6 && inner.chars().all(|c| matches!(c, 'i' | 'v' | 'x'));
    !inner.is_empty() && (is_number || is_letter || is_roman)
}

/// Whether a word can be the number of a heading, such as `2` or `2.1`.
fn is_number(word: &str) -> bool {
    word.split('.').all(|part| (1..3).contains(&part.len()) && part.chars().all(|char| char.is_ascii_digit()))
}

/// A bullet and the text after it are one line, even if there's a lot of room between them.
pub fn join_labels(text: &mut Text) {
    let mut index = 0;
    while index + 1 < text.segments.len() {
        let is_close = |a: &Segment, b: &Segment| (a.y - b.y).abs() < 0.3 * a.size.max(b.size);
        let this = &text.segments[index];
        // Others at the same height would make it a row of a table.
        let first = text.segments[..index].iter().rposition(|other| !is_close(other, this)).map_or(0, |i| i + 1);
        let row: Vec<usize> = (first..text.segments.len()).take_while(|i| is_close(&text.segments[*i], this)).collect();
        let next = row.iter().copied().filter(|i| text.segments[*i].x0 > this.x1);
        let next = next.min_by(|a, b| text.segments[*a].x0.total_cmp(&text.segments[*b].x0));
        let is_first = row.iter().all(|i| text.segments[*i].x0 >= this.x0 - 0.1);
        let string = text.strings[index].trim();
        let is_sure = string.chars().all(is_bullet);
        let joined = next.filter(|next| {
            let gap = text.segments[*next].x0 - this.x1;
            let size = text.segments[*next].size.max(8.0);
            let is_heading =
                || is_number(string) && gap < 2.6 * size && text.strings[*next].starts_with(char::is_alphabetic);
            (is_sure || (is_first && row.len() == 2)) && gap < 5.0 * size && (is_label(string) || is_heading())
        });
        let Some(next) = joined else {
            index += 1;
            continue;
        };
        let after = text.segments.remove(next);
        let string = text.strings.remove(next);
        let index_now = if next < index { index - 1 } else { index };
        let this = &mut text.segments[index_now];
        // The line stands where the text does, because bullets can come from another font.
        (this.x1, this.y, this.size) = (after.x1, after.y, after.size);
        this.tokens.extend(after.tokens);
        this.extras.extend(after.extras);
        text.strings[index_now] = format!("{} {string}", text.strings[index_now].trim());
        index = index_now + 1;
    }
}

/// How many words at the start of a line are its label, where the text after it starts, and the gap before that.
fn label_of(text: &Text, segment: &Segment) -> Option<(usize, f64, f64)> {
    let mut end = 0;
    while let Some(pair) = segment.tokens.get(end..end + 2) {
        if text.tokens[pair[0]].has_space_to(&text.tokens[pair[1]]) {
            break;
        }
        end += 1;
    }
    let after = text.tokens[*segment.tokens.get(end + 1)?].x0;
    Some((end + 1, after, after - text.tokens[segment.tokens[end]].x1))
}

/// What a line starts with, if that makes it an entry of a list.
fn label(text: &Text, index: usize) -> Option<(usize, f64)> {
    let string = text.strings[index].trim_start();
    let (word, rest) = string.split_once(char::is_whitespace)?;
    // Phone numbers and amounts can start like a list, too.
    let is_number = word.starts_with(['(', '-']) && rest.trim_start().starts_with(|char: char| char.is_ascii_digit());
    let segment = &text.segments[index];
    let (words, start, gap) = label_of(text, segment)?;
    let is_heading = gap > 0.8 * segment.size && self::is_number(word);
    ((is_label(word) && !is_number) || is_heading).then_some((words, start))
}

/// Puts lines together to paragraphs. `edges` are where a cell starts and ends, if the text is in one.
pub fn paragraphs(text: &Text, drawn: &Drawn, segments: &[usize], edges: Option<(f64, f64)>) -> Vec<Paragraph> {
    let segment = |index: usize| &text.segments[index];
    // For each line, the one right below it.
    let mut next: Vec<Option<usize>> = vec![None; segments.len()];
    let mut has_previous = vec![false; segments.len()];
    for i in 0..segments.len() {
        let a = segment(segments[i]);
        let mut best: Option<(f64, usize)> = None;
        for (j, b) in segments.iter().map(|index| segment(*index)).enumerate().skip(i + 1) {
            let distance = b.y - a.y;
            if distance > 2.3 * a.size {
                break;
            }
            let overlap = a.x1.min(b.x1) - a.x0.max(b.x0);
            if distance > 0.7 * a.size && overlap > 0.0 && best.is_none_or(|(closest, _)| distance < closest - 0.1) {
                best = Some((distance, j));
            }
        }
        if let Some((_, j)) = best.filter(|(_, j)| !has_previous[*j]) {
            let b = segment(segments[j]);
            if (a.size - b.size).abs() < 0.12 * a.size.max(b.size) {
                next[i] = Some(j);
                has_previous[j] = true;
            }
        }
    }
    let mut paragraphs = Vec::new();
    for start in (0..segments.len()).filter(|i| !has_previous[*i]) {
        let mut chain = vec![segments[start]];
        let mut last = start;
        while let Some(following) = next[last] {
            chain.push(segments[following]);
            last = following;
        }
        // The column is at least as wide as its longest line.
        let widest = chain.iter().map(|index| segment(*index).x1).fold(0.0, f64::max);
        let right = edges.map_or(widest, |(from, to)| {
            // Text keeps the same distance to both edges of a cell.
            let left = chain.iter().map(|index| segment(*index).x0).fold(f64::MAX, f64::min);
            widest.max(to - (left - from).clamp(0.0, 0.1 * (to - from)))
        });
        let mut start = 0;
        while start < chain.len() {
            let aligned = right_aligned(text, &chain[start..]);
            let last = if aligned > 0 { start + aligned } else { chain.len() };
            let widest = chain[start..start + aligned].iter().map(|index| segment(*index).width()).reduce(f64::max);
            let mut end = start + 1;
            while end < last && goes_on(text, drawn, &chain[start..end], chain[end], right, widest) {
                end += 1;
            }
            let end = start + sure_lines(text, &chain[start..end], edges.is_some());
            paragraphs.push(paragraph(text, &chain[start..end], right, aligned > 0));
            start = end;
        }
    }
    paragraphs.sort_by(|a, b| {
        let (a, b) = (segment(a.lines[0]), segment(b.lines[0]));
        a.y.total_cmp(&b.y).then(a.x0.total_cmp(&b.x0))
    });
    paragraphs
}

/// How many lines at the start are aligned on the right: they end at the same place, but each starts somewhere else.
fn right_aligned(text: &Text, lines: &[usize]) -> usize {
    let near = |a: f64, b: f64| (a - b).abs() < 1.2;
    let segment = |index: usize| &text.segments[index];
    let first = segment(lines[0]);
    let count = lines.iter().take(40).take_while(|index| near(segment(**index).x1, first.x1)).count();
    let starts: Vec<f64> = lines[..count].iter().map(|index| segment(*index).x0).collect();
    let alike = starts.iter().map(|x| starts.iter().filter(|other| near(*x, **other)).count()).max();
    let is_aligned = match count {
        0 | 1 => false,
        // This could also be the end of a paragraph, whose first line is indented or all others are.
        2 | 3 => {
            let second = segment(lines[1]);
            let goes_on = lines.get(2).is_some_and(|third| near(segment(*third).x0, second.x0));
            let is_indented = (first.x0 - second.x0).abs() < 4.0 * first.size;
            let is_wide = first.width().min(second.width()) > 18.0 * first.size;
            alike == Some(1) && !goes_on && !(is_indented && is_wide)
        }
        _ => alike.is_some_and(|alike| alike * 2 < count),
    };
    if is_aligned { count } else { 0 }
}

/// Whether a line belongs to the same paragraph as the lines above it, by where it is. Text goes up to `right`. If it's
/// aligned there, `widest` is the width of its longest line.
fn goes_on(text: &Text, drawn: &Drawn, above: &[usize], next: usize, right: f64, widest: Option<f64>) -> bool {
    let line = |index: usize| &text.segments[index];
    let (first, last, next_line) = (line(above[0]), line(above[above.len() - 1]), line(next));
    let size = last.size;
    let distance = next_line.y - last.y;
    let pitch = if above.len() > 1 { (last.y - first.y) / (above.len() - 1) as f64 } else { distance };
    if (distance - pitch).abs() > 0.12 * size || distance > 2.05 * size {
        return false;
    }
    if drawn.separates_lines(
        last.y + 0.05 * size,
        next_line.y - 0.55 * size,
        last.x0.max(next_line.x0),
        last.x1.min(next_line.x1),
    ) {
        return false;
    }
    if label(text, next).is_some() && !text.strings[next].starts_with(['-', '–', '—', '*']) {
        return false;
    }
    // The dots in a table of contents.
    let has_dots = |index: usize| {
        let mut letters = text.strings[index].chars().rev().filter(|char| !char.is_whitespace());
        letters.next().is_some_and(|last| last == '…' || last == '.' && letters.take(2).all(|char| char == '.'))
    };
    if has_dots(above[above.len() - 1]) && has_dots(next) {
        return false;
    }
    // Headings look different from the text below them.
    let look = |token: usize| {
        let token = &text.tokens[token];
        (token.font.index, token.font.outline > 0.0, token.color)
    };
    let upper = look(last.tokens[last.tokens.len() - 1]);
    let lower = look(next_line.tokens[0]);
    let has = |line: &Segment, wanted| line.tokens.iter().any(|token| look(*token) == wanted);
    if upper != lower && !has(last, lower) && !has(next_line, upper) {
        return false;
    }
    if let Some(widest) = widest {
        return last.width() + 0.25 * size + text.first_word(next_line) > 0.98 * widest;
    }
    let would_fit = last.x1 + 0.25 * size + text.first_word(next_line) < right - 0.3;
    // The lines of a list entry start where its text does.
    let text_start = label(text, above[0]).map(|(_, x)| x);
    let left = if above.len() > 1 { line(above[1]).x0 } else { last.x0 };
    let near = |a: f64, b: f64| (a - b).abs() < 1.2;
    let is_lined_up = near(next_line.x0, left)
        || text_start.is_some_and(|start| above.len() == 1 && near(next_line.x0, start))
        || (above.len() == 1
            && text_start.is_none()
            && (last.x0 - next_line.x0).abs() < 4.0 * size
            && last.x0 > next_line.x0);
    let is_centered = near(last.center(), next_line.center()) && !near(last.x0, next_line.x0);
    if is_centered && !is_lined_up {
        // Lines around the same middle are cut where the longest one is full.
        return last.width() + 0.25 * size + text.first_word(next_line) > 0.98 * (right - last.center()) * 2.0;
    }
    is_lined_up && !would_fit
}

/// How many of some lines are really one paragraph. Names and addresses also have lines below each other, of which one
/// is the longest.
fn sure_lines(text: &Text, lines: &[usize], is_in_cell: bool) -> usize {
    let words = |index: usize| text.strings[index].split_whitespace().count();
    let starts_small = |index: usize| {
        let string = &text.strings[index];
        let word = string.split_whitespace().next().unwrap_or_default();
        let is_address = word.contains('@') || word.contains("://") || word.starts_with("www.");
        string.chars().find(|char| char.is_alphanumeric()).is_some_and(char::is_lowercase) && !is_address
    };
    if lines.len() < 2 {
        return lines.len();
    }
    let small = lines[1..].iter().filter(|line| starts_small(**line)).count();
    let all_words: usize = lines[..lines.len() - 1].iter().map(|line| words(*line)).sum();
    let average = all_words as f64 / (lines.len() - 1) as f64;
    if (small * 3 >= lines.len() - 1 && small > 0) || average >= 6.0 || (is_in_cell && average >= 2.5) {
        return lines.len();
    }
    // Without a reason to go on, the line ends here.
    let end = (1..lines.len())
        .find(|i| !starts_small(lines[*i]) && !text.strings[lines[*i - 1]].trim_end().ends_with(['-', '\u{AD}']));
    end.unwrap_or(lines.len())
}

fn paragraph(text: &Text, lines: &[usize], right: f64, is_right_aligned: bool) -> Paragraph {
    let line = |index: usize| &text.segments[index];
    let first = line(lines[0]);
    let count = lines.len();
    let label = label(text, lines[0]);
    let rest = &lines[1..];
    let left = rest.iter().map(|index| line(*index).x0).fold(f64::MAX, f64::min);
    let left = if count > 1 { left } else { label.map_or(first.x0, |(_, x)| x) };
    let longest = lines.iter().map(|index| line(*index).x1).fold(0.0, f64::max);
    let near = |a: f64, b: f64| (a - b).abs() < 1.2;
    let is_same = |of: &dyn Fn(&Segment) -> f64, lines: &[usize]| {
        lines.windows(2).all(|pair| near(of(line(pair[0])), of(line(pair[1]))))
    };
    let starts = is_same(&|line| line.x0, rest);
    let centers = is_same(&Segment::center, lines);
    let full = lines[..count - 1].iter().filter(|index| (line(**index).x1 - longest).abs() < 0.12 * first.size).count();
    let align = if count > 1 && centers && !is_same(&|line| line.x0, lines) && !(starts && count > 2) {
        Align::Center
    } else if count > 1 && is_right_aligned {
        Align::End
    } else if count > 2 && starts && full * 10 >= (count - 1) * 8 {
        Align::Justify
    } else {
        Align::Start
    };
    let line_height = match count {
        1 => first.size * 1.2,
        _ => (line(lines[count - 1]).y - first.y) / (count - 1) as f64,
    };
    let left = if matches!(align, Align::Center | Align::End) { left.min(first.x0) } else { left };
    Paragraph {
        lines: lines.to_vec(),
        align,
        left,
        right: if count > 1 { right.max(longest) } else { longest },
        first_line: if matches!(align, Align::Center | Align::End) { 0.0 } else { first.x0 - left },
        line_height,
        label,
    }
}
