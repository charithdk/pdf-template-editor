//! SVG images: reads them, and prepares them for templates. Then the screen shows just what the PDF will have, whatever
//! browser and fonts somebody has.

use crate::error::{Code, Error, Problem, Result};
use crate::fonts::{FaceInfo, Fonts};
use crate::images;
use crate::template::Template;
use flate2::read::GzDecoder;
use parley::fontique::Blob;
use sha2::{Digest, Sha256};
use skrifa::{FontRef, MetadataProvider};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap};
use std::io::Read;
use std::ops::RangeInclusive;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use usvg::roxmltree::{self, Document, ParsingOptions};
use usvg::{Font, FontData, FontFamily, FontKey, FontResolver, FontStyle, Group, ImageHrefResolver, ImageKind};
use usvg::{Indent, Node, Options, Resolvers, Tree, Work, WriteOptions};

/// Guards against a small file that unpacks to something enormous.
const MAX_LENGTH: u64 = 100_000_000;
/// How deep parts of an image can lie inside each other. The deepest of 3,435 icons and drawings had 10 levels, and Java
/// has no room for more than about 170 patterns in each other.
const MAX_DEPTH: u32 = 100;
/// How much work an image can cause, in units of about 10 nanoseconds. Otherwise a file with a few lines could keep the
/// engine busy for years, with parts that use each other several times.
const MAX_WORK: u64 = 100_000_000;
/// Larger files can cause this much more for each byte.
const WORK_FOR_BYTE: u64 = 250;
/// How much longer than a packed file its text usually is at most.
const MOST_PACKED: usize = 10;
const MAX_PARTS: u32 = 1_000_000;
/// How wide and high images can be, in their own units.
const SIZES: RangeInclusive<f32> = 1e-9..=1e9;
/// What browsers use if an image doesn't say how large its text is.
const FONT_SIZE: f32 = 16.0;

/// What the images start with that are ready for the PDF. The rest of the line is made from the content, so that a file
/// which somebody has changed is prepared again.
const PREPARED: &str = "<!--pdf-template ";

/// The start of files that are packed, usually with names that end in `.svgz`.
const PACKED: &[u8] = &[0x1F, 0x8B];

/// The fonts that text in images can use.
#[derive(Default)]
pub struct Typefaces(Vec<(Blob<u8>, FaceInfo)>);

/// What an image has that PDFs can't have, or that isn't in the file.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Lost {
    /// What the image still says the same without: effects such as shadows, fonts of its own, and parts of a web page that
    /// it has a substitute for.
    pub looks: bool,
    /// Parts of a web page without a substitute.
    pub html: bool,
    /// Pictures of other kinds than PNG, JPEG and SVG, and damaged ones.
    pub pictures: bool,
    /// Letters that no font has, together with their marks.
    pub letters: BTreeSet<String>,
    /// Pictures from other files. Browsers don't show those either.
    pub links: bool,
}

const LOOKS: &str = "It has effects, fonts or parts in HTML that PDFs can't have, so it looks different.";
const HTML: &str = "It has a part in HTML, which PDFs can't have.";
const PICTURES: &str = "It has a picture that is damaged, or isn't PNG, JPEG or SVG.";
const LINKS: &str = "It has a picture that isn't in the file itself.";

impl Lost {
    /// Says in full sentences what PDFs can't have of the image, but browsers can still show.
    pub fn sentences(&self) -> Vec<String> {
        let parts = [(self.looks, LOOKS), (self.html, HTML), (self.pictures, PICTURES)];
        let mut sentences = said(&parts);
        if !self.letters.is_empty() {
            let letters: Vec<&str> = self.letters.iter().map(String::as_str).collect();
            sentences.push(format!("No font has these letters of it: {}.", letters.join(" ")));
        }
        sentences
    }

    /// Says in full sentences what nobody can show, because it isn't there.
    pub fn missing(&self) -> Vec<String> {
        said(&[(self.links, LINKS)])
    }

    /// What keeps an image from being printed.
    pub fn problems(&self, path: &str) -> Vec<Problem> {
        let part = |sentence: String| {
            let message = format!("{path} can't be printed completely. {}", sentence.trim_end_matches('.'));
            Problem::new(path, "bad-image", message)
        };
        let letter = |letter: &String| Problem::missing_letter(Some(path), letter);
        let parts = said(&[(self.html, HTML), (self.pictures, PICTURES), (self.links, LINKS)]);
        parts.into_iter().map(part).chain(self.letters.iter().map(letter)).collect()
    }
}

/// The sentences that are true.
fn said(sentences: &[(bool, &str)]) -> Vec<String> {
    sentences.iter().filter(|(is_true, _)| *is_true).map(|(_, sentence)| sentence.to_string()).collect()
}

/// Fonts that many images ask for, and the usual ones with the same shapes.
const SIMILAR: [(&str, &str); 10] = [
    ("arial", "Liberation Sans"),
    ("helvetica", "Liberation Sans"),
    ("helvetica neue", "Liberation Sans"),
    ("times", "Liberation Serif"),
    ("times new roman", "Liberation Serif"),
    ("georgia", "Liberation Serif"),
    ("courier", "Liberation Mono"),
    ("courier new", "Liberation Mono"),
    ("calibri", "Carlito"),
    ("cambria", "Caladea"),
];

impl Typefaces {
    /// All fonts there are.
    pub fn all(fonts: &Fonts) -> Self {
        Typefaces(fonts.faces().map(|face| (face.blob(), face.info.clone())).collect())
    }

    /// The fonts of a template. Others may be there while somebody edits it, but not when the file is opened elsewhere.
    pub fn of(template: &Template, fonts: &Fonts) -> Self {
        let mut used: Vec<usize> = Vec::new();
        for (family, bold, italic) in template.fonts_to_keep() {
            used.extend(fonts.find(&family, bold, italic).filter(|index| !used.contains(index)));
        }
        let faces = used.into_iter().map(|index| fonts.face(index));
        Typefaces(faces.map(|face| (face.blob(), face.info.clone())).collect())
    }

