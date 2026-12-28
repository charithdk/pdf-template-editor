//! The fonts of one template. Fonts installed on the computer are never used, so a page looks the same everywhere.

use crate::error::{Code, Error, Result};
use crate::layout::text::Brush;
use parley::fontique::{Attributes, Blob, Collection, CollectionOptions, FontWidth, QueryStatus, SourceCache};
use parley::{FontContext, FontStyle, FontWeight, LayoutContext};
use serde::Serialize;
use skrifa::raw::TableProvider;
use skrifa::string::StringId;
use skrifa::{FontRef, MetadataProvider};
use std::ops::Range;

pub struct Fonts {
    pub(crate) context: FontContext,
    pub(crate) layout_context: LayoutContext<Brush>,
    faces: Vec<Face>,
}

/// One font file, such as Carlito Bold.
pub struct Face {
    data: Blob<u8>,
    pub info: FaceInfo,
    pub outlines: Outlines,
}

/// The two ways in which font files describe their letters. PDF treats them differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outlines {
    /// Usually in files that end in `.ttf`.
    TrueType,
    /// Usually in files that end in `.otf`.
    PostScript,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FaceInfo {
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    pub postscript_name: String,
}

impl Face {
    pub fn data(&self) -> &[u8] {
        self.data.data()
    }

    /// The font file again, without a copy.
    pub fn blob(&self) -> Blob<u8> {
        self.data.clone()
    }

    pub fn font(&self) -> FontRef<'_> {
        FontRef::new(self.data()).expect("the font was readable when it was added")
    }
}

impl Default for Fonts {
    fn default() -> Self {
        Fonts {
            context: FontContext {
                collection: Collection::new(CollectionOptions { shared: false, system_fonts: false }),
                source_cache: SourceCache::default(),
            },
            layout_context: LayoutContext::new(),
            faces: Vec::new(),
        }
    }
}

impl Fonts {
    /// Adds a TTF or OTF font. If there is one with the same name and style already, that one stays.
    pub fn add(&mut self, data: Vec<u8>) -> Result<&FaceInfo> {
        let (info, outlines) = inspect(&data)?;
        let same = |face: &Face| {
            (&face.info.family, face.info.bold, face.info.italic) == (&info.family, info.bold, info.italic)
        };
        if let Some(index) = self.faces.iter().position(same) {
            return Ok(&self.faces[index].info);
        }
        let blob = Blob::from(data);
        let added = self.context.collection.register_fonts(blob.clone(), None);
        // The name to ask for is the one the text library filed the font under.
        let family = added.first().and_then(|(id, _)| self.context.collection.family_name(*id)).map(str::to_string);
        let Some(family) = family else {
            return Err(Error::new(Code::InvalidFont, "This font can't be read."));
        };
        self.faces.push(Face { data: blob, info: FaceInfo { family, ..info }, outlines });
        Ok(&self.faces[self.faces.len() - 1].info)
    }

    pub fn has_family(&self, family: &str) -> bool {
        self.faces.iter().any(|face| face.info.family == family)
    }

    pub fn face(&self, index: usize) -> &Face {
        &self.faces[index]
    }

    pub fn faces(&self) -> impl Iterator<Item = &Face> {
        self.faces.iter()
    }

    pub fn infos(&self) -> impl Iterator<Item = &FaceInfo> {
        self.faces.iter().map(|face| &face.info)
    }

    /// The name of each family, in the order in which they were added.
    pub fn families(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for info in self.infos() {
            if !names.contains(&info.family) {
                names.push(info.family.clone());
            }
        }
        names
    }

    /// The face a laid-out piece of text uses.
    pub(crate) fn index_of(&self, blob_id: u64) -> usize {
        self.faces.iter().position(|face| face.data.id() == blob_id).unwrap_or(0)
    }

    /// The face that comes closest to what is asked for.
    pub fn pick(&mut self, family: &str, bold: bool, italic: bool) -> Option<usize> {
        let mut found = None;
        let FontContext { collection, source_cache } = &mut self.context;
        let mut query = collection.query(source_cache);
        query.set_families([family]);
        query.set_attributes(Attributes::new(FontWidth::NORMAL, style(italic), weight(bold)));
        query.matches_with(|font| {
            found = Some(font.blob.id());
            QueryStatus::Stop
        });
        drop(query);
        found.map(|id| self.index_of(id))
    }

    /// The face of a family in this style, or else another one of the family.
    pub fn find(&self, family: &str, bold: bool, italic: bool) -> Option<usize> {
        let is_right = |info: &FaceInfo| info.family == family && (info.bold, info.italic) == (bold, italic);
        self.infos().position(is_right).or_else(|| self.infos().position(|info| info.family == family))
    }

