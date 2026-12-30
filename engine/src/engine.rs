//! What the libraries can do with a template.

use crate::attachments::{Attachments, Relationship};
use crate::barcodes::BarcodeKind;
use crate::content::{Block, Details, Filler, Values};
use crate::data::{self, Data, Typed};
use crate::editor::Editor;
use crate::error::{Code, Error, Problem, Result};
use crate::existing::{ExistingPdf, ExistingPdfs};
use crate::fonts::{FaceInfo, Fonts, Outlines};
use crate::format::Format;
use crate::images::{AllImages, ImageInfo, Images};
use crate::json;
use crate::layout;
use crate::layout::Pages;
use crate::layout::flow::Shaped;
use crate::layout::furniture::{Furniture, Pair};
use crate::layout::text::Shaper;
use crate::package::{self, Files};
use crate::pdf;
use crate::pdf::attached::Attached;
use crate::pdf::options::Options;
use crate::reduce::Used;
use crate::review::{self, Review, Subject};
use crate::svg::Typefaces;
use crate::template::{Input, PageSetup, PdfPage, Template};
use serde::Serialize;
use serde_json::{Map, Value};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

/// A template with its fonts, images and existing PDFs.
#[derive(Default)]
pub struct Engine {
    pub(crate) fonts: Fonts,
    pub(crate) images: Images,
    pdfs: ExistingPdfs,
    attachments: Attachments,
    open: Option<Open>,
    pub(crate) editor: Option<Editor>,
    pub(crate) next_id: Cell<u32>,
}

struct Open {
    template: Template,
    /// The document as it was given, because saving must not change it.
    json: String,
    /// The fonts for text in drawings that come with the data.
    typefaces: Typefaces,
}

/// The name of the template itself, if it's attached to a PDF.
const ATTACHED_TEMPLATE: &str = "template.pdftemplate";

/// The texts of a document with the data filled in.
struct Filled {
    details: Details,
    header: Vec<Block>,
    body: Vec<Block>,
    footer: Vec<Block>,
    /// Header and footer of the first page, and of pages with an even number, if they are different there.
    first: Option<(Vec<Block>, Vec<Block>)>,
    even: Option<(Vec<Block>, Vec<Block>)>,
    /// The images that came with the data.
    images: Images,
}

/// A document that is ready to be written.
struct Finished {
    details: Details,
    pages: Pages,
    /// The images that came with the data.
    images: Images,
}

/// A value the way a format prints it.
#[derive(Debug, PartialEq, Serialize)]
pub struct Printed {
    #[serde(skip_serializing_if = "Option::is_none")]
    text: Option<String>,
    /// What's wrong with the format or the value.
    #[serde(skip_serializing_if = "Option::is_none")]
    problem: Option<String>,
}

#[derive(Serialize)]
struct Info<'a> {
    title: &'a str,
    language: &'a str,
    inputs: &'a [Input],
    sample: &'a Map<String, Value>,
}

impl Engine {
    /// Makes a font available to documents that are opened with [`Engine::open_document`].
    pub fn add_font(&mut self, font: Vec<u8>) -> Result<&FaceInfo> {
        self.fonts.add(font)
    }

    /// The names and styles of all fonts that documents can use.
    pub fn fonts(&self) -> Vec<&FaceInfo> {
        self.fonts.infos().collect()
    }

    /// Makes an image available to documents, which use it by its name. Without one, the image gets a name.
    pub fn add_image(&mut self, name: Option<String>, image: Vec<u8>) -> Result<ImageInfo> {
        self.images.add(name, image, &Typefaces::all(&self.fonts))
    }

    /// The file of an image that was added or came with the template.
    pub fn image(&self, name: &str) -> Result<&[u8]> {
        let missing = || Error::new(Code::InvalidImage, format!("There is no image called {name}."));
        self.images.get(name).map(|picture| picture.data.as_slice()).ok_or_else(missing)
    }

