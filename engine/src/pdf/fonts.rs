//! Puts the used letters of each font in the PDF.

use crate::fonts::{Face, Fonts, Outlines};
use crate::layout::text::{Cluster, Glyph};
use crate::pdf::compose::{Group, Part, add_to_truetype, arrange_postscript};
use crate::pdf::objects::{compressed, dict, name, push_hex, real, text};
use lopdf::{Dictionary, Document, Object, ObjectId};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::raw::types::Tag;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use std::collections::BTreeMap;
use subsetter::GlyphRemapper;

/// What is used from one font file.
pub struct UsedFont {
    pub id: ObjectId,
    glyphs: GlyphRemapper,
    /// Glyphs that are made of others, counted in the smaller font that goes into the PDF.
    groups: Vec<Group>,
    /// The font's characters as the PDF numbers them, starting with the one for missing letters.
    characters: Vec<Character>,
    /// The characters that look like this. Usually that's one. But Latin A and Greek Alpha can share a glyph, and keep
    /// their own meaning when somebody copies the text.
    by_shape: BTreeMap<Shape, Vec<u16>>,
    units_per_em: f32,
}

/// What a character looks like, counted in the font of the template.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Glyph(u16),
    /// Several glyphs, or one that isn't on the line.
    Group(Group),
}

impl Shape {
    /// Nothing to see. The width is in the units of the font.
    pub fn blank(width: f32) -> Shape {
        Shape::Group(Group { parts: Vec::new(), advance: width as u16 })
    }

    /// The same look with another width, and with some more or less room in front of it.
    pub fn with_room(self, front: f32, width: f32) -> Shape {
        let mut parts = match self {
            Shape::Glyph(glyph) => vec![Part { glyph, x: 0, y: 0 }],
            Shape::Group(group) => group.parts,
        };
        parts.iter_mut().for_each(|part| part.x = part.x.saturating_add(front as i16));
        Shape::Group(Group { parts, advance: width as u16 })
    }
}

struct Character {
    look: Look,
    meaning: String,
    /// In thousandths of the font size.
    width: f32,
}

/// What a character looks like, counted in the smaller font that goes into the PDF.
#[derive(Clone, Copy)]
enum Look {
    Glyph(u16),
    /// The position in [`UsedFont::groups`].
    Group(u16),
}

/// The fonts in the order in which the document uses them. The order in which they were loaded must not matter, because
/// the editor loads more fonts than the template file ends up with.
#[derive(Default)]
pub struct UsedFonts(Vec<(usize, UsedFont)>);

impl UsedFonts {
    /// The font for a face, and its name in the PDF.
    pub fn get(&mut self, doc: &mut Document, fonts: &Fonts, face: usize) -> (&mut UsedFont, String) {
        let index = self.0.iter().position(|(known, _)| *known == face).unwrap_or_else(|| {
            let font = UsedFont {
                id: doc.new_object_id(),
                glyphs: GlyphRemapper::new(),
                groups: Vec::new(),
                characters: vec![Character { look: Look::Glyph(0), meaning: NOTHING.into(), width: 0.0 }],
                by_shape: BTreeMap::new(),
                units_per_em: fonts.face(face).font().head().map_or(1000.0, |head| f32::from(head.units_per_em())),
            };
            self.0.push((face, font));
            self.0.len() - 1
        });
        (&mut self.0[index].1, resource_name(index))
    }

    pub fn resources(&self) -> Dictionary {
        let mut resources = Dictionary::new();
        for (index, (_, font)) in self.0.iter().enumerate() {
            resources.set(resource_name(index), font.id);
        }
        resources
    }

    pub fn write(self, doc: &mut Document, fonts: &Fonts) {
        for (face, font) in self.0 {
            font.write(doc, fonts.face(face));
        }
    }
}

/// PDF/A wants every character to stand for something. This is an invisible space without width.
const NOTHING: &str = "\u{200b}";

