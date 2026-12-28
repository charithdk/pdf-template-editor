//! The fonts for new text. Where a PDF contains the letters that its text uses, new text gets the same ones.

use crate::accents;
use crate::analysis::{Face, Font, Named, plain};
use crate::document::Document;
use crate::opentype::{self, Glyph, Names, UNITS, embolden};
use crate::pen::{Pen, numbers};
use hayro_font::hayro_cmap::BfString;
use hayro_font::{CharCode, FontGlyph, GlyphId, Type3Glyph};
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Number, Object, Stream};
use hayro_interpret::kurbo::{Affine, BezPath, Shape};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Fonts for Chinese or Japanese have many thousands of letters. More than this many would make files too large.
const MAX_GLYPHS: usize = 6000;
/// The table for ligatures has room for a few thousand. Fonts have about ten.
const MAX_LIGATURES: usize = 1000;
/// Documents that were put together from many others have a font for each part.
const MAX_PARTS: usize = 400;

/// What a font is made from.
#[derive(Debug, Clone, PartialEq)]
struct Recipe {
    face: Face,
    /// In percent, and in hundredths and thousandths of the size.
    stretch: i32,
    slant: i32,
    outline: i32,
}

struct Made {
    recipe: Recipe,
    named: Named,
    /// Without one, it's a font that the editor has.
    file: Option<Vec<u8>>,
}

pub struct Library {
    /// The name of the PDF, which goes into the names of its fonts.
    source: String,
    /// The families that the editor has anyway.
    available: Vec<String>,
    /// All fonts of the document, by what they are called.
    fonts: Option<HashMap<Face, Vec<Dict<'static>>>>,
    made: Vec<Made>,
}

/// A font that comes from the PDF.
pub struct OwnFont<'a> {
    pub family: &'a str,
    pub is_bold: bool,
    pub is_italic: bool,
    /// The family that the editor has which looks most like it.
    pub similar: String,
    pub file: &'a [u8],
}

impl Library {
    pub fn new(source: &str, available: Vec<String>) -> Self {
        Library { source: source.to_owned(), available, fonts: None, made: Vec::new() }
    }

    /// The name of the font that new text gets next to text in `font`.
    pub fn name(&mut self, document: &Document, dict: &Dict<'static>, font: &Font) -> Named {
        let mut face = Face::new(dict);
        let mut recipe = Recipe {
            face: face.clone(),
            stretch: (font.stretch * 100.0).round() as i32,
            slant: (font.slant * 100.0).round() as i32,
            outline: (font.outline * 1000.0).round() as i32,
        };
        if (98..=102).contains(&recipe.stretch) {
            recipe.stretch = 100;
        }
        if recipe.slant.abs() < 3 {
            recipe.slant = 0;
        }
        if let Some(made) = self.made.iter().find(|made| made.recipe == recipe) {
            return made.named.clone();
        }
        face.is_bold |= recipe.outline > 0;
        face.is_italic |= recipe.slant != 0;
        let (is_bold, is_italic) = (face.is_bold, face.is_italic);
        let same = self.available.iter().find(|family| plain(family) == plain(&face.family));
        let is_plain = recipe.stretch == 100 && recipe.slant == 0 && recipe.outline == 0;
        let (family, file) = match same.filter(|_| is_plain) {
            Some(family) => (family.clone(), None),
            None => {
                let (family, number) = self.unused_name(&recipe, &face);
                let postscript = postscript(&face, recipe.stretch, number);
                let names = Names { postscript, family: family.clone(), is_bold, is_italic };
                match self.build(document, dict, &recipe, names) {
                    Some(file) => (family, Some(file)),
                    None => (self.similar(&face), None),
                }
            }
        };
        let named = Named { family, is_bold, is_italic, is_own: file.is_some() };
        self.made.push(Made { recipe, named: named.clone(), file });
        named
    }

