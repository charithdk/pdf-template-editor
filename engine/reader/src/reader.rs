//! One open PDF, the way the editor uses it.

use crate::analysis::{Font, Place, analyse};
use crate::clean::{self, Form};
use crate::content::{Content, take_apart};
use crate::document::{Document, Paper};
use crate::draw::{Drawing, Node, draw};
use crate::error::{Code, Error, Result};
use crate::library::Library;
use crate::links::links;
use crate::pictures::Picture;
use crate::strings::one_line;
use hayro_interpret::hayro_syntax::Pdf;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Stream, String as Text};
use serde::Serialize;
use serde_json::Value;

/// The name of the template in PDFs that carry their own.
const TEMPLATE: &str = "template.pdftemplate";
/// How many levels a tree of form fields can have.
const MAX_DEPTH: usize = 20;
/// The engine doesn't read more than that of a page that is in pieces.
const MAX_CONTENT: usize = 64 << 20;

pub struct Reader {
    /// The same for every copy of this file, and in practice different for every other.
    name: String,
    document: Document,
    library: Library,
    /// Those of the page that was drawn last.
    pictures: Vec<Picture>,
    /// How many of the fonts the editor knows about.
    known_fonts: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Info {
    /// What a template calls this PDF.
    pub name: String,
    pub title: String,
    /// The language of the text, such as `en-US`, or nothing.
    pub language: String,
    pub pages: Vec<[f64; 2]>,
    /// Changing the document makes its signature invalid.
    pub is_signed: bool,
    pub has_template: bool,
}

/// A page, ready to be edited.
#[derive(Serialize)]
pub struct Opened {
    /// What's on it, in the form that templates have. `None` if it can only be shown.
    pub page: Option<Value>,
    pub fonts: Vec<NewFont>,
    pub drawing: Option<Drawn>,
}

/// A font that came up for the first time. The editor gets its file by its number.
#[derive(Debug, Serialize)]
pub struct NewFont {
    pub number: usize,
    pub family: String,
    pub bold: bool,
    pub italic: bool,
    /// The family for letters that the font doesn't have.
    pub similar: String,
}

#[derive(Serialize)]
pub struct Drawn {
    pub pieces: Vec<Vec<Node>>,
    pub definitions: Vec<Node>,
    /// What kind of file each picture is.
    pub pictures: Vec<&'static str>,
}

struct Apart {
    content: Content,
    /// The instructions of each piece.
    pieces: Vec<Vec<u8>>,
    page: Value,
}

impl Reader {
    /// Opens a PDF. `label` goes into the names of its fonts. `families` are the ones that the editor has anyway.
    pub fn open(file: Vec<u8>, password: &str, label: &str, families: Vec<String>) -> Result<Reader> {
        let name = format!("pdf/{:016x}.pdf", hash(&file));
        let document = Document::open(file, password)?;
        let library = Library::new(label, families);
        Ok(Reader { name, document, library, pictures: Vec::new(), known_fonts: 0 })
    }

    pub fn info(&self) -> Info {
        Info {
            name: self.name.clone(),
            title: self.document.pdf.metadata().title.as_deref().map(one_line).unwrap_or_default(),
            language: self
                .document
                .catalog()
                .get::<Text>(b"Lang")
                .map(|text| one_line(text.as_bytes()))
                .unwrap_or_default(),
            pages: self.document.pdf.pages().iter().map(|page| Paper::new(page).size).collect(),
            is_signed: self.is_signed(),
            has_template: self.template().is_some(),
        }
    }

    /// Takes a page apart and finds out what's on it. Drawing it takes longer than that, and isn't always needed.
    pub fn page(&mut self, index: usize, is_drawn: bool) -> Result<Opened> {
        if self.document.page(index).is_none() {
            return Err(Error::new(Code::InvalidPdf, "There's no such page."));
        }
        let Some(Apart { content, pieces, page }) = self.take_apart(index) else {
            let drawing = is_drawn.then(|| self.draw_as_it_is(index));
            return Ok(Opened { page: None, fonts: Vec::new(), drawing });
        };
        let drawing = is_drawn.then(|| {
            let form = |number| if number == index { Form::Pieces(&content, &pieces) } else { Form::Empty };
            let file = clean::write(&self.document, false, form);
            let drawing = Pdf::new(file).map(|pdf| draw(&pdf, index, &self.document.settings));
            self.keep(drawing.unwrap_or_default())
        });
        let own = self.library.own_fonts().enumerate().skip(self.known_fonts);
        let fonts: Vec<NewFont> = own
            .map(|(number, font)| NewFont {
                number,
                family: font.family.to_owned(),
                bold: font.is_bold,
                italic: font.is_italic,
                similar: font.similar,
            })
            .collect();
        self.known_fonts += fonts.len();
        Ok(Opened { page: Some(page), fonts, drawing })
    }