/// Doesn't start with `F`, so it can't clash with the fonts of an imported page.
fn resource_name(index: usize) -> String {
    format!("Tp{}", index + 1)
}

impl UsedFont {
    /// A length in parts of the font size, in the units of the font.
    pub fn units(&self, length: f32) -> f32 {
        (length * self.units_per_em).round()
    }

    /// What the glyphs of a letter or ligature look like together, and where that starts. They stand on the line at
    /// `ground`, and `width` is how far away the next letter is. A single glyph can have another width of its own that
    /// differs by up to `gap`, in parts of the font size.
    pub fn shape(
        &self,
        face: &Face,
        cluster: &Cluster,
        glyphs: &[Glyph],
        width: f32,
        gap: f32,
        ground: f32,
    ) -> (Shape, f32) {
        let units = |points: f32| self.units(points / cluster.size);
        let font = face.font();
        if let [glyph] = glyphs
            && glyph.y == ground
        {
            let is_far = |distance: f32| distance.abs() > gap * self.units_per_em;
            let has_other_width = || {
                let metrics = font.glyph_metrics(Size::unscaled(), LocationRef::default());
                let usual = metrics.advance_width(GlyphId::new(glyph.id)).unwrap_or(0.0);
                !cluster.is_space && is_far(units(width) - usual)
            };
            // Looking up a width takes a while.
            if gap.is_infinite() || !(is_far(units(glyph.x - cluster.x)) || has_other_width()) {
                return (Shape::Glyph(glyph.id as u16), glyph.x);
            }
        }
        let outlines = font.outline_glyphs();
        let is_visible = |glyph: &&Glyph| {
            let mut ink = Ink(false);
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            outlines.get(GlyphId::new(glyph.id)).is_some_and(|outline| outline.draw(settings, &mut ink).is_ok())
                && ink.0
        };
        let part = |glyph: &Glyph| Part {
            glyph: glyph.id as u16,
            x: units(glyph.x - cluster.x) as i16,
            y: units(ground - glyph.y) as i16,
        };
        let parts = glyphs.iter().filter(is_visible).map(part).collect();
        (Shape::Group(Group { parts, advance: units(width) as u16 }), cluster.x)
    }

    /// The number of the character that looks like this and stands for this text, and its width in thousandths of the
    /// font size.
    pub fn character(&mut self, face: &Face, shape: Shape, meaning: &str) -> (u16, f32) {
        let known = self.by_shape.entry(shape.clone()).or_default();
        for number in known.iter() {
            let character = &self.characters[usize::from(*number)];
            if character.meaning == meaning {
                return (*number, character.width);
            }
        }
        let (look, width) = match shape {
            Shape::Glyph(glyph) => {
                let metrics = face.font().glyph_metrics(Size::unscaled(), LocationRef::default());
                let width = metrics.advance_width(GlyphId::from(glyph)).unwrap_or(0.0);
                (Look::Glyph(self.glyphs.remap(glyph)), width)
            }
            Shape::Group(group) => {
                let parts = group.parts.iter().map(|part| Part { glyph: self.glyphs.remap(part.glyph), ..*part });
                let width = f32::from(group.advance);
                let own = Group { parts: parts.collect(), ..group };
                let index = self.groups.iter().position(|known| *known == own).unwrap_or(self.groups.len());
                if index == self.groups.len() {
                    self.groups.push(own);
                }
                (Look::Group(index as u16), width)
            }
        };
        // Three decimals, as in the file, so that the positions worked out from it are the reader's too.
        let width = (width / self.units_per_em * 1_000_000.0).round() / 1000.0;
        let number = self.characters.len() as u16;
        self.characters.push(Character { look, meaning: meaning.into(), width });
        known.push(number);
        (number, width)
    }