    /// All fonts so far that come from the PDF.
    pub fn own_fonts(&self) -> impl Iterator<Item = OwnFont<'_>> {
        self.made.iter().filter_map(|made| {
            Some(OwnFont {
                family: &made.named.family,
                is_bold: made.named.is_bold,
                is_italic: made.named.is_italic,
                similar: self.similar(&made.recipe.face),
                file: made.file.as_deref()?,
            })
        })
    }

    /// A name that no other font with this style has, and none that the editor has from before. Also says which one of
    /// this name it is.
    fn unused_name(&self, recipe: &Recipe, face: &Face) -> (String, usize) {
        let mut base = if face.family.is_empty() { "Font".to_owned() } else { face.family.clone() };
        if recipe.stretch != 100 {
            base = format!("{base} {}%", recipe.stretch);
        }
        let is_used = |family: &str| {
            let same = |made: &Made| {
                (&*made.named.family, made.named.is_bold, made.named.is_italic)
                    == (family, face.is_bold, face.is_italic)
            };
            self.made.iter().any(same) || self.available.iter().any(|known| known == family)
        };
        let names = (1..).map(|number| match number {
            1 => (format!("{base} (from {})", self.source), 1),
            _ => (format!("{base} {number} (from {})", self.source), number),
        });
        names.into_iter().find(|(family, _)| !is_used(family)).unwrap_or((base.clone(), 1))
    }

    /// The family that comes closest. Some open fonts have letters that are exactly as wide as those of common ones.
    fn similar(&self, face: &Face) -> String {
        let name = plain(&face.family);
        let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
        let wanted: &[&str] = if has(&["calibri", "carlito"]) {
            &["Carlito", "Liberation Sans"]
        } else if has(&["cambria", "caladea"]) {
            &["Caladea", "Liberation Serif"]
        } else if has(&["courier"]) || face.is_mono {
            &["Liberation Mono"]
        } else if face.is_serif {
            &["Liberation Serif", "Caladea"]
        } else {
            &["Liberation Sans", "Carlito"]
        };
        let find = |name: &str| self.available.iter().find(|family| plain(family) == name);
        let found = find(&name).or_else(|| wanted.iter().find_map(|wanted| find(&plain(wanted))));
        let found = found.or(self.available.first());
        found.cloned().unwrap_or_else(|| "Liberation Sans".to_owned())
    }

    fn build(&mut self, document: &Document, dict: &Dict<'static>, recipe: &Recipe, names: Names) -> Option<Vec<u8>> {
        if !is_embedded(dict) {
            return None;
        }
        let fonts = self.fonts.get_or_insert_with(|| all_fonts(document));
        let others = fonts.get(&recipe.face).map_or(&[][..], |others| others);
        let mut collected = Collected::new(recipe);
        let mut seen = HashSet::new();
        for dict in std::iter::once(dict).chain(others).take(MAX_PARTS) {
            // The same file with the same meaning has nothing new.
            let key = (dict.obj_id(), dict.get_ref(b"ToUnicode"));
            if key.0.is_some() && !seen.insert(key) {
                continue;
            }
            if is_embedded(dict) && may_be_used(document, dict) {
                collected.add(document, dict);
            }
            if collected.glyphs.len() > MAX_GLYPHS {
                break;
            }
        }
        collected.finish(names, recipe)
    }
}

/// The name that the font has inside of new PDFs.
fn postscript(face: &Face, stretch: i32, number: usize) -> String {
    let mut name: String = face.family.chars().filter(char::is_ascii_alphanumeric).collect();
    if name.is_empty() {
        name.push_str("Font");
    }
    if stretch != 100 {
        name.push_str(&stretch.to_string());
    }
    if number > 1 {
        name.push_str(&format!("No{number}"));
    }
    match (face.is_bold, face.is_italic) {
        (false, false) => {}
        (true, false) => name.push_str("-Bold"),
        (false, true) => name.push_str("-Italic"),
        (true, true) => name.push_str("-BoldItalic"),
    }
    name
}