    /// The font of this name, or one that looks like it.
    fn family(&self, wanted: &FontFamily) -> Option<&str> {
        let find = |name: &str| {
            let families = self.0.iter().map(|(_, info)| info.family.as_str());
            families.into_iter().find(|family| family.eq_ignore_ascii_case(name))
        };
        let similar: &[&str] = match wanted {
            FontFamily::Named(name) => {
                let similar = SIMILAR.iter().find(|(other, _)| other.eq_ignore_ascii_case(name));
                return find(name).or_else(|| find(similar?.1));
            }
            FontFamily::Serif => &["Liberation Serif", "Caladea"],
            FontFamily::SansSerif => &["Liberation Sans", "Carlito"],
            FontFamily::Monospace => &["Liberation Mono"],
            FontFamily::Cursive | FontFamily::Fantasy => &[],
        };
        similar.iter().find_map(|name| find(name))
    }
}

/// Whether a font is bold and italic.
fn style(font: &Font) -> (bool, bool) {
    (font.weight() >= 600, font.style() != FontStyle::Normal)
}

fn has_letter(font: &Blob<u8>, letter: char) -> bool {
    FontRef::new(font.as_ref()).is_ok_and(|font| font.charmap().map(letter).is_some_and(|id| id.to_u32() > 0))
}

impl FontResolver for Typefaces {
    fn select_font(&self, font: &Font) -> Option<FontKey> {
        let family = font.families().iter().find_map(|family| self.family(family));
        // The first font is the usual one of the template.
        let family = family.or_else(|| Some(self.0.first()?.1.family.as_str()))?;
        let of_family = |(_, (_, info)): &(usize, &(Blob<u8>, FaceInfo))| info.family == family;
        let faces = || self.0.iter().enumerate().filter(of_family);
        let exact = faces().find(|(_, (_, info))| (info.bold, info.italic) == style(font));
        exact.or_else(|| faces().next()).map(|(index, _)| FontKey(index as u64))
    }

    fn select_fallback(&self, letter: char, font: &Font, used: &[FontKey]) -> Option<FontKey> {
        let others = self.0.iter().enumerate().map(|(index, face)| (FontKey(index as u64), face));
        let others = others.filter(|(key, (data, _))| !used.contains(key) && has_letter(data, letter));
        others.min_by_key(|(_, (_, info))| (info.bold, info.italic) != style(font)).map(|(key, _)| key)
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        self.0.get(key.0 as usize).map(|(data, _)| FontData::new(data.clone(), 0))
    }
}

/// Whether a file starts like an SVG image, or like a web page, which only turns out later.
pub fn is_svg(data: &[u8]) -> bool {
    let data = data.strip_prefix("\u{FEFF}".as_bytes()).unwrap_or(data);
    data.starts_with(PACKED) || data.trim_ascii_start().starts_with(b"<")
}

fn wrong(message: impl Into<String>) -> Error {
    Error::new(Code::InvalidImage, message)
}

fn too_much() -> Error {
    wrong("This SVG image has too many parts, or too many of them lie inside each other.")
}

/// Reads an image as it is.
pub fn read(data: &[u8], typefaces: &Typefaces) -> Result<(Tree, Lost)> {
    let text = text_of(data)?;
    let text = complete(text.trim_start_matches('\u{FEFF}'));
    let max_work = MAX_WORK + WORK_FOR_BYTE * text.len().min(MOST_PACKED * data.len()) as u64;
    let document = parse(&text, &Work::new(max_work))?;
    if !is_called(&document.root_element(), "svg") {
        return Err(wrong("Images have to be PNG, JPEG or SVG files."));
    }
    convert(&document, typefaces, max_work)
}

/// The text of a file, which can be packed.
fn text_of(data: &[u8]) -> Result<Cow<'_, str>> {
    let unpacked = if data.starts_with(PACKED) { Cow::Owned(unpack(data)?) } else { Cow::Borrowed(data) };
    let text = match unpacked {
        Cow::Owned(data) => String::from_utf8(data).ok().map(Cow::Owned),
        Cow::Borrowed(data) => std::str::from_utf8(data).ok().map(Cow::Borrowed),
    };
    text.ok_or_else(|| wrong("This SVG image can't be read: it isn't UTF-8 text."))
}

fn parse<'a>(text: &'a str, work: &Work) -> Result<Document<'a>> {
    if !spend_on_parsing(text, work) {
        return Err(too_much());
    }
    let options = ParsingOptions { allow_dtd: true, nodes_limit: MAX_PARTS, ..ParsingOptions::default() };
    Document::parse_with_options(text, options).map_err(|error| match error {
        roxmltree::Error::NodesLimitReached => too_much(),
        _ => wrong(format!("This SVG image can't be read: {error}.")),
    })
}

/// Counts the work of parsing a file, some of which grows much faster than the file.
fn spend_on_parsing(text: &str, work: &Work) -> bool {
    work.spend(text.len(), 5);
    // Each tag that explains prefixes also gets a list of the others that can be used in it.
    let explained = text.split("xmlns").skip(1).map(|rest| rest.split(['=', ' ', '\t', '\r', '\n']).next());
    let explained: Vec<_> = explained.collect();
    let prefixes = explained.iter().collect::<BTreeSet<_>>().len();
    work.spend(explained.len(), 5 * prefixes);
    // Each attribute is compared with the others of its tag, and its prefix with all of them.
    for tag in text.split('<') {
        let attributes = tag.bytes().filter(|byte| *byte == b'=').count();
        work.spend(1 + attributes, (attributes + prefixes) / 3);
    }
    // The same for the text that abbreviations stand for. One of them can have up to 255 others in it.
    let Entities { count, longest, are_nested, uses } = Entities::of(text);
    let unfolded = longest.saturating_mul(if are_nested { 256 } else { 1 });
    work.spend(uses, unfolded.saturating_mul(5 + longest / 48 + prefixes).saturating_add(count))
}