    /// Makes a PDF available to documents that have pages from it. The name starts with `pdf/`. Only what the reader for
    /// existing PDFs wrote will do.
    pub fn add_pdf(&mut self, name: String, pdf: Vec<u8>) -> Result<()> {
        self.pdfs.add(name, pdf)
    }

    /// The file of a PDF that was added or came with the template.
    pub fn pdf(&self, name: &str) -> Result<&[u8]> {
        let missing = || Error::new(Code::InvalidTemplate, format!("There is no PDF called {name}."));
        self.pdfs.get(name).map(ExistingPdf::file).ok_or_else(missing)
    }

    /// Makes a file available to documents, which attach it to every PDF. The name starts with `attachments/`.
    pub fn add_attachment(&mut self, name: String, content: Vec<u8>) -> Result<()> {
        self.attachments.add(name, content)
    }

    /// The content of a file that was added or came with the template.
    pub fn attachment(&self, name: &str) -> Result<&[u8]> {
        let missing = || Error::new(Code::InvalidTemplate, format!("There is no attachment called {name}."));
        self.attachments.get(name).map(Vec::as_slice).ok_or_else(missing)
    }

    /// Says what's wrong with a text for a kind of barcode, if anything is.
    pub fn check_barcode(&self, kind: &str, text: &str) -> Result<Option<String>> {
        let kind: BarcodeKind = serde_json::from_value(kind.into())
            .map_err(|error| Error::new(Code::InvalidTemplate, error.to_string()))?;
        Ok(kind.problem(text))
    }

    /// Prints a value of the data, or says what's wrong with the format. Both are JSON. The language is that of the
    /// document.
    pub fn print_value(&self, value: &str, format: &str, language: &str) -> Result<Printed> {
        let unreadable =
            |e: serde_json::Error| Error::new(Code::InvalidTemplate, format!("The format can't be read: {e}."));
        let format: Format = json::read(format).map_err(unreadable)?;
        let value: Value = json::read(value).map_err(unreadable)?;
        let problem = format.problem();
        let value = Typed::read(&value, format.kind()).filter(|_| problem.is_none());
        Ok(Printed { text: value.map(|value| value.print(Some(&format), language)), problem })
    }

    /// Opens a `.pdftemplate` file. It brings its own fonts, images, existing PDFs and attachments.
    pub fn open_file(&mut self, file: &[u8]) -> Result<()> {
        let mut files = package::read(file)?;
        let missing = || Error::new(Code::InvalidTemplate, "This isn't a .pdftemplate file: it has no template.json.");
        let json = String::from_utf8(files.remove(package::TEMPLATE).ok_or_else(missing)?)
            .map_err(|_| Error::new(Code::InvalidTemplate, "The template can't be read: it isn't UTF-8 text."))?;
        let (mut fonts, mut images, mut pdfs) = (Fonts::default(), Images::default(), ExistingPdfs::default());
        let mut attachments = Attachments::default();
        for (name, content) in files {
            if name.starts_with(package::FONTS) {
                fonts.add(content)?;
            } else if name.starts_with(package::IMAGES) {
                // The fonts come first.
                images.add(Some(name), content, &Typefaces::all(&fonts))?;
            } else if name.starts_with(package::PDFS) {
                pdfs.add(name, content)?;
            } else if name.starts_with(package::ATTACHMENTS) {
                attachments.add(name, content)?;
            }
        }
        (self.fonts, self.images, self.pdfs, self.attachments) = (fonts, images, pdfs, attachments);
        self.open_document(json)
    }

    /// Opens a document that uses the fonts, images, existing PDFs and attachments added before.
    pub fn open_document(&mut self, json: String) -> Result<()> {
        self.open = None;
        let template = Template::parse(&json)?;
        self.check_files(&template)?;
        template.pdf_pages().try_for_each(|page| self.check_page(page))?;
        let typefaces = Typefaces::of(&template, &self.fonts);
        self.open = Some(Open { template, json, typefaces });
        Ok(())
    }