fn descriptor(dict: &Dict<'static>) -> Dict<'static> {
    let inner = dict.get::<Array>(b"DescendantFonts").and_then(|fonts| fonts.iter::<Dict>().next());
    inner.as_ref().unwrap_or(dict).get::<Dict>(b"FontDescriptor").unwrap_or_default()
}

fn font_file(dict: &Dict<'static>) -> Option<Stream<'static>> {
    let descriptor = descriptor(dict);
    [&b"FontFile2"[..], b"FontFile3", b"FontFile"].iter().find_map(|key| descriptor.get::<Stream>(*key))
}

fn is_embedded(dict: &Dict<'static>) -> bool {
    dict.contains_key(b"CharProcs") || font_file(dict).is_some()
}

/// The outline of a letter that is a small drawing of its own. Some of them are pictures, which can't become one.
fn drawing(letter: &Type3Glyph<'static>) -> Option<BezPath> {
    let program = letter.program()?.decoded_data().ok()?;
    let mut outline = BezPath::new();
    let mut pen = Pen::default();
    let mut matrix = Affine::IDENTITY;
    let mut stack = Vec::new();
    let mut has_colors = false;
    let mut instructions = UntypedIter::new(&program);
    while let Some(instruction) = instructions.next() {
        let operands: Vec<&Object<'_>> = instruction.operands().collect();
        match &**instruction.operator {
            operator if pen.follow(operator, &operands) => {}
            b"d0" => has_colors = true,
            b"q" if stack.len() < 100 => stack.push(matrix),
            b"Q" => matrix = stack.pop().unwrap_or(matrix),
            b"cm" => matrix *= Affine::new(numbers(&operands)?),
            b"f" | b"F" | b"f*" => outline.extend(matrix * std::mem::take(&mut pen.path)),
            b"n" => pen.path = BezPath::new(),
            b"g" | b"rg" | b"k" | b"cs" | b"sc" | b"scn" if has_colors => return None,
            b"S" | b"s" | b"B" | b"B*" | b"b" | b"b*" | b"sh" | b"Do" | b"BI" | b"BT" => return None,
            _ => {}
        }
    }
    Some(Affine::scale(1000.0) * letter.font().matrix() * outline)
}

/// Font files can say that they may only be used to show a document, not to change it.
fn may_be_used(document: &Document, dict: &Dict<'static>) -> bool {
    let Some(font) = document.font(dict) else { return false };
    let code = font.read_code(&[0, 0], 0);
    let FontGlyph::Outline(glyph) = font.glyph(font.map_code(code), code) else { return true };
    let Some(data) = glyph.font_data() else { return true };
    let data: &[u8] = (*data.data).as_ref();
    let number = |at: usize| data.get(at..at + 2).map(|bytes| usize::from(u16::from_be_bytes([bytes[0], bytes[1]])));
    let tables = number(4).unwrap_or(0).min(64);
    let entry = (0..tables).map(|i| 12 + 16 * i).find(|at| data.get(*at..at + 4) == Some(b"OS/2"));
    let offset = entry.and_then(|at| Some(number(at + 8)? << 16 | number(at + 10)?));
    let Some(kind) = offset.and_then(|offset| number(offset + 8)) else { return true };
    // 2 means not at all, 4 only for viewing and printing, and 8 also for editing.
    kind & 0b1110 == 0 || kind & 0b1000 != 0
}

/// The fonts of all pages and forms.
fn all_fonts(document: &Document) -> HashMap<Face, Vec<Dict<'static>>> {
    let mut fonts: HashMap<Face, Vec<Dict<'static>>> = HashMap::new();
    let mut seen = HashSet::new();
    let mut forms: Vec<Dict<'static>> = Vec::new();
    let mut add = |resources: &Dict<'static>, forms: &mut Vec<Dict<'static>>| {
        let list = resources.get::<Dict>(b"Font").unwrap_or_default();
        for font in list.keys().filter_map(|name| list.get::<Dict>(name)) {
            if font.obj_id().is_none_or(|id| seen.insert(id)) {
                fonts.entry(Face::new(&font)).or_default().push(font);
            }
        }
        let objects = resources.get::<Dict>(b"XObject").unwrap_or_default();
        for object in objects.keys().filter_map(|name| objects.get::<Stream>(name)) {
            if object.dict().get::<Name>(b"Subtype").as_deref() == Some(b"Form") && seen.insert(object.obj_id()) {
                forms.extend(object.dict().get::<Dict>(b"Resources"));
            }
        }
    };
    for page in document.pdf.pages().iter().take(3000) {
        let mut raw = Some(page.raw().clone());
        for _ in 0..20 {
            let Some(dict) = raw else { break };
            if let Some(resources) = dict.get::<Dict>(b"Resources") {
                add(&resources, &mut forms);
                break;
            }
            raw = dict.get::<Dict>(b"Parent");
        }
        while let Some(form) = forms.pop() {
            add(&form, &mut forms);
        }
    }
    fonts
}

/// The letters found so far.
struct Collected {
    matrix: Affine,
    stretch: f64,
    outline: f64,
    glyphs: Vec<Glyph>,
    characters: BTreeMap<char, u16>,
    ligatures: BTreeMap<String, u16>,
    ascent: f64,
    descent: f64,
}

impl Collected {
    fn new(recipe: &Recipe) -> Self {
        let stretch = f64::from(recipe.stretch) / 100.0;
        let scale = UNITS / 1000.0;
        Collected {
            matrix: Affine::new([scale * stretch, 0.0, scale * f64::from(recipe.slant) / 100.0, scale, 0.0, 0.0]),
            stretch,
            outline: f64::from(recipe.outline) / 1000.0 * UNITS / 2.0,
            glyphs: vec![Glyph { outline: BezPath::new(), advance: UNITS as u16 / 2 }],
            characters: BTreeMap::new(),
            ligatures: BTreeMap::new(),
            ascent: 0.0,
            descent: 0.0,
        }
    }

    fn add(&mut self, document: &Document, dict: &Dict<'static>) {
        let Some(font) = document.font(dict).filter(hayro_font::Font::is_horizontal) else { return };
        let descriptor = descriptor(dict);
        let number = |key: &[u8]| descriptor.get::<Number>(key).map_or(0.0, |number| number.as_f64());
        self.ascent = self.ascent.max(number(b"Ascent"));
        self.descent = self.descent.max(number(b"Descent").abs());
        let is_wide = dict.get::<Name>(b"Subtype").as_deref() == Some(b"Type0");
        let mut codes: Vec<CharCode> = Vec::new();
        for first in 0..=255 {
            if !is_wide {
                codes.push(font.read_code(&[first], 0));
                continue;
            }
            for second in 0..=255 {
                let code = font.read_code(&[first, second], 0);
                codes.push(code);
                if code.len == 1 {
                    break;
                }
            }
        }
        for code in codes {
            let id = font.map_code(code);
            if id == GlyphId::NOTDEF {
                continue;
            }
            let glyph = font.glyph(id, code);
            let text = match &glyph {
                FontGlyph::Outline(glyph) => glyph.as_unicode(),
                FontGlyph::Type3(glyph) => glyph.as_unicode(),
            };
            let Some(text) = text else { continue };
            let text = match text {
                BfString::Char(char) => char.to_string(),
                BfString::String(text) => text,
            };
            let mut chars = text.chars();
            let (Some(first), rest) = (chars.next(), chars.next()) else { continue };
            if first.is_control() || text.contains('\u{FFFD}') || text.chars().count() > 4 {
                continue;
            }
            let is_known = match rest {
                None => self.characters.contains_key(&first),
                Some(_) => self.ligatures.contains_key(&text),
            };
            if is_known {
                continue;
            }
            let outline = match &glyph {
                FontGlyph::Outline(glyph) => Some(glyph.outline()),
                FontGlyph::Type3(glyph) => drawing(glyph),
            };
            let Some(outline) = outline else { continue };
            let advance = font.code_advance(code).x * self.stretch;
            // Without an outline, only a space makes sense. Fonts list many letters that they don't contain. Others
            // are there, but nobody wrote down how wide they are, because the document doesn't use them.
            let is_space = text.chars().all(char::is_whitespace);
            let is_mark =
                matches!(first, '\u{300}'..='\u{36F}' | '\u{E31}' | '\u{E34}'..='\u{E3A}' | '\u{E47}'..='\u{E4E}');
            if advance < 1.0 && !is_mark {
                continue;
            }
            if (outline.elements().is_empty() != is_space)
                || !(0.0..=8000.0).contains(&advance)
                || self.glyphs.len() > MAX_GLYPHS
            {
                continue;
            }
            let mut outline = Affine::scale_non_uniform(font.glyph_stretch(id, code), 1.0) * outline;
            outline = self.matrix * outline;
            if self.outline > 0.0 {
                outline = embolden(&outline, self.outline);
            }
            let index = self.glyphs.len() as u16;
            self.glyphs.push(Glyph { outline, advance: (advance * UNITS / 1000.0).round() as u16 });
            match rest {
                None => {
                    self.characters.insert(first, index);
                }
                Some(_) => {
                    self.ligatures.insert(text, index);
                }
            }
        }
    }

    /// Adds the letters that text puts together from a letter and an accent.
    fn add_accents(&mut self, is_italic: bool) {
        let top = |glyph: &Glyph| glyph.outline.bounding_box().y1;
        let small = "xvzuneo".chars().find_map(|char| self.characters.get(&char));
        // Accents are made for small letters.
        let usual = small.map_or(0.45 * UNITS, |index| top(&self.glyphs[usize::from(*index)]));
        for [accent, letter, together] in accents::all() {
            let glyph = |char: char| self.characters.get(&char).map(|index| &self.glyphs[usize::from(*index)]);
            let (Some(accent), Some(letter), None) = (glyph(accent), glyph(letter), glyph(together)) else { continue };
            let is_below = accent.outline.bounding_box().center().y < 0.0;
            let higher = top(letter) - usual;
            let up = if is_below || higher < 0.03 * UNITS { 0.0 } else { higher };
            let middle = (f64::from(letter.advance) - f64::from(accent.advance)) / 2.0;
            let right = middle + if is_italic { 0.2 * up } else { 0.0 };
            let mut outline = letter.outline.clone();
            outline.extend(Affine::translate((right, up)) * accent.outline.clone());
            let advance = letter.advance;
            self.characters.insert(together, self.glyphs.len() as u16);
            self.glyphs.push(Glyph { outline, advance });
        }
    }

    fn finish(mut self, names: Names, recipe: &Recipe) -> Option<Vec<u8>> {
        // These look the same, and files use one or the other.
        for (a, b) in
            [(' ', '\u{A0}'), ('-', '\u{2010}'), ('-', '\u{AD}'), ('\u{B5}', '\u{3BC}'), ('\u{2022}', '\u{F0B7}')]
        {
            match (self.characters.get(&a).copied(), self.characters.get(&b).copied()) {
                (Some(glyph), None) => self.characters.insert(b, glyph),
                (None, Some(glyph)) => self.characters.insert(a, glyph),
                _ => None,
            };
        }
        // Letters that only exist as a ligature of their own kind.
        for (char, letters) in
            [('\u{FB00}', "ff"), ('\u{FB01}', "fi"), ('\u{FB02}', "fl"), ('\u{FB03}', "ffi"), ('\u{FB04}', "ffl")]
        {
            if let Some(glyph) = self.characters.get(&char) {
                self.ligatures.entry(letters.to_owned()).or_insert(*glyph);
            }
        }
        if self.characters.keys().all(|char| char.is_whitespace()) {
            return None;
        }
        self.add_accents(names.is_italic);
        if !self.characters.contains_key(&' ') {
            // Some programs only move on instead of writing spaces.
            let width = if recipe.face.is_mono {
                let widths = self.glyphs[1..].iter().map(|glyph| glyph.advance);
                widths.max().unwrap_or(1200)
            } else {
                (UNITS * self.stretch * if recipe.face.family.starts_with("Computer Modern") { 0.333 } else { 0.25 })
                    as u16
            };
            let index = self.glyphs.len() as u16;
            self.glyphs.push(Glyph { outline: BezPath::new(), advance: width });
            self.characters.insert(' ', index);
            self.characters.insert('\u{A0}', index);
        }
        let characters = &self.characters;
        let ligatures = self.ligatures.iter().filter_map(|(text, glyph)| {
            let letters: Option<Vec<u16>> = text.chars().map(|char| characters.get(&char).copied()).collect();
            Some((letters?, *glyph))
        });
        let ligatures = ligatures.take(MAX_LIGATURES).collect();
        let part = |value: f64, usual: f64| if (300.0..2000.0).contains(&value) { value } else { usual };
        let (ascent, descent) = (part(self.ascent, 900.0), self.descent.clamp(100.0, 600.0));
        let font = opentype::Font {
            names,
            characters: self.characters,
            glyphs: self.glyphs,
            ligatures,
            ascent: (ascent * UNITS / 1000.0) as i16,
            descent: -(descent * UNITS / 1000.0) as i16,
            is_mono: recipe.face.is_mono,
        };
        Some(font.write())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hayro_interpret::kurbo::Rect;

    #[test]
    fn letters_and_accents_are_put_together() {
        let recipe = Recipe { face: Face::new(&Dict::empty()), stretch: 100, slant: 0, outline: 0 };
        let mut collected = Collected::new(&recipe);
        let parts = [
            ('x', 1000, [100.0, 0.0, 900.0, 900.0]),
            ('ı', 500, [150.0, 0.0, 350.0, 910.0]),
            ('O', 1600, [100.0, 0.0, 1500.0, 1400.0]),
            ('c', 900, [100.0, 0.0, 800.0, 900.0]),
            ('´', 1000, [400.0, 1000.0, 600.0, 1300.0]),
            ('¸', 900, [300.0, -400.0, 500.0, 0.0]),
        ];
        for (char, advance, [x0, y0, x1, y1]) in parts {
            collected.characters.insert(char, collected.glyphs.len() as u16);
            collected.glyphs.push(Glyph { outline: Rect::new(x0, y0, x1, y1).to_path(0.1), advance });
        }
        collected.add_accents(false);
        let mut look = |char: char| {
            let glyph = &collected.glyphs[usize::from(collected.characters.remove(&char).unwrap())];
            (glyph.advance, glyph.outline.bounding_box())
        };
        // The accent is as far above the letter as above a small one, and in the middle.
        assert_eq!(look('Ó'), (1600, Rect::new(100.0, 0.0, 1500.0, 1800.0)));
        assert_eq!(look('í'), (500, Rect::new(150.0, 0.0, 350.0, 1300.0)));
        assert_eq!(look('ć'), (900, Rect::new(100.0, 0.0, 800.0, 1300.0)));
        assert_eq!(look('ç'), (900, Rect::new(100.0, -400.0, 800.0, 900.0)));
        let rest: String = collected.characters.keys().collect();
        assert_eq!(rest, "Ocx´¸ı");
    }
}