/// The abbreviations that a file declares, such as `<!ENTITY red "fill: #f00">`.
#[derive(Debug, Default, PartialEq)]
struct Entities {
    count: usize,
    /// The length of the longest text that one stands for.
    longest: usize,
    /// Whether that text can have other abbreviations in it.
    are_nested: bool,
    /// How often they are used, such as `style="&red;"`.
    uses: usize,
}

impl Entities {
    const START: &str = "<!ENTITY";
    const USUAL: [&str; 6] = ["&#", "&lt;", "&gt;", "&amp;", "&quot;", "&apos;"];

    /// Finds everything that could be a declaration, also in comments. So nothing can be hidden from it.
    fn of(text: &str) -> Entities {
        let mut entities = Entities::default();
        if !text.contains(Self::START) {
            return entities;
        }
        // Backwards, so it's known at each declaration where its text starts and ends: at the next quotes.
        let [mut double, mut single] = [[text.len(); 2]; 2];
        let mut next_use = text.len();
        for (at, byte) in text.bytes().enumerate().rev() {
            match byte {
                b'"' => double = [at, double[0]],
                b'\'' => single = [at, single[0]],
                b'&' if !Self::USUAL.iter().any(|usual| text[at..].starts_with(usual)) => {
                    next_use = at;
                    entities.uses += 1;
                }
                b'<' if text[at..].starts_with(Self::START) => {
                    let [start, end] = double.min(single);
                    entities.count += 1;
                    entities.longest = entities.longest.max(end - start);
                    entities.are_nested |= next_use < end;
                }
                _ => {}
            }
        }
        entities
    }
}

fn convert(document: &Document, typefaces: &Typefaces, max_work: u64) -> Result<(Tree, Lost)> {
    let [has_bad_pictures, has_links] = [const { AtomicBool::new(false) }; 2];
    // The same picture can be there many times, and is in the memory once.
    let known = Mutex::new(HashMap::<Arc<Vec<u8>>, bool>::new());
    let picture = |data: Arc<Vec<u8>>, options: &Options, resolvers: &Resolvers| {
        if is_svg(&data) {
            // Images in each other can't add up to more than twice the depth.
            let (style_sheet, max_depth) = (options.style_sheet.clone(), options.max_depth / 2);
            let work = options.work.clone();
            let options = Options { font_size: FONT_SIZE, max_depth, style_sheet, work, ..Options::default() };
            let text = text_of(&data).ok()?;
            let document = parse(&text, &options.work).ok()?;
            return Tree::from_xmltree(&document, &options, resolvers).ok().map(ImageKind::SVG);
        }
        let kind = if images::is_jpeg(&data) { ImageKind::JPEG } else { ImageKind::PNG };
        let mut known = known.lock().ok()?;
        if let Some((data, is_whole)) = known.get_key_value(&data) {
            return is_whole.then(|| kind(data.clone()));
        }
        let is_whole = options.work.spend(images::count_pixels(&data), 1) && images::is_whole(&data);
        known.insert(data.clone(), is_whole);
        is_whole.then(|| kind(data))
    };
    let image_href = ImageHrefResolver {
        resolve_data: Box::new(|_, data, options, resolvers| {
            let found = picture(data, options, resolvers);
            has_bad_pictures.fetch_or(found.is_none(), Ordering::Relaxed);
            found
        }),
        resolve_string: Box::new(|_, _, _| {
            has_links.store(true, Ordering::Relaxed);
            None
        }),
    };
    let resolvers = Resolvers { image_href, font: typefaces };
    let work = Work::new(max_work);
    let mut options = Options { font_size: FONT_SIZE, max_depth: MAX_DEPTH, work, ..Options::default() };
    let make = |options: &Options| {
        let tree = Tree::from_xmltree(document, options, &resolvers).map_err(|error| match error {
            usvg::Error::InvalidSize => wrong("This SVG image has no size."),
            _ => too_much(),
        })?;
        let is_usable = SIZES.contains(&tree.size().width()) && SIZES.contains(&tree.size().height());
        if is_usable { Ok(tree) } else { Err(wrong("This image is empty or too large.")) }
    };
    let mut tree = make(&options)?;
    let mut has_effects = false;
    visit(tree.root(), &mut |group| has_effects |= !group.filters().is_empty());
    if has_effects {
        // Their parts can be pictures, too.
        for lost in [&has_bad_pictures, &has_links] {
            lost.store(false, Ordering::Relaxed);
        }
        options.style_sheet = Some("* { filter: none !important }".into());
        options.work = Work::new(max_work);
        tree = make(&options)?;
    }
    drop(resolvers);
    let work = &options.work;
    let has = |is: fn(&roxmltree::Node, &Work) -> bool| document.descendants().any(|node| is(&node, work));
    let html = has(|node, work| is_html(node, work) && !is_inside(node, "switch", work));
    let looks = has_effects || has(is_html) || (has(is_font) && has(|node, _| is_called(node, "text")));
    let mut letters = BTreeSet::new();
    // Without any font, texts aren't in the tree at all.
    if typefaces.0.is_empty() {
        let texts = document.descendants().filter(|node| node.is_text() && is_inside(node, "text", work));
        let texts = texts.filter_map(|node| node.text());
        letters.extend(texts.flat_map(str::chars).filter(|letter| !letter.is_whitespace()).map(String::from));
    }
    if work.is_used_up() {
        return Err(too_much());
    }
    visit(tree.root(), &mut |group| {
        let texts =
            group.children().iter().filter_map(|node| if let Node::Text(text) = node { Some(text) } else { None });
        let spans = texts.flat_map(|text| text.layouted()).filter(|span| span.visible);
        let missing = spans.flat_map(|span| &span.positioned_glyphs).filter(|glyph| glyph.id.0 == 0);
        letters.extend(missing.map(|glyph| glyph.text.clone()).filter(|letter| !letter.trim().is_empty()));
    });
    let (pictures, links) = (has_bad_pictures.into_inner(), has_links.into_inner());
    Ok((tree, Lost { looks: looks && !html, html, pictures, letters, links }))
}

