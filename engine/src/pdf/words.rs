//! Writes the letters of a line, each exactly where the layout put it.

use crate::fonts::Face;
use crate::layout::page::{PlacedText, Rect};
use crate::layout::text::{Cluster, Glyph, LineGlyphs, TextBlock, is_private};
use crate::pdf::fonts::{Shape, UsedFont};
use crate::pdf::objects::{push_hex, push_number, push_numbers};
use crate::pdf::pages::{Missing, Sheet, Writer, push_color};
use skrifa::MetadataProvider;
use std::borrow::Cow;
use unicode_bidi::{BidiClass, bidi_class};
use unicode_properties::{GeneralCategory, UnicodeGeneralCategory};

/// Smaller corrections, in thousandths of the font size, are left out until they add up.
const MIN_CORRECTION: f32 = 0.05;

/// How wide a character is that only stands for marks, in parts of the font size. Older versions of Chrome leave out
/// characters without a width.
const MARK: f32 = 0.002;

/// How far marks are from the letter on the other side of a space, in parts of the font size. They can be up to twice as
/// far away. Firefox adds another space if it's more.
const NARROW: f32 = 0.05;

/// A sign that nobody can see. Programs that turn text around take it for an Arabic letter.
const ARABIC: char = '\u{61c}';

/// Stands in front of marks at the left end of a line. Firefox takes them for a part of the line above if nothing or only
/// a space is there. It ignores [`ARABIC`] as well, but not together with a space.
const LINE_END: &str = "\u{61c} ";

/// Says that what follows has no text.
const NOT_READ: &str = "/Span <</ActualText ()>> BDC\n";

/// A paragraph, and where its top left corner is on the page. The positions of its glyphs count from there.
#[derive(Clone, Copy)]
pub struct Spot<'a> {
    pub block: &'a TextBlock,
    pub left: f32,
    pub top: f32,
}

impl Spot<'_> {
    pub fn of(placed: &PlacedText) -> Spot<'_> {
        Spot { block: &placed.block, left: placed.x, top: placed.top() }
    }
}

impl Writer<'_> {
    /// Writes pieces of one line, and the lines under and through them.
    pub fn words(&mut self, sheet: &mut Sheet, spot: Spot, line: &LineGlyphs, pieces: &[&[Cluster]]) {
        let Spot { block, left, top } = spot;
        let (mut font, mut color) = (None, None);
        sheet.content.push_str("BT\n");
        for piece in pieces {
            let Cluster { face, size, brush, .. } = piece[0];
            if color != Some(brush.color) {
                push_color(&mut sheet.content, brush.color);
                color = Some(brush.color);
            }
            let (used, name) = self.used_fonts.get(&mut self.doc, self.fonts, face);
            if font != Some((face, size)) {
                sheet.content.push_str(&format!("/{name} "));
                push_number(&mut sheet.content, size);
                sheet.content.push_str(" Tf\n");
                font = Some((face, size));
            }
            let face = self.fonts.face(face);
            let mut words =
                Words { out: &mut sheet.content, face, used, size, array: String::new(), in_string: false, pen: None };
            let text = |cluster: &Cluster| if cluster.is_line_break { " " } else { &block.text[cluster.text.clone()] };
            let starts_with_marks = |cluster: &Cluster| cluster.is_rtl && has_marks(text(cluster));
            // The letter to the left of the next one, if there's no space between them. And how much of a space there
            // belongs to the next one.
            let (mut before, mut front) = (None, 0.0);
            let mut clusters = piece.iter().peekable();
            while let Some(cluster) = clusters.next() {
                let twins = clusters.peek().and_then(|next| twins(&block.text, cluster, next));
                if twins.is_some() {
                    clusters.next();
                }
                let cluster = twins.as_ref().unwrap_or(cluster);
                let ground = line.baseline - cluster.brush.raise;
                let y = sheet.height - top - ground;
                let letter = text(cluster);
                let is_space = letter.trim().is_empty();
                // Marks come before their letter where text runs from right to left. But Firefox doesn't notice where
                // they are, only what stands in front of them.
                let next = clusters.peek().copied().filter(|next| is_space && starts_with_marks(next));
                let narrow = NARROW * size;
                let mut room = 0.0;
                if words.pen.is_none() {
                    let is_last = block.is_rtl() && cluster.text.end == block.text.len();
                    let first = next.or((is_last && starts_with_marks(cluster)).then_some(cluster));
                    if let Some(first) = first {
                        let blank = Shape::blank(words.used.units(NARROW));
                        words.show(blank, left + first.x - narrow, y, LINE_END);
                        before = Some(ARABIC);
                        if is_space {
                            continue;
                        }
                    }
                } else if next.is_some() && before.is_some() && cluster.width < size {
                    // In few different widths, so that the font doesn't grow too much.
                    room = ((cluster.width / narrow).floor() - 1.0).max(0.0) * narrow;
                }
                let front = std::mem::replace(&mut front, room);
                if cluster.is_line_break {
                    // A space keeps the words on both sides apart when the text is copied or read out.
                    if let Some(space) = face.font().charmap().map(' ') {
                        words.show(Shape::Glyph(space.to_u32() as u16), left + cluster.x, y, letter);
                    }
                    before = None;
                    continue;
                }
                let glyphs = &line.glyphs[cluster.glyphs.clone()];
                if line.is_missing(cluster) {
                    let piece = block.pieces.iter().find(|p| p.bytes.contains(&cluster.text.start));
                    let missing = Missing { path: piece.and_then(|p| p.path.clone()), letter: letter.to_string() };
                    if !self.missing.contains(&missing) {
                        self.missing.push(missing);
                    }
                    continue;
                }
                if !glyphs.is_empty() || cluster.is_in_ligature {
                    let has_marks = has_marks(letter);
                    // Programs take marks for a part of the letter on which they stand. So letters end where they begin.
                    let is_exact = has_marks || clusters.peek().is_some_and(|next| starts_with_marks(next));
                    let width = if is_exact { cluster.width } else { cluster.width / line.stretch };
                    // Joined letters can be far away from where the font's own widths would put them. Programs that copy
                    // the text take such gaps for spaces, so there must be none.
                    let gap = match cluster.is_rtl {
                        _ if is_exact => 0.0,
                        true => 0.04,
                        false => f32::INFINITY,
                    };
                    let (shape, x) = words.used.shape(face, cluster, glyphs, width, gap, ground);
                    let is_private = letter.contains(is_private);
                    if is_private {
                        words.flush();
                        words.out.push_str(NOT_READ);
                    }
                    match before {
                        _ if !has_marks || is_private => {
                            _ = words.show(shape, left + x, y, &meaning(face, cluster, glyphs, letter))
                        }
                        _ if !cluster.is_rtl => words.letter_and_marks(shape, left + x, y, letter, width),
                        Some(before) => words.marks_and_letter(before, shape, left + x, y, letter, front, width),
                        None => _ = words.show(shape, left + x, y, &meaning(face, cluster, glyphs, letter)),
                    }
                    if is_private {
                        words.flush();
                        words.out.push_str("EMC\n");
                    }
                    before = if room > 0.0 { Some(ARABIC) } else { letter.trim().chars().next() };
                }
            }
            words.flush();
        }
        sheet.content.push_str("ET\n");
        for mark in pieces.iter().flat_map(|piece| line.decorations(piece)) {
            push_color(&mut sheet.content, mark.color);
            sheet.push_rect(Rect { x: left + mark.rect.x, y: top + mark.rect.y, ..mark.rect });
        }
    }
}