    /// Finds fonts, images and attachments that the template needs, but that nobody added.
    fn check_files(&self, template: &Template) -> Result<()> {
        let missing = |what: &str, name: &str| {
            let message = format!("The template needs the {what} {name}, which isn't included.");
            Err(Error::new(Code::InvalidTemplate, message))
        };
        if let Some((family, _, _)) = template.fonts_used().iter().find(|font| !self.fonts.has_family(&font.0)) {
            return missing("font", family);
        }
        if let Some(name) = template.images_used().into_iter().find(|name| self.images.get(name).is_none()) {
            return missing("image", name);
        }
        match template.attachments.iter().find(|file| self.attachments.get(&file.file).is_none()) {
            Some(attachment) => missing("attachment", &attachment.file),
            None => Ok(()),
        }
    }

    /// Finds pages that the PDF doesn't have, or not like this.
    fn check_page(&self, page: &PdfPage) -> Result<()> {
        let problem = |message: String| Err(Error::new(Code::InvalidTemplate, message));
        let (source, number) = (&page.source, page.page + 1);
        let Some(pdf) = self.pdfs.get(source) else {
            return problem(format!("The template needs the PDF {source}, which isn't included."));
        };
        let Some(existing) = pdf.pages.get(page.page) else {
            return problem(format!("The template needs page {number} of {source}, which doesn't have so many."));
        };
        let is_same_size = existing.size.iter().zip([page.width, page.height]).all(|(a, b)| (a - b).abs() < 0.1);
        let count = existing.pieces.as_ref().map_or(0, |pieces| pieces.len() - 1);
        if !is_same_size || page.frames.is_some() && page.pieces().any(|piece| piece as usize >= count) {
            return problem(format!("The template doesn't fit page {number} of {source}."));
        }
        Ok(())
    }

    fn open(&self) -> Result<&Open> {
        self.open.as_ref().ok_or_else(nothing_open)
    }

    /// The document as JSON, exactly as it was opened.
    pub fn document(&self) -> Result<&str> {
        Ok(&self.open()?.json)
    }

    /// Title, inputs and sample data as JSON.
    pub fn info(&self) -> Result<String> {
        let Template { title, language, inputs, sample, .. } = &self.open()?.template;
        Ok(serde_json::to_string(&Info { title, language, inputs, sample }).unwrap_or_default())
    }

    /// The template as a `.pdftemplate` file with the fonts, images, PDFs and attachments it uses.
    pub fn save_file(&mut self) -> Result<Vec<u8>> {
        let open = self.open()?;
        let mut files = Files::from([(package::TEMPLATE.to_string(), open.json.clone().into_bytes())]);
        for name in open.template.images_used() {
            if let Some(image) = self.images.get(name) {
                files.insert(name.to_string(), image.data.clone());
            }
        }
        for attachment in &open.template.attachments {
            if let Some(content) = self.attachments.get(&attachment.file) {
                files.insert(attachment.file.clone(), content.clone());
            }
        }
        let mut used: BTreeMap<&str, Used> = BTreeMap::new();
        for page in open.template.pdf_pages() {
            let pieces = page.frames.as_ref().map(|_| page.pieces().collect::<BTreeSet<u32>>());
            let all = used.entry(&page.source).or_default().entry(page.page).or_insert_with(|| Some(BTreeSet::new()));
            match (all.as_mut(), pieces) {
                (Some(all), Some(mut pieces)) => all.append(&mut pieces),
                _ => *all = None,
            }
        }
        for (name, used) in used {
            if let Some(pdf) = self.pdfs.get(name) {
                files.insert(name.to_string(), pdf.reduced(&used));
            }
        }
        for (family, bold, italic) in open.template.fonts_to_keep() {
            if let Some(index) = self.fonts.pick(&family, bold, italic) {
                let face = self.fonts.face(index);
                let name = face.info.postscript_name.replace(|c: char| !(c.is_ascii_alphanumeric() || c == '-'), "_");
                let ending = if face.outlines == Outlines::TrueType { "ttf" } else { "otf" };
                // Two fonts can have the same name.
                let paths = (1..).map(|number| match number {
                    1 => format!("{}{name}.{ending}", package::FONTS),
                    _ => format!("{}{name}-{number}.{ending}", package::FONTS),
                });
                let is_free = |path: &String| files.get(path).is_none_or(|file| file == face.data());
                if let Some(path) = paths.into_iter().find(is_free) {
                    files.insert(path, face.data().to_vec());
                }
            }
        }
        Ok(package::write(&files))
    }

