//! Writes the laid-out pages as a tagged PDF.

mod aes;
pub mod attached;
mod bookmarks;
mod compose;
mod drawing;
pub mod existing;
mod file;
mod fonts;
mod forms;
mod images;
pub mod lock;
mod metadata;
pub mod objects;
pub mod options;
mod pages;
mod tags;
mod typing;
mod words;

use crate::content::{Details, ObjectKind, PictureKind};
use crate::error::{Code, Error, Problem, Result};
use crate::existing::ExistingPdfs;
use crate::fonts::Fonts;
use crate::images::AllImages;
use crate::layout::Pages;
use crate::layout::flow::Shaped;
use crate::numerals::Numerals;
use crate::template::{Bookmarks, PageNumbering, Template};
use attached::Attached;
use lopdf::{Dictionary, Document, Object, ObjectId};
use objects::{compressed, dict, name, text};
use options::Options;
use pages::{Missing, Writer};
use tags::Tags;

/// An sRGB profile made with Little CMS. It says "No copyright, use freely".
const SRGB: &[u8] = include_bytes!("srgb.icc");

/// What an error says first if the data fits the template, but not what is on the pages.
pub const NOT_PRINTABLE: &str = "Some of the data can't be printed.";

/// The pages, and everything that is on them.
#[derive(Clone, Copy)]
pub struct Job<'a> {
    pub template: &'a Template,
    pub pages: &'a Pages,
    pub fonts: &'a Fonts,
    pub images: AllImages<'a>,
    pub pdfs: &'a ExistingPdfs,
}

/// A file that has all of its pages, but not what they need, such as fonts.
struct Drawn<'a> {
    writer: Writer<'a>,
    pages: Vec<Object>,
    page_tree: ObjectId,
}

/// What a file has besides its pages.
#[derive(Clone, Copy)]
pub struct Extras<'a> {
    pub options: &'a Options,
    pub details: &'a Details,
    pub files: &'a [Attached<'a>],
}

/// Finds everything that can't be printed.
pub fn check(job: Job) -> Result<()> {
    draw(job, None).map(drop)
}

pub fn write(job: Job, extras: Extras) -> Result<Vec<u8>> {
    check_claims(job, extras)?;
    let Extras { options, details, files } = extras;
    let Drawn { writer, pages, page_tree } = draw(job, Some(options))?;
    let Writer { mut doc, resources, used_fonts, used_images, forms, mut copies, tags, .. } = writer;
    let layers = copies.layers(&mut doc, job.pdfs);
    copies.finish(&mut doc, job.pdfs);
    let mut entries = dict([("Font", used_fonts.resources().into())]);
    let images = used_images.resources();
    if !images.is_empty() {
        entries.set("XObject", images);
    }
    doc.set_object(resources, entries);
    used_fonts.write(&mut doc, job.fonts);
    let mut catalog = catalog(&mut doc, &job.template.language, extras, page_tree);
    let wanted = job.template.bookmarks;
    let headings = match wanted {
        Bookmarks::None => Vec::new(),
        _ => bookmarks::find(job.pages, &pages, job.template.page.height, tags.as_ref()),
    };
    if !headings.is_empty() {
        catalog.set("Outlines", bookmarks::write(&mut doc, &headings, options.pdf2));
        if wanted == Bookmarks::Shown {
            catalog.set("PageMode", name("UseOutlines"));
        }
    }
    let numbering = job.template.page_numbers;
    if numbering != PageNumbering::default() {
        catalog.set("PageLabels", page_labels(numbering, pages.len()));
    }
    let count = pages.len() as i64;
    doc.set_object(page_tree, dict([("Type", name("Pages")), ("Kids", pages.into()), ("Count", count.into())]));
    if let Some(tags) = tags {
        catalog.set("MarkInfo", dict([("Marked", true.into())]));
        catalog.set("StructTreeRoot", tags.write(&mut doc));
    }
    if let Some(layers) = layers {
        catalog.set("OCProperties", layers);
    }
    if let Some(form) = forms.write(&mut doc, job.fonts, &job.template.language) {
        catalog.set("AcroForm", form);
    }
    attached::write(&mut doc, &mut catalog, files, options.date);
    let catalog = doc.add_object(catalog);
    doc.trailer.set("Root", catalog);
    if !options.pdf2 {
        // PDF 2.0 only uses the metadata in the catalog.
        let info = doc.add_object(metadata::info(details, options));
        doc.trailer.set("Info", info);
    }
    Ok(file::save(doc, options.lock.as_ref()))
}