    fn write(self, doc: &mut Document, face: &Face) {
        let font = face.font();
        let base_font = name(&format!(
            "{}+{}",
            self.tag(),
            face.info.postscript_name.replace(|c: char| !c.is_ascii_graphic(), "-")
        ));

        let mut bounds = [0.0; 4];
        if let Ok(head) = font.head() {
            bounds = [head.x_min(), head.y_min(), head.x_max(), head.y_max()].map(f32::from);
        }
        let subset = subsetter::subset(face.data(), 0, &self.glyphs).unwrap_or_else(|_| face.data().to_vec());
        // Glyphs that are made of others come after all others.
        let count = FontRef::new(&subset).and_then(|font| font.maxp()).map_or(0, |maxp| maxp.num_glyphs());
        let glyph = |character: &Character| match character.look {
            Look::Glyph(glyph) => glyph,
            Look::Group(group) => count + group,
        };
        let glyphs: Vec<u16> = self.characters.iter().map(glyph).collect();
        // Most fonts have the glyphs in the order of the characters already.
        let is_in_order = glyphs.iter().enumerate().all(|(number, glyph)| usize::from(*glyph) == number);
        let (key, file) = match face.outlines {
            Outlines::TrueType => {
                let outlines = add_to_truetype(&subset, &self.groups, &mut bounds).unwrap_or(subset);
                let length = Object::Integer(outlines.len() as i64);
                ("FontFile2", compressed(dict([("Length1", length)]), outlines))
            }
            Outlines::PostScript => {
                // Only the outlines. PDF has the widths and the letters that they stand for in places of its own.
                let table = FontRef::new(&subset).ok().and_then(|font| font.table_data(Tag::new(b"CFF ")));
                let mut outlines = table.map(|table| table.as_bytes().to_vec()).unwrap_or_default();
                if !is_in_order {
                    // These fonts can't have a list that leads from characters to glyphs, only a part of the encoding
                    // could. Safari and Preview put the letters in the wrong places then.
                    outlines = arrange_postscript(&outlines, &self.groups, &glyphs, &mut bounds).unwrap_or(outlines);
                }
                ("FontFile3", compressed(dict([("Subtype", name("CIDFontType0C"))]), outlines))
            }
        };
        let file = doc.add_object(file);
        const SYMBOLIC: i64 = 1 << 2;
        let descriptor = describe(doc, face, &base_font, SYMBOLIC, bounds, (key, file));

        let mut descendant = dict([
            ("Type", name("Font")),
            ("BaseFont", base_font.clone()),
            ("CIDSystemInfo", character_system().into()),
            ("FontDescriptor", descriptor.into()),
        ]);
        match face.outlines {
            Outlines::TrueType => {
                descendant.set("Subtype", name("CIDFontType2"));
                let list = if is_in_order {
                    name("Identity")
                } else {
                    let list = glyphs.iter().flat_map(|glyph| glyph.to_be_bytes()).collect();
                    doc.add_object(compressed(Dictionary::new(), list)).into()
                };
                descendant.set("CIDToGIDMap", list);
            }
            Outlines::PostScript => descendant.set("Subtype", name("CIDFontType0")),
        }
        let widths: Vec<Object> = self.characters.iter().map(|character| real(character.width)).collect();
        descendant.set("W", vec![Object::Integer(0), widths.into()]);
        let descendant = doc.add_object(descendant);
        let meanings = (0..).zip(self.characters.iter().map(|character| character.meaning.as_str()));
        let to_unicode = doc.add_object(compressed(Dictionary::new(), to_unicode(4, meanings).into_bytes()));
        let font = dict([
            ("Type", name("Font")),
            ("Subtype", name("Type0")),
            ("BaseFont", base_font),
            ("Encoding", name("Identity-H")),
            ("DescendantFonts", vec![descendant.into()].into()),
            ("ToUnicode", to_unicode.into()),
        ]);
        doc.set_object(self.id, font);
    }