/// Goes through everything that can be seen, also in patterns, masks, and images inside of the image.
fn visit(group: &Group, look: &mut dyn FnMut(&Group)) {
    look(group);
    for node in group.children() {
        if let Node::Group(inner) = node {
            visit(inner, look);
        }
        node.subroots(|root| visit(root, look));
    }
}

fn unpack(data: &[u8]) -> Result<Vec<u8>> {
    let mut unpacked = Vec::new();
    match GzDecoder::new(data).take(MAX_LENGTH).read_to_end(&mut unpacked) {
        Ok(length) if (length as u64) < MAX_LENGTH => Ok(unpacked),
        _ => Err(wrong("This SVG image is damaged.")),
    }
}

/// Web pages contain images in a shorter form than files: without the names of the standards they follow, and with a space
/// that only HTML knows.
fn complete(text: &str) -> Cow<'_, str> {
    const START: &str = "<svg";
    let ends = |(at, _): &(usize, &str)| !text[at + START.len()..].starts_with([':', '-']);
    let Some((start, _)) = text.match_indices(START).find(ends) else { return Cow::Borrowed(text) };
    let start = start + START.len();
    let tag = text[start..].split('<').next().unwrap_or_default();
    let mut names = String::new();
    if !tag.contains("xmlns=") {
        names.push_str(" xmlns=\"http://www.w3.org/2000/svg\"");
    }
    if !tag.contains("xmlns:xlink=") && text.contains(" xlink:") {
        names.push_str(" xmlns:xlink=\"http://www.w3.org/1999/xlink\"");
    }
    if names.is_empty() && !text.contains("&nbsp;") {
        return Cow::Borrowed(text);
    }
    let (before, after) = text.split_at(start);
    Cow::Owned(format!("{before}{names}{after}").replace("&nbsp;", "\u{A0}"))
}

fn is_called(node: &roxmltree::Node, name: &str) -> bool {
    node.is_element() && node.tag_name().name() == name
}

fn is_inside(node: &roxmltree::Node, name: &str, work: &Work) -> bool {
    node.ancestors().take_while(|_| work.spend(1, 1)).any(|parent| is_called(&parent, name))
}

/// Whether a part has some text in it that `is` accepts.
fn has_text(node: &roxmltree::Node, work: &Work, is: fn(&str) -> bool) -> bool {
    let texts = node.descendants().take_while(|_| work.spend(1, 1)).filter_map(|part| part.text());
    texts.into_iter().any(is)
}

/// Whether this is a part of a web page with text in it.
fn is_html(node: &roxmltree::Node, work: &Work) -> bool {
    is_called(node, "foreignObject") && has_text(node, work, |text| !text.trim().is_empty())
}

/// Whether this brings a font along.
fn is_font(node: &roxmltree::Node, work: &Work) -> bool {
    is_called(node, "style") && has_text(node, work, |text| text.contains("@font-face"))
}

/// Makes the image that a template contains: text is outlines, effects are gone, and nothing can come from outside.
pub fn prepare(tree: &Tree) -> String {
    let options = WriteOptions { indent: Indent::None, ..WriteOptions::default() };
    let image = tree.to_string(&options);
    // Without a view box, not all browsers can show it in another size. As in PDFs, it always fills the whole place.
    let size = tree.size();
    let start = format!("<svg viewBox=\"0 0 {} {}\" preserveAspectRatio=\"none\"", size.width(), size.height());
    let image = image.replacen("<svg", &start, 1);
    format!("{PREPARED}{}-->\n{image}", hash(image.as_bytes()))
}

/// Whether a file comes from [`prepare`].
pub fn is_prepared(data: &[u8]) -> bool {
    let Some(rest) = data.strip_prefix(PREPARED.as_bytes()) else { return false };
    let Some(end) = rest.iter().position(|byte| *byte == b'\n') else { return false };
    let (mark, image) = (&rest[..end], &rest[end + 1..]);
    mark.strip_suffix(b"-->").is_some_and(|mark| mark == hash(image).as_bytes())
}