    /// The words that this font can't show completely, because some of their letters aren't in it.
    pub fn incomplete_words(&mut self, family: &str, bold: bool, italic: bool, text: &str) -> Vec<Range<usize>> {
        let Some(index) = self.pick(family, bold, italic) else { return Vec::new() };
        let font = self.face(index).font();
        let letters = font.charmap();
        let is_missing =
            |c: char| !c.is_whitespace() && !c.is_control() && letters.map(c).is_none_or(|id| id.to_u32() == 0);
        let mut words = Vec::new();
        let mut start = 0;
        for part in text.split_inclusive(char::is_whitespace) {
            let end = start + part.len();
            if part.contains(is_missing) {
                words.push(start..start + part.trim_end().len());
            }
            start = end;
        }
        words
    }
}

pub fn style(italic: bool) -> FontStyle {
    if italic { FontStyle::Italic } else { FontStyle::Normal }
}

pub fn weight(bold: bool) -> FontWeight {
    if bold { FontWeight::BOLD } else { FontWeight::NORMAL }
}

fn inspect(data: &[u8]) -> Result<(FaceInfo, Outlines)> {
    let unreadable = || Error::new(Code::InvalidFont, "This isn't a font file, or it's damaged.");
    let font = FontRef::new(data).map_err(|_| unreadable())?;
    let name = |id| font.localized_strings(id).english_or_first().map(|s| s.to_string());
    let family =
        name(StringId::TYPOGRAPHIC_FAMILY_NAME).or_else(|| name(StringId::FAMILY_NAME)).ok_or_else(unreadable)?;
    if font.head().is_err() || font.hhea().is_err() || font.hmtx().is_err() || font.cmap().is_err() {
        return Err(unreadable());
    }
    if font.fvar().is_ok() {
        let message = format!(
            "{family} is a variable font, which isn't supported yet. Use a file for each style, such as regular and bold."
        );
        return Err(Error::new(Code::InvalidFont, message));
    }
    let outlines = if font.glyf().is_ok() && font.loca(None).is_ok() {
        Outlines::TrueType
    } else if font.cff().is_ok() {
        Outlines::PostScript
    } else {
        let message = format!("{family} doesn't contain the outlines of its letters in a form that PDF supports.");
        return Err(Error::new(Code::InvalidFont, message));
    };
    // Bits 0 to 3 of fsType hold the licence. 2 means "may not be embedded".
    if font.os2().is_ok_and(|os2| os2.fs_type() & 0x000F == 0x0002) {
        return Err(Error::new(
            Code::InvalidFont,
            format!("The licence of {family} doesn't allow putting it in documents."),
        ));
    }
    let attributes = font.attributes();
    let info = FaceInfo {
        family,
        bold: attributes.weight.value() >= 600.0,
        italic: attributes.style != skrifa::attribute::Style::Normal,
        postscript_name: name(StringId::POSTSCRIPT_NAME).unwrap_or_else(|| "Font".into()),
    };
    Ok((info, outlines))
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn file(name: &str) -> Vec<u8> {
        let is_ours = ["Carlito", "Liberation", "Template"].iter().any(|start| name.starts_with(start));
        let folder = if is_ours { "packages/pdf-template-editor/fonts" } else { "parity/fonts" };
        std::fs::read(format!("{}/../{folder}/{name}.ttf", env!("CARGO_MANIFEST_DIR"))).unwrap()
    }

    pub fn carlito() -> Fonts {
        let mut fonts = Fonts::default();
        for name in ["Carlito-Regular", "Carlito-Bold", "Carlito-Italic", "Carlito-BoldItalic"] {
            fonts.add(file(name)).unwrap();
        }
        fonts
    }

    #[test]
    fn knows_and_picks_faces() {
        let mut fonts = carlito();
        assert_eq!(
            fonts.face(3).info,
            FaceInfo {
                family: "Carlito".into(),
                bold: true,
                italic: true,
                postscript_name: "Carlito-BoldItalic".into()
            }
        );
        assert_eq!(
            [(false, false), (true, false), (false, true), (true, true)].map(|(b, i)| fonts.pick("Carlito", b, i)),
            [Some(0), Some(1), Some(2), Some(3)]
        );
        assert_eq!(fonts.pick("Nothing", false, false), None);
        assert!(fonts.has_family("Carlito") && !fonts.has_family("Nothing"));
    }

    #[test]
    fn keeps_the_first_of_two_fonts_with_the_same_name() {
        let mut fonts = carlito();
        let faces = fonts.faces.len();
        assert_eq!(fonts.add(file("Carlito-Bold")).unwrap().postscript_name, "Carlito-Bold");
        assert_eq!(fonts.faces.len(), faces);
    }

    #[test]
    fn refuses_what_is_not_a_font() {
        assert_eq!(Fonts::default().add(b"hello".to_vec()).unwrap_err().code, Code::InvalidFont);
        let mut cut = file("Carlito-Regular");
        cut.truncate(20_000);
        assert_eq!(Fonts::default().add(cut).unwrap_err().code, Code::InvalidFont);
    }
}