/// Writes only the pages. Without options, it's enough to find what can't be printed.
fn draw<'a>(job: Job<'a>, options: Option<&Options>) -> Result<Drawn<'a>> {
    let is_pdf2 = options.is_some_and(|options| options.pdf2);
    let mut doc = Document::with_version(if is_pdf2 { "2.0" } else { "1.7" });
    let page_tree = doc.new_object_id();
    let resources = doc.new_object_id();
    let has_existing = job.has_existing_pages();
    let has_tags = options.is_some() && !has_existing;
    let tags = has_tags.then(|| Tags::new(&mut doc, &job.pages.body, is_pdf2));
    let mut writer = Writer {
        doc,
        fonts: job.fonts,
        images: job.images,
        pdfs: job.pdfs,
        resources,
        used_fonts: Default::default(),
        used_images: Default::default(),
        forms: Default::default(),
        copies: Default::default(),
        tags,
        missing: Vec::new(),
        damaged: Vec::new(),
    };

    let sheets = &job.pages.pages;
    // Links between the pages of an existing PDF need the numbers of all of them.
    let reserved: Vec<ObjectId> = sheets.iter().filter(|_| has_existing).map(|_| writer.doc.new_object_id()).collect();
    for (sheet, id) in sheets.iter().zip(&reserved) {
        if let Some(placed) = &sheet.body.pdf {
            let page = (placed.page.source.to_string(), placed.page.page);
            writer.copies.targets.entry(page).or_insert(*id);
        }
    }
    let size = [job.template.page.width, job.template.page.height];
    let mut pages: Vec<Object> = Vec::with_capacity(sheets.len());
    for (i, sheet) in sheets.iter().enumerate() {
        let id = reserved.get(i).copied().unwrap_or_else(|| writer.doc.new_object_id());
        match &sheet.body.pdf {
            Some(placed) => writer.existing_page(id, &sheet.body, placed, page_tree),
            None => writer.page(id, [&sheet.furniture, &sheet.body], size, page_tree),
        }
        pages.push(id.into());
    }
    if let Some(message) = writer.damaged.first() {
        return Err(Error::new(Code::InvalidTemplate, message));
    }
    if !writer.missing.is_empty() {
        return Err(missing_letters(&writer.missing));
    }
    Ok(Drawn { writer, pages, page_tree })
}

impl Job<'_> {
    fn has_existing_pages(&self) -> bool {
        self.pages.pages.iter().any(|sheet| sheet.body.pdf.is_some())
    }
}

/// A file must not claim to follow a standard that it doesn't follow. These are the rules that depend on the template.
/// Everything else in the standards is true of every file written here.
fn check_claims(job: Job, Extras { options, details, .. }: Extras) -> Result<()> {
    if job.has_existing_pages() && (options.accessible || options.archive.is_some()) {
        let message = "A PDF with pages of an existing PDF can't claim to follow PDF/A or PDF/UA.";
        return Err(Error::new(Code::InvalidOptions, message));
    }
    if !options.accessible {
        return Ok(());
    }
    let mut problems = Vec::new();
    if details.title.is_empty() {
        problems.push(Problem::new(
            "title",
            "missing-title",
            "An accessible PDF needs a title, and the template has none",
        ));
    }
    job.pages.body.iter().for_each(|block| check_descriptions(block, &mut problems));
    if problems.is_empty() {
        Ok(())
    } else {
        Err(Error::from_problems(Code::InvalidTemplate, "The PDF wouldn't meet the requested standard.", problems))
    }
}