/// A short name for any content.
pub fn hash(data: &[u8]) -> String {
    Sha256::digest(data)[..8].iter().map(|byte| format!("{byte:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::tests::as_base64;
    use crate::fonts::tests::file;
    use flate2::write::GzEncoder;
    use std::io::Write;

    fn typefaces(names: &[&str]) -> Typefaces {
        let mut fonts = Fonts::default();
        for name in names {
            fonts.add(file(name)).unwrap();
        }
        Typefaces::all(&fonts)
    }

    fn svg(content: &str) -> String {
        format!("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"20\" height=\"10\">{content}</svg>")
    }

    fn lost(content: &str) -> Lost {
        read(svg(content).as_bytes(), &typefaces(&["Carlito-Regular"])).unwrap().1
    }

    fn prepared(content: &str, typefaces: &Typefaces) -> String {
        prepare(&read(svg(content).as_bytes(), typefaces).unwrap().0)
    }

    #[test]
    fn prepares_images() {
        let carlito = typefaces(&["Carlito-Regular"]);
        let image = prepared("<style>text { fill: #f00 }</style><text y=\"9\">Hi</text>", &carlito);
        let (mark, rest) = image.split_once('\n').unwrap();
        assert!(mark.starts_with("<!--pdf-template ") && mark.ends_with("-->"), "{mark}");
        assert!(rest.starts_with("<svg viewBox=\"0 0 20 10\" preserveAspectRatio=\"none\" width=\"20\" "), "{rest}");
        assert!(rest.contains("fill=\"#ff0000\"") && !rest.contains("text") && !rest.contains("style"), "{rest}");
        assert!(is_prepared(image.as_bytes()));
        // Somebody has changed it.
        assert!(!is_prepared(image.replace("ff0000", "00ff00").as_bytes()));
        assert!(!is_prepared(rest.as_bytes()) && !is_prepared(svg("").as_bytes()) && !is_prepared(PREPARED.as_bytes()));
        // It can be read again without any fonts.
        assert_eq!(read(image.as_bytes(), &Typefaces::default()).unwrap().1, Lost::default());
        // Clip paths and masks can be cut by others, which are cut by others again.
        for (part, link) in [("clipPath", "clip-path"), ("mask", "mask")] {
            let cut = |i: usize| {
                let inside = format!("<path d=\"M{i} 0h9v9z\" fill=\"#fff\"/>");
                format!("<{part} id=\"a{i}\" {link}=\"url(#a{})\">{inside}</{part}>", i + 1)
            };
            let all: String = (0..5).map(cut).collect();
            let image = prepared(&format!("{all}<path d=\"M0 0h9v9z\" {link}=\"url(#a0)\"/>"), &carlito);
            assert_eq!(image.matches(&format!("<{part} ")).count(), 5, "{image}");
            assert_eq!(prepare(&read(image.as_bytes(), &carlito).unwrap().0), image);
        }
    }

    #[test]
    fn reads_what_is_in_web_pages_and_packed_files() {
        let none = Typefaces::default();
        let sizes = |data: &[u8]| {
            let (tree, _) = read(data, &none).unwrap();
            assert!(is_svg(data));
            (tree.size().width(), tree.root().children().len())
        };
        let page = "<svg viewBox=\"0 0 30 10\"><g id=\"a&nbsp;b\"><path d=\"M0 0h9v9z\"/></g><use xlink:href=\"#c\"/>\
                    <defs><path id=\"c\" d=\"M9 9h9v9z\"/></defs></svg>";
        assert_eq!(sizes(page.as_bytes()), (30.0, 2));
        let with_start = format!(
            "\u{FEFF}<?xml version=\"1.0\"?>\n<!DOCTYPE svg>\n<!-- <svg> -->\n{}",
            svg("<path d=\"M0 0h9v9z\"/>")
        );
        assert_eq!(sizes(with_start.as_bytes()), (20.0, 1));
        let mut packed = GzEncoder::new(Vec::new(), flate2::Compression::fast());
        packed.write_all(with_start.as_bytes()).unwrap();
        assert_eq!(sizes(&packed.finish().unwrap()), (20.0, 1));
        assert!(!is_svg(b"\x89PNG") && !is_svg(b"GIF89a") && !is_svg(b""));
    }

    #[test]
    fn uses_similar_fonts() {
        let fonts = ["Carlito-Regular", "Carlito-Bold", "LiberationSans-Regular", "LiberationSans-Italic"];
        let all = typefaces(&fonts);
        let same = |one: &str, other: &str| {
            let image = |attributes: &str| prepared(&format!("<text y=\"9\" {attributes}>Hi</text>"), &all);
            image(one) == image(other)
        };
        assert!(same("font-family=\"Arial\"", "font-family=\"Liberation Sans\""));
        assert!(same("font-family=\"Helvetica Neue, Carlito\"", "font-family=\"liberation sans\""));
        assert!(same("font-family=\"Gone, sans-serif\"", "font-family=\"Liberation Sans\""));
        assert!(same("font-family=\"Calibri\"", "font-family=\"Carlito\""));
        // The first one counts if there's nothing else, and the nearest style.
        assert!(same("font-family=\"Gone\"", "font-family=\"Carlito\""));
        assert!(same("font-weight=\"600\" font-style=\"italic\"", "font-family=\"Carlito\" font-style=\"italic\""));
        assert!(!same("font-family=\"Carlito\"", "font-family=\"Arial\""));
        assert!(!same("font-family=\"Carlito\" font-weight=\"bold\"", "font-family=\"Carlito\""));
        assert!(!same("font-family=\"Arial\" font-style=\"oblique\"", "font-family=\"Arial\""));
        // Text is as large as in browsers if the image doesn't say it.
        assert!(same("", "font-size=\"16\""));
    }

    #[test]
    fn says_what_is_lost() {
        let nothing = Lost::default();
        assert_eq!(lost("<text>Hällo\u{A0}Welt\n</text>"), nothing);
        let blur = "<filter id=\"b\"><feGaussianBlur stdDeviation=\"1\"/></filter>";
        let looks = Lost { looks: true, ..nothing.clone() };
        assert_eq!(lost(&format!("{blur}<rect width=\"9\" height=\"9\" filter=\"url(#b)\"/>")), looks);
        let inside = format!(
            "{blur}<clipPath id=\"c\"><rect width=\"9\" height=\"9\"/></clipPath><mask id=\"m\"><rect width=\"9\" \
             height=\"9\" fill=\"#fff\" filter=\"url(#b)\"/></mask><rect width=\"9\" height=\"9\" mask=\"url(#m)\"/>"
        );
        assert_eq!(lost(&inside), looks);
        assert!(!prepared(&inside, &Typefaces::default()).contains("filter"));
        let font = "<style>@font-face { font-family: A; src: url(a.woff2) }</style>";
        assert_eq!(lost(&format!("{font}<text font-family=\"A\">Hi</text>")), looks);
        assert_eq!(lost(&format!("{font}<path d=\"M0 0h9\"/>")), nothing);

        let html = "<foreignObject width=\"9\" height=\"9\"><p>Hi</p></foreignObject>";
        assert_eq!(lost(html), Lost { html: true, ..nothing.clone() });
        assert_eq!(lost(&format!("<switch>{html}<text>Hi</text></switch>")), looks);
        assert_eq!(lost("<foreignObject width=\"9\" height=\"9\"> <div/> </foreignObject>"), nothing);

        let picture = |address: &str| format!("<image width=\"9\" height=\"9\" href=\"{address}\"/>");
        for address in ["photo.png", "/etc/hostname", "https://a.example/a.png"] {
            assert_eq!(lost(&picture(address)), Lost { links: true, ..nothing.clone() }, "{address}");
        }
        assert_eq!(lost(&picture("data:image/gif;base64,R0lGODlh")), Lost { pictures: true, ..nothing.clone() });
        assert_eq!(
            lost(&picture("data:image/svg+xml;base64,PHN2ZyB4bWxucz0iaHR0cDovL3d3dy53My5vcmcvMjAwMC9zdmciLz4=")),
            nothing
        );

        let letters = lost("<text>a漢b字</text><text>漢</text>");
        assert_eq!(letters, Lost { letters: ["字".into(), "漢".into()].into(), ..nothing });
        assert_eq!(letters.sentences(), ["No font has these letters of it: 字 漢."]);
        assert_eq!(lost("<text visibility=\"hidden\">漢</text>"), Lost::default());

        let all = Lost { looks: true, html: true, pictures: true, links: true, letters: letters.letters };
        assert_eq!((all.sentences().len(), all.missing().len()), (4, 1));
        let problems: Vec<_> = all.problems("a").into_iter().map(|problem| problem.code).collect();
        assert_eq!(problems, ["bad-image", "bad-image", "bad-image", "missing-letter", "missing-letter"]);
    }

    /// Texts can have several fonts and scripts. The original of the library loses letters then, or stops the program.
    #[test]
    fn finds_a_font_for_each_letter() {
        let names = ["Carlito-Regular", "Carlito-Bold", "LiberationSans-Regular", "Tajawal-Regular"];
        let more = ["NotoSansHebrew-Regular", "NotoSansDevanagari-Regular"];
        let all = typefaces(&[&names[..], &more].concat());
        let paths = |text: &str| {
            let (tree, lost) = read(svg(&format!("<text y=\"9\">{text}</text>")).as_bytes(), &all).unwrap();
            assert_eq!(lost, Lost::default(), "{text}");
            // Each part has a path of its own, and only the outlines in them matter.
            let image = prepare(&tree);
            let paths = image.split(" d=\"").skip(1).filter_map(|rest| rest.split('"').next());
            let mut outlines: Vec<String> =
                paths.flat_map(|path| path.split('M').skip(1)).map(|it| it.trim().into()).collect();
            outlines.sort();
            outlines
        };
        let part = |text: &str, font: &str| format!("<tspan font-family=\"{font}\">{text}</tspan>");
        // What the first font doesn't have looks as if somebody had chosen another one.
        for (text, parts) in [
            ("Größe: سلام (2026)", format!("Größe: {} (2026)", part("سلام", "Tajawal"))),
            ("Q1 बिक्री", format!("Q1 {}", part("बिक्री", "Noto Sans Devanagari"))),
            ("שלום سلام", format!("{} {}", part("שלום", "Arial"), part("سلام", "Tajawal"))),
            ("Cafe\u{301}", "Café".into()),
            ("x\u{302}", part("x\u{302}", "Arial")),
        ] {
            assert_eq!(paths(text), paths(&parts), "{text}");
        }
        // Letters are joined where only the font changes, and marks stay with their letter.
        assert_eq!(paths("سلام"), paths(&format!("س{}", part("لام", "Tajawal"))));
        assert_eq!(paths("سلام"), paths("سل<tspan fill=\"#000\">ام</tspan>"));
        assert_ne!(paths("سلام"), paths("س ل ا م"));
        for text in ["Office", "Cafe\u{301}\u{302}", "لا"] {
            for other in ["Arial", "Tajawal", "Noto Sans Devanagari"] {
                paths(&format!("{text} {} {text}", part(text, other)));
                paths(&format!("{}{text}", part(text, other)));
            }
        }
        let lost = |text: &str| read(svg(&format!("<text>{text}</text>")).as_bytes(), &all).unwrap().1;
        assert_eq!(lost("漢字 שלום\u{2E0E}").letters, ["漢".into(), "字".into(), "\u{2E0E}".into()].into());
    }

    #[test]
    fn refuses_what_is_no_image() {
        let message = |data: &str| read(data.as_bytes(), &Typefaces::default()).unwrap_err().message;
        assert_eq!(message("<html><body/></html>"), "Images have to be PNG, JPEG or SVG files.");
        assert!(message("<svg><g></svg>").starts_with("This SVG image can't be read: "));
        assert_eq!(message("<svg width=\"0\" height=\"10\"/>"), "This SVG image has no size.");
        for size in ["1e-12", "1e12"] {
            let image = format!("<svg width=\"{size}\" height=\"{size}\"/>");
            assert_eq!(message(&image), "This image is empty or too large.");
        }
        assert!(read(b"<svg>\xFF</svg>", &Typefaces::default()).unwrap_err().message.contains("UTF-8"));
        assert_eq!(read(b"\x1F\x8B\x08", &Typefaces::default()).unwrap_err().message, "This SVG image is damaged.");
    }

    /// Otherwise a small file could keep the program busy for years. The original libraries have no limits.
    #[test]
    fn refuses_what_is_too_much() {
        let fonts = typefaces(&["Carlito-Regular"]);
        let message = |image: &[u8]| read(image, &fonts).err().map(|error| error.message);
        let check = |image: &dyn Fn(usize) -> String, little: usize, much: usize| {
            assert_eq!(message(image(little).as_bytes()), None, "{}", image(2));
            assert_eq!(message(image(much).as_bytes()), Some(too_much().message), "{}", image(2));
        };

        // Each part uses the one before it twice.
        for part in [
            "<g id=\"THIS\"><use href=\"#LAST\"/><use href=\"#LAST\"/></g><use href=\"#THIS\"/>",
            "<clipPath id=\"THIS\"><SHAPE clip-path=\"url(#LAST)\"/><SHAPE clip-path=\"url(#LAST)\"/></clipPath>\
             <SHAPE clip-path=\"url(#THIS)\"/>",
            "<mask id=\"THIS\"><SHAPE mask=\"url(#LAST)\"/><SHAPE mask=\"url(#LAST)\"/></mask>\
             <SHAPE mask=\"url(#THIS)\"/>",
            "<pattern id=\"THIS\" width=\"9\" height=\"9\" patternUnits=\"userSpaceOnUse\">\
             <SHAPE fill=\"url(#LAST)\" stroke=\"url(#LAST)\"/></pattern><SHAPE fill=\"url(#THIS)\"/>",
            "<marker id=\"THIS\"><SHAPE marker-mid=\"url(#LAST)\"/></marker><SHAPE marker-mid=\"url(#THIS)\"/>",
            "<g id=\"THISg\"><SHAPE filter=\"url(#LAST)\"/><SHAPE filter=\"url(#LAST)\"/></g>\
             <filter id=\"THIS\"><feImage href=\"#THISg\"/></filter>",
        ] {
            let part = part.replace("SHAPE", "path d=\"M0 0h9v9z\"");
            let number = |i: usize| part.replace("THIS", &format!("a{i}")).replace("LAST", &format!("a{}", i - 1));
            check(&|depth| svg(&(1..=depth).map(number).collect::<String>()), 5, 40);
        }

        // Something long is needed again and again.
        let copy = "<use href=\"#a\"/>";
        for (start, value, end, again, much) in [
            ("<path id=\"a\" d=\"M0 0", "h9", "\"/><g>", copy, 10_000),
            ("<path id=\"a\" d=\"M0 0h9\" style=\"", "fill:red;", "\"/><g>", copy, 10_000),
            ("<text id=\"a\">", "A", "</text><g>", copy, 1000),
            ("<g font-family=\"", "A,", "B\">", "<text>A</text>", 5000),
            ("<g stroke=\"red\" stroke-dasharray=\"", "1 ", "\">", "<path d=\"M0 0h9\"/>", 10_000),
        ] {
            let image = |count: usize| [start, &value.repeat(count), end, &again.repeat(count), "</g>"].concat();
            check(&|count| svg(&image(count)), 50, much);
        }

        // Attributes are compared with each other, and rules with everything around a part, in all combinations.
        let attributes = |count: usize| (0..count).map(|i| format!("a{i}=\"\" ")).collect::<String>();
        check(&|count| svg(&format!("<g {}/>", attributes(count))), 500, 60_000);
        let nested = |depth: usize| ["<g>", "<path/>", "</g>"].map(|tag| tag.repeat(4 * depth)).concat();
        let rule = |depth: usize| format!("<style>.a {}path {{ fill: red }}</style>", "g ".repeat(depth));
        check(&|depth| svg(&[rule(depth), nested(depth)].concat()), 3, 15);

        // Little text stands for a lot of text.
        let start = format!("<!DOCTYPE svg [<!ENTITY a \"{}\">]>", "A".repeat(5000));
        check(&|count| [&start, &*svg(&format!("<desc>{}</desc>", "&a;".repeat(count)))].concat(), 10, 100_000);
        let packed = |count: usize| {
            let mut packed = GzEncoder::new(Vec::new(), flate2::Compression::fast());
            packed.write_all(svg(&"<g/>".repeat(count)).as_bytes()).unwrap();
            packed.finish().unwrap()
        };
        assert_eq!(message(svg(&"<g/>".repeat(200_000)).as_bytes()), None);
        assert_eq!([1000, 200_000].map(|count| message(&packed(count))), [None, Some(too_much().message)]);

        // Each large picture has to be unpacked, but the same one only once.
        let picture = |color: u8| {
            let mut out = Vec::new();
            let mut encoder = png::Encoder::new(&mut out, 8000, 8000);
            encoder.set_color(png::ColorType::Grayscale);
            encoder.set_depth(png::BitDepth::One);
            encoder.write_header().unwrap().write_image_data(&vec![color; 8_000_000]).unwrap();
            format!("<image width=\"9\" height=\"9\" href=\"data:image/png;base64,{}\"/>", as_base64(&out))
        };
        assert_eq!(message(svg(&picture(0).repeat(5)).as_bytes()), None);
        let different = svg(&[0, 255, 1, 2, 3].map(picture).concat());
        assert_eq!(message(different.as_bytes()), Some(too_much().message));
    }

    /// These numbers and comments stop the original libraries, or keep them busy for years.
    #[test]
    fn survives_what_is_absurd() {
        let fonts = typefaces(&["Carlito-Regular"]);
        let red = |content: &str| prepared(content, &fonts).matches("fill=\"#ff0000\"").count();

        // An arc can consist of billions of curves, or thousands of arcs of nothing at all.
        let billions = svg("<path d=\"M0 0a1e60 1e60 0 1 1 1e60 1e60\"/>");
        assert_eq!(read(billions.as_bytes(), &fonts).err().map(|error| error.message), Some(too_much().message));
        red("<circle r=\"1e37\"/><rect width=\"1e37\" height=\"1e37\" rx=\"1e37\"/>");
        for radius in ["1e15", "1e29", "1e200"] {
            assert_eq!(red(&format!("<path fill=\"#f00\" d=\"M0 0a{radius} {radius} 0 0 1 9 9v9z\"/>")), 1, "{radius}");
        }
        let nothing = "a9e17 9e17 0 1 1 1 1".repeat(100_000);
        assert_eq!(red(&format!("<path fill=\"#f00\" d=\"M0 0h9v9{nothing}\"/>")), 1);

        // The larger a text gets, the more exactly the length of its curve has to be known, but there's an end.
        let curve = "<path id=\"a\" d=\"M0 0C0 90 90 90 90 0\"/>";
        let letters = format!("<textPath href=\"#a\">{}</textPath>", "A".repeat(200));
        prepared(&format!("{curve}<text font-size=\"1\" transform=\"scale(1e20)\">{letters}</text>"), &fonts);

        // Rules can have thousands of comments, or parts.
        let rule = |selector: &str| format!("<style>{selector} {{ fill: #f00 }}</style><path d=\"M0 0h9v9z\"/>");
        assert_eq!(red(&rule(&format!("path{}", "/**/ ".repeat(100_000)))), 1);
        assert_eq!(red(&rule(&format!("svg{} path", " ".repeat(100_000)))), 1);
        assert_eq!(red(&rule(&format!("{}path", "* ".repeat(100_000)))), 0);

        // Boxes can be so small or large that computers can't tell their size.
        for size in ["1e-38", "1e-30", "1e-9", "1e9", "1e30", "1e38"] {
            for part in ["clipPath", "mask", "pattern", "filter", "linearGradient"] {
                let size = format!("width=\"{size}\" height=\"{size}\" x=\"{size}\"");
                let inside = format!("<rect {size}/><feFlood/><stop/><stop offset=\"1\" stop-color=\"red\"/>");
                let look =
                    "fill=\"url(#a)\" stroke=\"url(#a)\" filter=\"url(#a)\" clip-path=\"url(#a)\" mask=\"url(#a)\"";
                for units in ["userSpaceOnUse", "objectBoundingBox"] {
                    let kinds = ["clipPath", "mask", "maskContent", "pattern", "patternContent", "filter", "gradient"];
                    let units: String = kinds.iter().map(|kind| format!(" {kind}Units=\"{units}\"")).collect();
                    red(&format!(
                        "<{part} id=\"a\" {size}{units}>{inside}</{part}><rect {size} {look}/><path d=\"M1 1h9v9z\" {look}/>"
                    ));
                }
            }
        }
    }

    /// Otherwise a small file could stop the whole program.
    #[test]
    fn refuses_what_is_too_deep() {
        let shape = |look: String| format!("<path d=\"M0 0h9v9z\" {look}/>");
        let nested = |start: &str, end: &str, depth: usize| {
            format!("{}{}<text>A</text>{}", start.repeat(depth), shape("".into()), end.repeat(depth))
        };
        let texts = |depth: usize| format!("<text>{}A{}</text>", "<tspan>".repeat(depth), "</tspan>".repeat(depth));
        // Each part leads to the one before it.
        let chain = |part: &dyn Fn(usize) -> String, look: &str, depth: usize| {
            let parts: String = (1..=depth).map(part).collect();
            format!("{parts}{}", shape(format!("{look}=\"url(#a{depth})\"")))
        };
        let square = "width=\"9\" height=\"9\" patternUnits=\"userSpaceOnUse\"";
        let pattern = |i: usize| {
            format!("<pattern id=\"a{i}\" {square}>{}</pattern>", shape(format!("fill=\"url(#a{})\"", i - 1)))
        };
        let clip =
            |i: usize| format!("<clipPath id=\"a{i}\" clip-path=\"url(#a{})\">{}</clipPath>", i - 1, shape("".into()));
        let clip_inside =
            |i: usize| format!("<clipPath id=\"a{i}\">{}</clipPath>", shape(format!("clip-path=\"url(#a{})\"", i - 1)));
        let mask = |i: usize| format!("<mask id=\"a{i}\" mask=\"url(#a{})\">{}</mask>", i - 1, shape("".into()));
        let filter = |i: usize| {
            let source = shape(format!("id=\"b{i}\" filter=\"url(#a{})\"", i - 1));
            format!("<filter id=\"a{i}\"><feImage href=\"#b{i}\"/></filter>{source}")
        };
        let images: [&dyn Fn(usize) -> String; 9] = [
            &|depth| nested("<g>", "</g>", depth),
            &|depth| nested("<svg>", "</svg>", depth),
            &|depth| nested("<switch>", "</switch>", depth),
            &texts,
            &|depth| chain(&pattern, "fill", depth),
            &|depth| chain(&clip, "clip-path", depth),
            &|depth| chain(&clip_inside, "clip-path", depth),
            &|depth| chain(&mask, "mask", depth),
            &|depth| chain(&filter, "filter", depth),
        ];
        let read = |content: String| read(svg(&content).as_bytes(), &typefaces(&["Carlito-Regular"]));
        for image in images {
            assert!(read(image(40)).is_ok(), "{}", image(2));
            for depth in [120, 5000] {
                let message = read(image(depth)).map(|_| ()).unwrap_err().message;
                let expected = "This SVG image has too many parts, or too many of them lie inside each other.";
                assert_eq!(message, expected, "{}", image(2));
            }
        }
        // An image inside of an image can only be half as deep.
        let inside = |content: String| {
            format!("<image href=\"data:image/svg+xml;base64,{}\"/>", as_base64(svg(&content).as_bytes()))
        };
        assert!(!read(inside(images[0](40))).unwrap().1.pictures);
        assert!(read(inside(images[0](60))).unwrap().1.pictures);
        assert!(!read(inside(inside(images[0](20)))).unwrap().1.pictures);
        assert!(read(inside(inside(images[0](30)))).unwrap().1.pictures);
    }
}