    /// Draws a page of a PDF that was saved before, in the pieces that it already has.
    pub fn draw_as_it_is(&mut self, index: usize) -> Drawn {
        let drawing = draw(self.document.pdf, index, &self.document.settings);
        self.keep(drawing)
    }

    fn keep(&mut self, drawing: Drawing) -> Drawn {
        let Drawing { pieces, definitions, pictures } = drawing;
        self.pictures = pictures;
        Drawn { pieces, definitions, pictures: self.pictures.iter().map(|picture| picture.kind).collect() }
    }

    /// The file of a picture on the page that was drawn last.
    pub fn picture(&self, number: usize) -> &[u8] {
        self.pictures.get(number).map_or(&[], |picture| &picture.data)
    }

    pub fn font(&self, number: usize) -> &[u8] {
        self.library.own_fonts().nth(number).map_or(&[], |font| font.file)
    }

    /// Writes the PDF for a template. `forms` has a letter for each page: `p` for one in the pieces that
    /// [`Reader::page`] found, `e` for one that isn't needed, and anything else for one that stays as it is.
    pub fn save(&mut self, forms: &str) -> Vec<u8> {
        let forms: Vec<char> = forms.chars().collect();
        let form = |index: usize| forms.get(index).copied().unwrap_or('w');
        let count = self.document.pdf.pages().len();
        let mut apart: Vec<Option<Apart>> = Vec::with_capacity(count);
        for index in 0..count {
            apart.push(if form(index) == 'p' { self.take_apart(index) } else { None });
        }
        clean::write(&self.document, true, |index| match &apart[index] {
            Some(Apart { content, pieces, .. }) => Form::Pieces(content, pieces),
            None if form(index) == 'e' => Form::Empty,
            None => Form::Whole,
        })
    }

    fn take_apart(&mut self, index: usize) -> Option<Apart> {
        let Reader { document, library, .. } = self;
        let page = document.page(index)?;
        let paper = Paper::new(page);
        let content = take_apart(document, page, &paper)?;
        let links = links(document, page, &paper);
        let mut name = |font: &Font| library.name(document, &content.fonts[font.index].dict, font);
        let number = Place { number: index + 1, count: document.pdf.pages().len() };
        let analysis = analyse(document, &content, &paper, &links, number, &mut name)?;
        let mut pieces = Vec::with_capacity(analysis.pieces.len());
        let mut length = 0;
        for atoms in &analysis.pieces {
            pieces.push(content.join(atoms));
            length += pieces.last().map_or(0, Vec::len);
            if length > MAX_CONTENT {
                return None;
            }
        }
        Some(Apart { content, pieces, page: analysis.page })
    }

    /// The template that the PDF was made from, if it's attached.
    pub fn template(&self) -> Option<Vec<u8>> {
        let catalog = self.document.catalog();
        let files = catalog.get::<Array>(b"AF")?;
        files.iter::<Dict>().take(100).find_map(|file| {
            let name = file.get::<Text>(b"UF").or(file.get(b"F"))?;
            let letters: Vec<u8> = name.as_bytes().iter().copied().filter(u8::is_ascii_graphic).collect();
            let data = file.get::<Dict>(b"EF")?.get::<Stream>(b"F")?;
            letters.ends_with(TEMPLATE.as_bytes()).then(|| data.decoded_data().ok().map(|data| data.into_owned()))?
        })
    }

    fn is_signed(&self) -> bool {
        let Some(form) = self.document.catalog().get::<Dict>(b"AcroForm") else { return false };
        let mut fields: Vec<(Dict, usize)> = Vec::new();
        let add = |list: Option<Array<'static>>, depth: usize, fields: &mut Vec<(Dict<'static>, usize)>| {
            fields.extend(list.iter().flat_map(|list| list.iter::<Dict>().take(5000)).map(|field| (field, depth)));
        };
        add(form.get::<Array>(b"Fields"), 0, &mut fields);
        let mut count = 0;
        while let Some((field, depth)) = fields.pop() {
            count += 1;
            if field.get::<Name>(b"FT").as_deref() == Some(b"Sig") && field.contains_key(b"V") {
                return true;
            }
            if depth < MAX_DEPTH && count < 20_000 {
                add(field.get::<Array>(b"Kids"), depth + 1, &mut fields);
            }
        }
        false
    }
}

/// FNV-1a with 64 bits.
fn hash(file: &[u8]) -> u64 {
    file.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3))
}