    /// Fills in the template and returns the PDF.
    pub fn render(&mut self, data: &str, options: &str) -> Result<Vec<u8>> {
        let options = Options::parse(options)?;
        let template = if options.include_template { Some(self.save_file()?) } else { None };
        self.files(&options, template.as_deref())?;
        let finished = self.lay_out(data)?;
        let files = self.files(&options, template.as_deref())?;
        pdf::write(self.job(&finished)?, pdf::Extras { options: &options, details: &finished.details, files: &files })
    }

    /// Everything that the PDF carries along: the files of the template, those of the call, and the template itself.
    fn files<'a>(&'a self, options: &'a Options, template: Option<&'a [u8]>) -> Result<Vec<Attached<'a>>> {
        let mut files = Vec::new();
        for file in &self.open()?.template.attachments {
            files.push(Attached {
                name: file.name(),
                description: file.description.as_deref(),
                relationship: file.relationship,
                kind: file.kind(),
                content: self.attachment(&file.file)?,
            });
        }
        files.extend(options.attachments.iter().map(|file| Attached {
            name: &file.name,
            description: file.description.as_deref(),
            relationship: file.relationship,
            kind: file.kind(),
            content: &file.content,
        }));
        files.extend(template.map(|content| Attached {
            name: ATTACHED_TEMPLATE,
            description: Some("The template this document was made from"),
            relationship: Relationship::Source,
            kind: "application/zip",
            content,
        }));
        options.check_attachments(!files.is_empty())?;
        let mut names = BTreeSet::new();
        match files.iter().find(|file| !names.insert(file.name)) {
            Some(file) => {
                let message = format!("There are two attachments called {}.", file.name);
                Err(Error::new(Code::InvalidOptions, message))
            }
            None => Ok(files),
        }
    }

    /// Lists what's wrong with the data, which is everything that would keep [`Engine::render`] from making a PDF. If the
    /// template itself is at fault, this fails as well.
    pub fn check_data(&mut self, data: &str) -> Result<Vec<Problem>> {
        let result = self.lay_out(data).and_then(|finished| pdf::check(self.job(&finished)?));
        match result {
            Ok(()) => Ok(Vec::new()),
            Err(error) if error.code != Code::InvalidData => Err(error),
            Err(error) if error.problems.is_empty() => {
                Ok(vec![Problem::new("", "invalid-data", error.message.trim_end_matches('.'))])
            }
            Err(error) => Ok(error.problems),
        }
    }

    /// Says which standards PDFs from a template can follow, and lists what stands in the way of the others or makes the
    /// PDFs hard to read for some people. Without a document, that's about the open one. Any other can still be work in
    /// progress, and needs no existing PDFs, because the editor doesn't have them here.
    pub fn review(&mut self, document: Option<&str>) -> Result<Review> {
        let template = match document {
            Some(json) => &Template::read(json)?,
            None => &self.open.as_ref().ok_or_else(nothing_open)?.template,
        };
        let mut mistakes = template.mistakes();
        if let Err(error) = self.check_files(template) {
            mistakes.push(Problem::new("", "missing-file", error.message.trim_end_matches('.')));
        }
        let filled = Filled::new(&Filler::new(template, Values::Sample), Images::default());
        let furniture = filled.furniture(template);
        let shaper = &mut shaper(&mut self.fonts, &self.next_id, template);
        let pages = layout::lay_out(shaper, furniture, &filled.body);
        let missing = layout::missing_furniture(shaper, furniture, &pages);
        let subject = Subject { template, pages: &pages, missing: &missing, fonts: &self.fonts, images: &self.images };
        Ok(review::review(subject, mistakes))
    }

    fn job<'a>(&'a self, Finished { pages, images, .. }: &'a Finished) -> Result<pdf::Job<'a>> {
        let images = AllImages { template: &self.images, data: images };
        Ok(pdf::Job { template: &self.open()?.template, pages, fonts: &self.fonts, images, pdfs: &self.pdfs })
    }

    /// Fills in the template and places everything on pages.
    fn lay_out(&mut self, data: &str) -> Result<Finished> {
        let open = self.open.as_ref().ok_or_else(nothing_open)?;
        let template = &open.template;
        // The problems are barcodes and fields that can't hold what is in the data.
        let Data { values, images } = data::parse(data, &template.inputs, &self.images, &open.typefaces)?;
        let filler = Filler::new(template, Values::Data(&values));
        let filled = Filled::new(&filler, images);
        let mut problems = filler.problems.take();
        let shaper = &mut shaper(&mut self.fonts, &self.next_id, template);
        let pages = layout::lay_out(shaper, filled.furniture(template), &filled.body);
        problems.extend(long_boxes(&pages, &template.page));
        let Filled { details, images, .. } = filled;
        let finished = Finished { details, pages, images };
        if problems.is_empty() {
            return Ok(finished);
        }
        // Whoever reads this can put everything right at once if the letters that no font has are in the list, too.
        match pdf::check(self.job(&finished)?) {
            Err(error) if error.code != Code::InvalidData => return Err(error),
            result => problems.extend(result.err().into_iter().flat_map(|error| error.problems)),
        }
        Err(Error::from_problems(Code::InvalidData, pdf::NOT_PRINTABLE, problems))
    }
}

