//! Writes the letters of a line, each exactly where the layout put it.

use crate::fonts::Face;
use crate::layout::page::{PlacedText, Rect};
use crate::layout::text::{Cluster, Glyph, LineGlyphs, TextBlock, is_private};
use crate::pdf::fonts::{Shape, UsedFont};
use crate::pdf::objects::{push_hex, push_number, push_numbers};
use crate::pdf::pages::{Missing, Sheet, Writer, push_color};
use skrifa::MetadataProvider;
use std::borrow::Cow;

/// Smaller corrections, in thousandths of the font size, are left out until they add up.
const MIN_CORRECTION: f32 = 0.05;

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
            for cluster in *piece {
                let ground = line.baseline - cluster.brush.raise;
                let y = sheet.height - top - ground;
                if cluster.is_line_break {
                    // A space keeps the words on both sides apart when the text is copied or read out.
                    if let Some(space) = face.font().charmap().map(' ') {
                        words.show(Shape::Glyph(space.to_u32() as u16), left + cluster.x, y, " ");
                    }
                    continue;
                }
                let letter = &block.text[cluster.text.clone()];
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
                    let (shape, x) = words.used.shape(face, cluster, glyphs, cluster.width / line.stretch, ground);
                    let is_private = letter.contains(is_private);
                    if is_private {
                        words.flush();
                        words.out.push_str(NOT_READ);
                    }
                    words.show(shape, left + x, y, &meaning(face, cluster, glyphs, letter));
                    if is_private {
                        words.flush();
                        words.out.push_str("EMC\n");
                    }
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
    fn show(&mut self, shape: Shape, x: f32, y: f32, meaning: &str) {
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
        self.pen = Some((at + width / 1000.0 * self.size, y));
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
