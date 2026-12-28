//! The fonts that PDF programs use for what people type into fields. Such a font has at most 256 characters, so the
//! language of the document decides which ones they are, as on Windows.

use crate::fonts::{Face, Fonts, Outlines};
use crate::pdf::compose::with_letters;
use crate::pdf::fonts::{describe, to_unicode};
use crate::pdf::objects::{compressed, dict, name, real};
use lopdf::{Dictionary, Document, Object, ObjectId};
use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{GlyphId, MetadataProvider};
use subsetter::GlyphRemapper;

/// For some languages, the characters that are others than in Western Europe, with the names that Adobe has given to
/// them. `scripts/code-pages.py` has made this list.
const LETTERS: &str = include_str!("letters.txt");

#[derive(Default)]
pub struct TypingFonts(Vec<(usize, ObjectId)>);

/// A character, its number, and its name if it isn't the usual one with this number.
struct Letter<'a> {
    code: u8,
    letter: char,
    name: Option<&'a str>,
}

impl TypingFonts {
    /// What the font for a face is called.
    pub fn name(&mut self, doc: &mut Document, face: usize) -> String {
        let index = self.0.iter().position(|(known, _)| *known == face).unwrap_or_else(|| {
            self.0.push((face, doc.new_object_id()));
            self.0.len() - 1
        });
        resource_name(index)
    }

    pub fn write(self, doc: &mut Document, fonts: &Fonts, language: &str) -> Dictionary {
        let mut resources = Dictionary::new();
        for (index, (face, id)) in self.0.into_iter().enumerate() {
            let font = write_font(doc, fonts.face(face), language);
            doc.set_object(id, font);
            resources.set(resource_name(index), id);
        }
        resources
    }
}

fn resource_name(index: usize) -> String {
    format!("Edit{}", index + 1)
}

/// The characters from 32 to 255.
fn letters(language: &str) -> Vec<Letter<'static>> {
    let language = language.split('-').next().unwrap_or_default().to_ascii_lowercase();
    let lines = LETTERS.lines().filter_map(|line| line.split_once('|'));
    let own = lines.filter(|(languages, _)| languages.split(' ').any(|known| known == language));
    let own = own.flat_map(|(_, letters)| letters.split(' ')).filter_map(|entry| {
        let start = entry.find(|c: char| !c.is_ascii_digit())?;
        let letter = entry[start..].chars().next()?;
        let name = Some(&entry[start + letter.len_utf8()..]);
        Some(Letter { code: entry[..start].parse().ok()?, letter, name })
    });
    let mut letters: Vec<Letter> =
        (32..=255).map(|code| Letter { code, letter: usual_letter(code), name: None }).collect();
    for letter in own {
        let place = usize::from(letter.code) - 32;
        letters[place] = letter;
    }
    letters
}

/// What `WinAnsiEncoding` has at this place. The gaps are bullets.
fn usual_letter(code: u8) -> char {
    const FROM_128: &str = "€•‚ƒ„…†‡ˆ‰Š‹Œ•Ž••‘’“”•–—˜™š›œ•žŸ";
    match code {
        127 => '•',
        128..=159 => FROM_128.chars().nth(usize::from(code) - 128).unwrap_or('•'),
        160 => ' ',
        173 => '-',
        _ => char::from(code),
    }
}

fn write_font(doc: &mut Document, face: &Face, language: &str) -> Dictionary {
    let font = face.font();
    let charmap = font.charmap();
    let glyph = |letter: char| charmap.map(letter).filter(|glyph| glyph.to_u32() > 0);
    let mut letters = letters(language);
    // Without a letter in this font, the program looks for it in another one.
    letters.retain(|letter| letter.name.is_none() || glyph(letter.letter).is_some());

    let mut encoding = dict([("Type", name("Encoding")), ("BaseEncoding", name("WinAnsiEncoding"))]);
    let mut differences: Vec<Object> = Vec::new();
    let mut next = None;
    for Letter { code, name: own, .. } in &letters {
        let Some(own) = own else { continue };
        if next != Some(u16::from(*code)) {
            differences.push(i64::from(*code).into());
        }
        differences.push(name(own));
        next = Some(u16::from(*code) + 1);
    }
    let encoding: Object = if differences.is_empty() {
        name("WinAnsiEncoding")
    } else {
        encoding.set("Differences", differences);
        encoding.into()
    };
    let to_unicode = to_unicode(2, letters.iter().map(|letter| (u16::from(letter.code), letter.letter)));
    let to_unicode = doc.add_object(compressed(Dictionary::new(), to_unicode.into_bytes()));
    let mut entries = dict([("Type", name("Font")), ("Encoding", encoding), ("ToUnicode", to_unicode.into())]);

    let mut glyphs = GlyphRemapper::new();
    let used: Vec<(char, u16)> = letters
        .iter()
        .filter_map(|letter| Some((letter.letter, glyphs.remap(glyph(letter.letter)?.to_u32() as u16))))
        .collect();
    let subset = Some(face).filter(|face| face.outlines == Outlines::TrueType);
    let subset = subset.and_then(|face| subsetter::subset(face.data(), 0, &glyphs).ok());
    let Some(file) = subset.and_then(|subset| with_letters(&subset, &used)) else {
        // Fonts with other outlines can't be put in a file with so few characters. Every program has this one.
        let style = match (face.info.bold, face.info.italic) {
            (false, false) => "Helvetica",
            (true, false) => "Helvetica-Bold",
            (false, true) => "Helvetica-Oblique",
            (true, true) => "Helvetica-BoldOblique",
        };
        entries.set("Subtype", name("Type1"));
        entries.set("BaseFont", name(style));
        return entries;
    };
    // It isn't marked as a part of a font, because it's all that's needed.
    let base_font = name(&face.info.postscript_name.replace(|c: char| !c.is_ascii_graphic(), "-"));
    let length = Object::Integer(file.len() as i64);
    let file = doc.add_object(compressed(dict([("Length1", length)]), file));
    let mut bounds = [0.0; 4];
    if let Ok(head) = font.head() {
        bounds = [head.x_min(), head.y_min(), head.x_max(), head.y_max()].map(f32::from);
    }
    const NONSYMBOLIC: i64 = 1 << 5;
    let descriptor = describe(doc, face, &base_font, NONSYMBOLIC, bounds, ("FontFile2", file));
    let metrics = font.glyph_metrics(Size::new(1000.0), LocationRef::default());
    let width = |code: u8| {
        let letter = letters.iter().find(|letter| letter.code == code).map_or(usual_letter(code), |l| l.letter);
        real(metrics.advance_width(glyph(letter).unwrap_or(GlyphId::new(0))).unwrap_or(0.0).round())
    };
    entries.set("Subtype", name("TrueType"));
    entries.set("BaseFont", base_font);
    entries.set("FirstChar", 32);
    entries.set("LastChar", 255);
    entries.set("Widths", (32..=255).map(width).collect::<Vec<Object>>());
    entries.set("FontDescriptor", descriptor);
    entries
}