fn nothing_open() -> Error {
    Error::new(Code::InvalidTemplate, "No template is open.")
}

impl Filled {
    fn new(filler: &Filler, images: Images) -> Filled {
        let template = filler.template;
        Filled {
            details: filler.details(),
            header: filler.furniture(&template.header, "header"),
            body: filler.blocks(&template.body, "body"),
            footer: filler.furniture(&template.footer, "footer"),
            first: template.first_page.as_ref().map(|first| {
                let header = filler.furniture(&first.header, "firstPage.header");
                (header, filler.furniture(&first.footer, "firstPage.footer"))
            }),
            even: template.even_pages.as_ref().map(|even| {
                let header = filler.furniture(&even.header, "evenPages.header");
                (header, filler.furniture(&even.footer, "evenPages.footer"))
            }),
            images,
        }
    }

    fn furniture<'a>(&'a self, template: &'a Template) -> Furniture<'a> {
        Furniture {
            page: &template.page,
            usual: Pair { header: &self.header, footer: &self.footer },
            first: self.first.as_ref().map(|(header, footer)| Pair { header, footer }),
            even: self.even.as_ref().map(|(header, footer)| Pair { header, footer }),
            numbering: template.page_numbers,
        }
    }
}

fn shaper<'a>(fonts: &'a mut Fonts, next_id: &'a Cell<u32>, template: &'a Template) -> Shaper<'a> {
    Shaper {
        fonts,
        fallback: &template.fallback_fonts,
        substitutes: &template.font_substitutes,
        numbering: template.page_numbers,
        next_id,
        max_height: template.page.text_height(),
        known: None,
    }
}

/// Text boxes grow with their text, but they are never broken. Rather than losing text at the edge of the page, that's
/// an error.
fn long_boxes(pages: &Pages, page: &PageSetup) -> Vec<Problem> {
    let mut problems = Vec::new();
    for block in &pages.body {
        if let Shaped::Object(object) = block
            && !object.text.items.is_empty()
            && object.height > page.height
        {
            let message = format!("The text in the text box at {} is longer than a page", object.path);
            let problem = Problem::new("", "too-long", message);
            // The same box can be there for every entry of a list.
            if !problems.contains(&problem) {
                problems.push(problem);
            }
        }
    }
    problems
}