/// Every image needs a description, or somebody has to say that it has no meaning. Every field needs a label.
fn check_descriptions(block: &Shaped, problems: &mut Vec<Problem>) {
    let mut check = |kind: &PictureKind, is_explained: bool| {
        let problem = match kind {
            _ if is_explained => return,
            // Barcodes that somebody can read have their content as the description.
            PictureKind::Barcode(_) => return,
            PictureKind::Image(image) => {
                let Some(name) = image.input.as_ref().or(image.file.as_ref()) else { return };
                let message = format!(
                    "An accessible PDF needs a description of every image, or a note that it's decorative. {name} has neither"
                );
                Problem::new("body", "missing-description", message)
            }
            PictureKind::Field(field) => {
                let message = format!(
                    "An accessible PDF needs a label for every field, which says what to fill in. {} has none",
                    field.name
                );
                Problem::new("body", "missing-label", message)
            }
        };
        // The same image can be there for every entry of a list.
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    };
    if let Shaped::Object(object) = block
        && let ObjectKind::Picture(kind) = &object.kind
    {
        check(kind, object.decorative || object.alt.is_some());
    }
    block.each_text(&mut |block| {
        for picture in block.pieces.iter().filter_map(|piece| piece.picture.as_ref()) {
            check(&picture.kind, picture.decorative || picture.alt.is_some());
        }
    });
}

/// The entries that every file has.
fn catalog(doc: &mut Document, language: &str, extras: Extras, page_tree: ObjectId) -> Dictionary {
    let Extras { options, details, .. } = extras;
    let mut metadata = lopdf::Stream::new(
        dict([("Type", name("Metadata")), ("Subtype", name("XML"))]),
        metadata::xmp(details, options).into_bytes(),
    );
    metadata.allows_compression = false; // PDF/A wants it readable without a PDF program
    let metadata = doc.add_object(metadata);
    let mut catalog = dict([
        ("Type", name("Catalog")),
        ("Pages", page_tree.into()),
        ("Lang", text(language)),
        ("Metadata", metadata.into()),
        ("ViewerPreferences", dict([("DisplayDocTitle", (!details.title.is_empty()).into())]).into()),
    ]);
    if options.archive.is_some() {
        let profile = doc.add_object(compressed(dict([("N", 3.into())]), SRGB.to_vec()));
        let intent = dict([
            ("Type", name("OutputIntent")),
            ("S", name("GTS_PDFA1")),
            ("OutputConditionIdentifier", text("sRGB")),
            ("Info", text("sRGB")),
            ("DestOutputProfile", profile.into()),
        ]);
        catalog.set("OutputIntents", vec![intent.into()]);
    }
    if options.lock.is_some() && !options.pdf2 {
        // This way of locking a file came between PDF 1.7 and PDF 2.0.
        let extension = dict([("BaseVersion", name("1.7")), ("ExtensionLevel", 8.into())]);
        catalog.set("Extensions", dict([("ADBE", extension.into())]));
    }
    catalog
}

/// What PDF programs call the pages in their lists.
fn page_labels(numbering: PageNumbering, count: usize) -> Dictionary {
    let mut labels: Vec<Object> = Vec::new();
    let mut before = None;
    for page in 0..count {
        let number = numbering.number(page + 1);
        // Labels that count can't start at 0.
        let kind = (number > 0).then(|| numbering.format.suited_to(number));
        if before.replace(kind) == Some(kind) {
            continue;
        }
        let style = kind.map(|kind| match kind {
            Numerals::Digits => "D",
            Numerals::SmallLetters => "a",
            Numerals::Letters => "A",
            Numerals::SmallRoman => "r",
            Numerals::Roman => "R",
        });
        let label = match style {
            Some(style) => dict([("S", name(style)), ("St", i64::from(number).into())]),
            None => dict([("P", text("0"))]),
        };
        labels.extend([(page as i64).into(), label.into()]);
    }
    dict([("Nums", labels.into())])
}

fn missing_letters(missing: &[Missing]) -> Error {
    // Mistakes in the data are the caller's to fix, so they come first.
    let in_data = missing.iter().any(|m| m.path.is_some());
    let relevant = missing.iter().filter(|m| m.path.is_some() == in_data);
    let problems = relevant.map(|m| Problem::missing_letter(m.path.as_deref(), &m.letter)).collect();
    let (code, intro) = match in_data {
        true => (Code::InvalidData, NOT_PRINTABLE),
        false => (Code::InvalidTemplate, "Some letters of the template can't be printed."),
    };
    Error::from_problems(code, intro, problems)
}
