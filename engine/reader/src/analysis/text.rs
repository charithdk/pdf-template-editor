//! Puts the words of a page together to lines.

use super::colors::Colors;
use super::drawn::Drawn;
use crate::content::{Content, Kind, Letter, Word};
use hayro_interpret::kurbo::Rect;
use std::collections::HashMap;
use std::ops::Range;

/// A word that can be edited. Everything here counts from the top left corner of the page.
pub struct Token {
    /// What paints it. That can be more than one atom, because some programs print bold letters twice.
    pub atoms: Vec<usize>,
    /// Without spaces around them.
    pub letters: Range<usize>,
    pub x0: f64,
    pub x1: f64,
    /// Where the letters stand.
    pub y: f64,
    pub size: f64,
    pub color: [u8; 3],
    /// How the letters differ from those of the font.
    pub font: Font,
    /// Whether the file says that there's a space.
    pub space_before: bool,
    pub space_after: bool,
    pub marks: Marks,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Font {
    /// Counts in `Content::fonts`.
    pub index: usize,
    pub stretch: f64,
    pub slant: f64,
    /// The width of lines around the letters, relative to the size.
    pub outline: f64,
}

/// What else belongs to a word.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Marks {
    pub is_underlined: bool,
    pub is_struck: bool,
    pub highlight: Option<[u8; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Position {
    Normal,
    Superscript,
    Subscript,
}

/// Words that follow each other on a line.
pub struct Segment {
    /// From left to right.
    pub tokens: Vec<usize>,
    pub x0: f64,
    pub x1: f64,
    pub y: f64,
    /// The size of most of its letters.
    pub size: f64,
    /// What belongs to it, but isn't a word: lines below the text, coloured areas behind it, spaces and accents.
    pub extras: Vec<usize>,
}

/// Where the next word starts if there is a space between, in parts of the size.
const SPACE: f64 = 0.17;
/// Beyond this, it isn't the same text any more.
const GAP: f64 = 0.95;

impl Segment {
    fn new(index: usize, token: &Token) -> Self {
        Segment { tokens: vec![index], x0: token.x0, x1: token.x1, y: token.y, size: token.size, extras: Vec::new() }
    }

    /// The letters reach from about here to `y`.
    pub fn top(&self) -> f64 {
        self.y - 0.75 * self.size
    }

    pub fn bottom(&self) -> f64 {
        self.y + 0.22 * self.size
    }

    pub fn place(&self) -> Rect {
        Rect::new(self.x0, self.top(), self.x1, self.bottom())
    }

    pub fn width(&self) -> f64 {
        self.x1 - self.x0
    }

    pub fn center(&self) -> f64 {
        self.x0.midpoint(self.x1)
    }

    fn append(&mut self, other: Segment, tokens: &[Token]) {
        self.tokens.extend(other.tokens);
        self.extras.extend(other.extras);
        self.x0 = self.x0.min(other.x0);
        self.x1 = self.x1.max(other.x1);
        // The line stands where most of its letters do.
        let weight = |segment: &[usize], size: f64| -> f64 {
            let same = segment.iter().filter(|token| tokens[**token].size == size);
            same.map(|token| tokens[*token].x1 - tokens[*token].x0).sum()
        };
        if other.size != self.size && weight(&self.tokens, other.size) > weight(&self.tokens, self.size) {
            self.size = other.size;
            self.y = other.y;
        }
    }
}

/// Everything on a page that is text which can be edited.
pub struct Text {
    pub tokens: Vec<Token>,
    /// From the top of the page to its bottom, and from left to right.
    pub segments: Vec<Segment>,
    /// What each segment says.
    pub strings: Vec<String>,
}

impl Text {
    pub fn new(content: &Content, colors: &Colors, drawn: &Drawn, size: [f64; 2]) -> Self {
        let (tokens, spaces) = tokens(content, colors, size);
        let mut text = Text { segments: segments(&tokens, drawn), tokens, strings: Vec::new() };
        text.add_marks(drawn, content);
        text.add_spaces(&spaces);
        text.strings = text.segments.iter().map(|segment| text.string(content, &segment.tokens)).collect();
        text
    }

    /// How wide the first word of a line is.
    pub fn first_word(&self, segment: &Segment) -> f64 {
        let mut end = 0;
        while let Some(pair) = segment.tokens.get(end..end + 2) {
            if self.tokens[pair[0]].has_space_to(&self.tokens[pair[1]]) {
                break;
            }
            end += 1;
        }
        self.tokens[segment.tokens[end]].x1 - segment.x0
    }

    /// The text of some words, with one space where there are any.
    pub fn string(&self, content: &Content, tokens: &[usize]) -> String {
        let mut string = String::new();
        let mut before: Option<&Token> = None;
        for token in tokens.iter().map(|index| &self.tokens[*index]) {
            if before.is_some_and(|before| before.has_space_to(token)) {
                string.push(' ');
            }
            string.extend(content.letters[token.letters.clone()].iter().map(|letter| &*letter.text));
            before = Some(token);
        }
        string
    }

    /// Lines below or through words, and coloured areas right behind them, belong to the text.
    fn add_marks(&mut self, drawn: &Drawn, content: &Content) {
        let Text { tokens, segments, .. } = self;
        let mut taken = vec![0_usize; content.atoms.len()];
        for rule in &drawn.across {
            taken[rule.atom] += 1;
        }
        for area in &drawn.areas {
            taken[area.atom] += 1;
        }
        // Segments are sorted by their place.
        for segment in segments.iter_mut() {
            let size = segment.size;
            let is_along = |from: f64, to: f64, around: f64| {
                from >= segment.x0 - around * size && to <= segment.x1 + around * size && to - from > 0.4 * size
            };
            let first = drawn.across.partition_point(|rule| rule.at < segment.y - 0.45 * size);
            for rule in drawn.across[first..].iter().take_while(|rule| rule.at < segment.y + 0.3 * size) {
                let is_strike = rule.at < segment.y - 0.17 * size;
                let is_between = !is_strike && rule.at < segment.y - 0.02 * size;
                // Something drawn together with other lines is more likely part of a table.
                if is_between || !is_along(rule.from, rule.to, 0.3) || rule.width > 0.16 * size || taken[rule.atom] > 1
                {
                    continue;
                }
                let mut is_used = false;
                for index in &segment.tokens {
                    let token = &mut tokens[*index];
                    if token.is_between(rule.from, rule.to) {
                        token.marks.is_struck |= is_strike;
                        token.marks.is_underlined |= !is_strike;
                        is_used = true;
                    }
                }
                if is_used {
                    segment.extras.push(rule.atom);
                }
            }
            for area in &drawn.areas {
                let Rect { x0, y0, x1, y1 } = area.place;
                let is_as_high = (0.8 * size..1.7 * size).contains(&(y1 - y0));
                let is_behind = y0 < segment.y - 0.5 * size && y1 > segment.y;
                let Some(color) = area.color.filter(|color| *color != [255; 3]) else { continue };
                if !is_as_high || !is_behind || !is_along(x0, x1, 0.35) || taken[area.atom] > 1 {
                    continue;
                }
                let covered: Vec<usize> =
                    segment.tokens.iter().copied().filter(|index| tokens[*index].is_between(x0, x1)).collect();
                let ends = covered.first().zip(covered.last());
                // A button or the background of a cell reaches further than the text.
                let is_tight = ends.is_some_and(|(first, last)| {
                    tokens[*first].x0 - x0 < 0.35 * size && x1 - tokens[*last].x1 < 0.35 * size
                });
                if is_tight {
                    covered.iter().for_each(|index| tokens[*index].marks.highlight = Some(color));
                    segment.extras.push(area.atom);
                }
            }
        }
    }

    /// Spaces and accents that were painted on their own go along with the text around them.
    fn add_spaces(&mut self, spaces: &[(usize, f64, f64)]) {
        for (atom, x, y) in spaces {
            let first = self.segments.partition_point(|segment| segment.y < y - 1.0);
            let near = self.segments[first..].iter_mut().take_while(|segment| segment.y <= y + 1.0);
            let near = near
                .into_iter()
                .find(|segment| *x > segment.x0 - 0.5 * segment.size && *x < segment.x1 + 0.5 * segment.size);
            if let Some(segment) = near {
                segment.extras.push(*atom);
            }
        }
    }
}

impl Token {
    pub fn has_space_to(&self, next: &Token) -> bool {
        self.space_after || next.space_before || next.x0 - self.x1 > SPACE * self.size.min(next.size)
    }

    fn is_between(&self, from: f64, to: f64) -> bool {
        let middle = self.x0.midpoint(self.x1);
        from <= middle && middle <= to
    }
}

/// Finds the words that can be edited, and the places of spaces and accents that stand alone.
fn tokens(content: &Content, colors: &Colors, [width, height]: [f64; 2]) -> (Vec<Token>, Vec<(usize, f64, f64)>) {
    let mut tokens: Vec<Token> = Vec::new();
    let mut spaces = Vec::new();
    let mut known: HashMap<(String, i64), Vec<usize>> = HashMap::new();
    let is_space = |letter: &Letter| letter.text.chars().all(char::is_whitespace);
    let has_text = |letter: &Letter| !letter.text.is_empty();
    for (index, atom) in content.atoms.iter().enumerate() {
        let Kind::Word(word) = &atom.kind else { continue };
        let letters = &content.letters[word.letters.clone()];
        let Some(first) = letters.iter().position(|letter| !is_space(letter)) else {
            if let (Some(letter), false) = (letters.first(), atom.hidden) {
                spaces.push((index, letter.x, height - letter.y));
            }
            continue;
        };
        let last = letters.iter().rposition(|letter| !is_space(letter)).unwrap_or(first);
        if atom.hidden || !can_be_edited(word, &letters[first..=last]) {
            continue;
        }
        let (start, end) = (&letters[first], &letters[last]);
        let (x0, x1, y) = (start.x, end.x + end.advance, height - start.y);
        let is_outside = x1 < 0.0 || x0 > width || y < 0.0 || y - word.size > height;
        // Text that is cut off isn't on the page.
        if is_outside || atom.bounds.width() < 0.02 * (x1 - x0) || atom.bounds.height() < 0.01 * word.size {
            continue;
        }
        let string: String = letters[first..=last].iter().map(|letter| &*letter.text).collect();
        let same = known.entry((string, (word.size * 20.0).round() as i64)).or_default();
        let near = |a: f64, b: f64| (a - b).abs() < 0.09 * word.size;
        if let Some(twin) = same.iter().find(|twin| near(tokens[**twin].x0, x0) && near(tokens[**twin].y, y)) {
            let twin = &mut tokens[*twin];
            // The one on top is what people see. If it's moved a little, that makes the text bold.
            let distance = (twin.x0 - x0).hypot(twin.y - y);
            if distance > 0.008 * word.size && colors.of(index) == colors.of(twin.atoms[0]) {
                twin.font.outline = twin.font.outline.max(distance / word.size);
            }
            twin.font.outline = twin.font.outline.max(word.outline);
            twin.color = colors.of(index).unwrap_or(twin.color);
            twin.atoms.push(index);
            continue;
        }
        same.push(tokens.len());
        let start = word.letters.start;
        tokens.push(Token {
            atoms: vec![index],
            letters: start + first..start + last + 1,
            x0,
            x1,
            y,
            size: word.size,
            color: colors.of(index).unwrap_or_default(),
            font: Font { index: word.font, stretch: word.stretch, slant: word.slant, outline: word.outline },
            space_before: letters[..first].iter().any(has_text),
            space_after: letters[last + 1..].iter().any(has_text),
            marks: Marks::default(),
        });
    }
    (tokens, spaces)
}

fn can_be_edited(word: &Word, letters: &[Letter]) -> bool {
    let is_known = |letter: &Letter| letter.text.chars().all(|char| char != '\u{FFFD}' && !is_from_right(char));
    word.is_upright && (1.5..=1000.0).contains(&word.size) && letters.iter().all(is_known)
}

/// Hebrew, Arabic and other scripts that are written from right to left.
fn is_from_right(char: char) -> bool {
    matches!(char, '\u{590}'..='\u{8FF}' | '\u{FB1D}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}' | '\u{10800}'..='\u{10FFF}')
}

fn segments(tokens: &[Token], drawn: &Drawn) -> Vec<Segment> {
    // Most pages paint the words of a line one after the other.
    let mut parts: Vec<Segment> = Vec::new();
    for (index, token) in tokens.iter().enumerate() {
        let next = Segment::new(index, token);
        match parts.last_mut().filter(|last| follows(last, &next, drawn)) {
            Some(last) => last.append(next, tokens),
            None => parts.push(next),
        }
    }
    // The rest is put together by where it is.
    parts.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut segments: Vec<Segment> = Vec::new();
    let mut rest = parts.into_iter().peekable();
    while let Some(first) = rest.next() {
        let (y, size) = (first.y, first.size);
        let mut row = vec![first];
        while let Some(next) = rest.next_if(|next| next.y - y < 0.2 * size.min(next.size)) {
            row.push(next);
        }
        row.sort_by(|a, b| a.x0.total_cmp(&b.x0));
        let start = segments.len();
        for part in row {
            match segments[start..].last_mut().filter(|last| follows(last, &part, drawn)) {
                Some(last) => last.append(part, tokens),
                None => segments.push(part),
            }
        }
    }
    let by_place = |a: &Segment, b: &Segment| a.y.total_cmp(&b.y).then(a.x0.total_cmp(&b.x0));
    let mut segments = raise(segments, tokens);
    segments.sort_by(by_place);
    // With small text in between, more of a line can belong together.
    let mut joined: Vec<Segment> = Vec::with_capacity(segments.len());
    for segment in segments {
        let near = joined.iter_mut().rev().take(12).take_while(|other| segment.y - other.y < 0.25 * segment.size);
        let before = near.filter(|other| follows(other, &segment, drawn)).min_by(|a, b| b.x1.total_cmp(&a.x1));
        match before {
            Some(before) => before.append(segment, tokens),
            None => joined.push(segment),
        }
    }
    let mut segments = bridge(joined, tokens, drawn);
    segments.sort_by(by_place);
    segments
}

/// A gap can be wide in the middle of a paragraph, such as after a heading at its start. The line above or below shows
/// that it isn't one between columns.
fn bridge(segments: Vec<Segment>, tokens: &[Token], drawn: &Drawn) -> Vec<Segment> {
    let mut bridged: Vec<Segment> = Vec::with_capacity(segments.len());
    for (index, segment) in segments.iter().enumerate() {
        let same_line = |other: &&mut Segment| (segment.y - other.y).abs() < 0.1 * segment.size;
        let before = bridged.iter_mut().rev().take(12).filter(same_line).find(|other| {
            let gap = segment.x0 - other.x1;
            let has_same_size = (segment.size - other.size).abs() < 0.12 * segment.size;
            if gap <= 0.0 || gap > 2.4 * segment.size || !has_same_size {
                return false;
            }
            let covers = |line: &Segment| {
                let distance = (line.y - segment.y).abs();
                distance > 0.7 * segment.size
                    && distance < 1.6 * segment.size
                    && (line.size - segment.size).abs() < 0.12 * segment.size
                    && line.x0 < other.x1 - 2.0 * segment.size
                    && line.x1 > segment.x0 + 2.0 * segment.size
                    && line.x0 > other.x0 - 3.0 * segment.size
            };
            let around = index.saturating_sub(24)..(index + 24).min(segments.len());
            segments[around].iter().any(covers) && !drawn.separates_words(other.x1, segment.x0, segment.y, segment.size)
        });
        let own = Segment { tokens: segment.tokens.clone(), extras: segment.extras.clone(), ..*segment };
        match before {
            Some(before) => before.append(own, tokens),
            None => bridged.push(own),
        }
    }
    bridged
}

/// Whether some text goes on right after some other on the same line.
fn follows(before: &Segment, next: &Segment, drawn: &Drawn) -> bool {
    let size = before.size.max(next.size);
    let small = before.size.min(next.size);
    let gap = next.x0 - before.x1;
    (next.y - before.y).abs() < 0.25 * small
        && next.x0 > before.x0
        && gap > -0.4 * small
        && gap < GAP * small
        && size < small * 2.5
        && !(gap > 0.08 * size && drawn.separates_words(before.x1, next.x0, next.y, next.size))
}

/// Finds small text that is a little higher or lower than the text next to it.
fn raise(mut segments: Vec<Segment>, tokens: &[Token]) -> Vec<Segment> {
    let mut index = 0;
    while index < segments.len() {
        let small = &segments[index];
        let is_short = small.width() < 6.0 * small.size;
        let is_raised = |main: &Segment| {
            let offset = main.y - small.y;
            small.size < 0.82 * main.size
                && ((0.15 * main.size..0.65 * main.size).contains(&offset)
                    || (-0.35 * main.size..-0.08 * main.size).contains(&offset))
        };
        let is_after =
            |main: &Segment| small.x0 > main.x0 && small.x0 - main.x1 < 0.3 * main.size && small.x1 > main.x0;
        // The number of a footnote stands before its text.
        let is_before = |main: &Segment| (-0.1 * main.size..0.35 * main.size).contains(&(main.x0 - small.x1));
        let around = || {
            let before = segments[..index].iter().enumerate().rev().take(12);
            let after = segments[index + 1..].iter().enumerate().take(12).map(|(i, other)| (index + 1 + i, other));
            before.chain(after).filter(|(_, main)| is_short && is_raised(main))
        };
        let host = around().find(|(_, main)| is_after(main));
        let Some((host, main)) = host.or_else(|| around().find(|(_, main)| is_before(main))) else {
            index += 1;
            continue;
        };
        // It goes between the words where it is. Inside a word there's no room for it.
        let place = main.tokens.iter().position(|token| tokens[*token].x0 > small.x0).unwrap_or(main.tokens.len());
        let before = place.checked_sub(1).map(|i| &tokens[main.tokens[i]]);
        if before.is_some_and(|before| small.x0 < before.x1 - 0.25 * main.size) {
            index += 1;
            continue;
        }
        let small = segments.remove(index);
        let host = if host > index { host - 1 } else { host };
        let main = &mut segments[host];
        main.x0 = main.x0.min(small.x0);
        main.x1 = main.x1.max(small.x1);
        main.tokens.splice(place..place, small.tokens);
        main.extras.extend(small.extras);
    }
    segments
}

impl Segment {
    /// Whether a word is higher or lower than the rest, and small.
    pub fn position(&self, token: &Token) -> Position {
        let offset = self.y - token.y;
        if token.size > 0.82 * self.size || offset.abs() < 0.08 * self.size {
            Position::Normal
        } else if offset > 0.0 {
            Position::Superscript
        } else {
            Position::Subscript
        }
    }
}