/// What a character stands for, in the way in which most programs understand it. They turn the characters of text that
/// runs from right to left around, including those that one character stands for. Tags have the text as it's read.
fn meaning<'a>(face: &Face, cluster: &Cluster, glyphs: &[Glyph], letter: &'a str) -> Cow<'a, str> {
    if !cluster.is_rtl {
        return Cow::Borrowed(letter);
    }
    let mut letters = letter.chars();
    if let (Some(first), None) = (letters.next(), letters.next()) {
        // An opening bracket looks like a closing one there.
        let pairs = ["()", "[]", "{}", "<>", "«»", "‹›"];
        let turned = pairs.iter().find(|pair| pair.contains(first)).and_then(|pair| pair.chars().find(|c| *c != first));
        let looks_turned = |turned: &char| {
            let glyph = face.font().charmap().map(*turned);
            glyph.is_some_and(|glyph| glyphs.len() == 1 && glyphs[0].id == glyph.to_u32())
        };
        return turned.filter(looks_turned).map_or(Cow::Borrowed(letter), |turned| Cow::Owned(turned.to_string()));
    }
    Cow::Owned(letter.chars().rev().collect())
}

/// Two equal letters from right to left with a sign between them that keeps them apart, as in "می‌یابد". They read the
/// same from both sides, so every program understands them as one character. If they were two, Java's PDFBox could leave
/// out one of them, because it does that if the same letter follows almost in the same place.
fn twins(text: &str, left: &Cluster, right: &Cluster) -> Option<Cluster> {
    if !left.is_rtl || left.text.start != right.text.end || left.glyphs.is_empty() || right.glyphs.is_empty() {
        return None;
    }
    let all = right.text.start..left.text.end;
    let letters: Vec<char> = text[all.clone()].chars().take(4).collect();
    let is_same = matches!(letters[..], [first, sign, last] if first == last && is_hidden(sign));
    let (glyphs, width) = (left.glyphs.start..right.glyphs.end, left.width + right.width);
    is_same.then(|| Cluster { text: all, glyphs, width, ..left.clone() })
}

/// Signs above, below and inside of letters, such as accents and vowels.
fn is_mark(letter: char) -> bool {
    // There are none among the letters of most European languages, so nothing has to be looked up for those.
    letter >= '\u{300}' && letter.general_category() == GeneralCategory::NonspacingMark
}

/// Signs that nobody can see, such as those that keep two letters from being joined.
fn is_hidden(letter: char) -> bool {
    letter.general_category() == GeneralCategory::Format
}