    /// Six letters that depend on the letters in use, as PDF asks for in partly embedded fonts.
    fn tag(&self) -> String {
        let parts = self.groups.iter().flat_map(|group| &group.parts);
        let hash = self
            .glyphs
            .remapped_gids()
            .chain(parts.flat_map(|part| [part.glyph, part.x as u16, part.y as u16]))
            .fold(0xcbf2_9ce4_8422_2325u64, |hash, value| (hash ^ u64::from(value)).wrapping_mul(0x0100_0000_01b3));
        (0..6)
            .scan(hash, |rest, _| {
                let letter = (b'A' + (*rest % 26) as u8) as char;
                *rest /= 26;
                Some(letter)
            })
            .collect()
    }
}

/// What a file says about a font as a whole. `file` is the font itself, with the name of its kind.
pub fn describe(
    doc: &mut Document,
    face: &Face,
    base_font: &Object,
    flags: i64,
    bounds: [f32; 4],
    file: (&str, ObjectId),
) -> ObjectId {
    let font = face.font();
    let units_per_em = font.head().map_or(1000.0, |head| f32::from(head.units_per_em()));
    let scale = |value: f32| real((value / units_per_em * 1000.0).round());
    let (mut ascent, mut descent) = (0.0, 0.0);
    if let Ok(hhea) = font.hhea() {
        ascent = f32::from(hhea.ascender().to_i16());
        descent = f32::from(hhea.descender().to_i16());
    }
    let cap_height = font.os2().ok().and_then(|os2| os2.s_cap_height()).map_or(ascent * 0.75, f32::from);
    let angle = font.post().map_or(0.0, |post| post.italic_angle().to_f64() as f32);
    const ITALIC: i64 = 1 << 6;
    doc.add_object(dict([
        ("Type", name("FontDescriptor")),
        ("FontName", base_font.clone()),
        ("Flags", Object::Integer(if face.info.italic { flags | ITALIC } else { flags })),
        ("FontBBox", bounds.map(scale).to_vec().into()),
        ("ItalicAngle", real(angle)),
        ("Ascent", scale(ascent)),
        ("Descent", scale(descent)),
        ("CapHeight", scale(cap_height)),
        ("StemV", Object::Integer(if face.info.bold { 120 } else { 80 })),
        (file.0, file.1.into()),
    ]))
}

/// The table that lets people copy and search text. `digits` is how long the number of a character is in the text.
pub fn to_unicode<T: ToString>(digits: usize, meanings: impl Iterator<Item = (u16, T)>) -> String {
    let last = "F".repeat(digits);
    let mut out = format!(
        "/CIDInit /ProcSet findresource begin\n12 dict begin\nbegincmap\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\n\
         /CMapName /Adobe-Identity-UCS def\n/CMapType 2 def\n\
         1 begincodespacerange\n<{}> <{last}>\nendcodespacerange\n",
        "0".repeat(digits)
    );
    // One list can't have more entries.
    const MOST: usize = 100;
    let meanings: Vec<(u16, T)> = meanings.collect();
    for meanings in meanings.chunks(MOST) {
        out.push_str(&format!("{} beginbfchar\n", meanings.len()));
        for (number, meaning) in meanings {
            out.push_str(&format!("<{number:0digits$X}> <"));
            meaning.to_string().encode_utf16().for_each(|unit| push_hex(&mut out, unit));
            out.push_str(">\n");
        }
        out.push_str("endbfchar\n");
    }
    out.push_str("endcmap\nCMapName currentdict /CMap defineresource pop\nend\nend");
    out
}

/// Notices whether something is drawn at all.
struct Ink(bool);

impl OutlinePen for Ink {
    fn move_to(&mut self, _: f32, _: f32) {}

    fn line_to(&mut self, _: f32, _: f32) {
        self.0 = true;
    }

    fn quad_to(&mut self, _: f32, _: f32, _: f32, _: f32) {
        self.0 = true;
    }

    fn curve_to(&mut self, _: f32, _: f32, _: f32, _: f32, _: f32, _: f32) {
        self.0 = true;
    }

    fn close(&mut self) {}
}

fn character_system() -> Dictionary {
    dict([("Registry", text("Adobe")), ("Ordering", text("Identity")), ("Supplement", 0.into())])
}