/// Digits, and signs that can belong to a number, such as full stops.
fn is_weak(letter: char) -> bool {
    matches!(bidi_class(letter), BidiClass::AN | BidiClass::CS | BidiClass::EN | BidiClass::ES | BidiClass::ET)
}

/// Whether there are marks after the first letter, or signs that nobody can see at the end.
fn has_marks(letters: &str) -> bool {
    !letters.starts_with(is_mark)
        && (letters.contains(is_mark) || letters.chars().skip(1).last().is_some_and(is_hidden))
}

struct Words<'a> {
    out: &'a mut String,
    face: &'a Face,
    used: &'a mut UsedFont,
    size: f32,
    /// Glyphs and corrections that haven't been written yet.
    array: String,
    in_string: bool,
    /// Where the next glyph would go without a correction.
    pen: Option<(f32, f32)>,
}

impl Words<'_> {
    /// Writes a letter with its marks where text runs from right to left. The marks are a character of their own, because
    /// some programs turn around what one character stands for, and others don't. If each of them was one, Safari and
    /// Preview would only read one of them. The letter has the look of all, and the room in `front` of it.
    fn marks_and_letter(&mut self, before: char, shape: Shape, x: f32, y: f32, letters: &str, front: f32, width: f32) {
        let start = x - front;
        if is_weak(before) {
            // Chrome would put the marks on the other side of a full stop or a digit.
            let blank = Shape::blank(self.used.units(NARROW));
            self.show(blank, start - NARROW * self.size, y, &ARABIC.to_string());
        }
        let (letter, marks) = letters.split_at(letters.chars().next().map_or(0, char::len_utf8));
        let own = self.used.units(MARK);
        let x = self.show(Shape::blank(own), start, y, marks);
        let units = |points: f32| self.used.units(points / self.size) - own;
        let shape = shape.with_room(units(front), units(front + width));
        self.show(shape, x, y, letter);
    }

    /// Writes letters and marks from left to right that belong together. Until version 6.4 of its PDF reader, Firefox
    /// gives no width to a character that stands for a mark, also if there's a letter in it. So marks are characters of
    /// their own. The first letter has the look of all, and all letters share the width.
    fn letter_and_marks(&mut self, shape: Shape, mut x: f32, y: f32, letters: &str, width: f32) {
        // Letters and marks take turns. Firefox leaves out a character if a sign that nobody can see is the last thing in
        // it, unless there are marks in it. So these signs only stay with a letter if another one follows.
        let end = letters.trim_end_matches(is_hidden).len();
        let (mut parts, mut start, mut is_marks) = (Vec::new(), 0, false);
        for (at, letter) in letters.char_indices() {
            if (at >= end || !is_hidden(letter)) && (at >= end || is_mark(letter)) != is_marks {
                parts.push(&letters[start..at]);
                (start, is_marks) = (at, !is_marks);
            }
        }
        parts.push(&letters[start..]);
        let own = self.used.units(MARK);
        let count = parts.len().div_ceil(2);
        let width = (self.used.units(width / self.size) - own * (parts.len() - count) as f32).max(0.0);
        // The last letter gets more. Java's PDFBox leaves out a letter if the same one follows almost in the same place.
        let share = (width / (count + 1) as f32).floor();
        let mut shape = Some(shape);
        for (index, part) in parts.into_iter().enumerate() {
            let room = match index / 2 + 1 == count {
                _ if index % 2 == 1 => own,
                true => width - share * (count - 1) as f32,
                false => share,
            };
            let look = shape.take().map_or_else(|| Shape::blank(room), |shape| shape.with_room(0.0, room));
            x = self.show(look, x, y, part);
        }
    }

    /// Writes one character, and says where the next one goes.
    fn show(&mut self, shape: Shape, x: f32, y: f32, meaning: &str) -> f32 {
        let (number, width) = self.used.character(self.face, shape, meaning);
        let pen = match self.pen {
            Some((pen, baseline)) if (baseline - y).abs() < 0.001 => pen,
            _ => {
                self.flush();
                self.out.push_str("1 0 0 1 ");
                push_numbers(self.out, &[x, y]);
                self.out.push_str("Tm\n");
                x
            }
        };
        let correction = (pen - x) * 1000.0 / self.size;
        let mut at = pen;
        if correction.abs() > MIN_CORRECTION {
            if std::mem::take(&mut self.in_string) {
                self.array.push('>');
            }
            push_number(&mut self.array, correction);
            at = x;
        }
        if !std::mem::replace(&mut self.in_string, true) {
            self.array.push('<');
        }
        push_hex(&mut self.array, number);
        at += width / 1000.0 * self.size;
        self.pen = Some((at, y));
        at
    }

    fn flush(&mut self) {
        if std::mem::take(&mut self.in_string) {
            self.array.push('>');
        }
        if !self.array.is_empty() {
            self.out.push('[');
            self.out.push_str(&self.array);
            self.out.push_str("] TJ\n");
            self.array.clear();
        }
    }
}
