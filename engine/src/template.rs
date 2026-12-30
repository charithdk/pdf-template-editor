//! The template document: what `template.json` inside a `.pdftemplate` file contains.
//!
//! Reading is strict. A field or block this version doesn't know is an error and never skipped, because skipping it
//! would quietly produce a different PDF.

use crate::attachments::{self, Relationship};
use crate::barcodes::BarcodeKind;
use crate::conditions::Condition;
use crate::data;
use crate::error::{Code, Error, Problem, Result};
use crate::format::Format;
use crate::json;
use crate::numerals::Numerals;
use crate::package::{ATTACHMENTS, IMAGES};
use serde::de::value::MapAccessDeserializer;
use serde::de::{DeserializeOwned, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer, de};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

pub const FORMAT: &str = "pdf-template";
/// Goes up whenever a template can contain something that older versions of the libraries can't draw.
pub const VERSION: u64 = 6;
/// Before this version, a tab was the same as a space.
const FIRST_WITH_TABS: u64 = 6;

/// The largest page a PDF viewer has to support, in points.
const MAX_PAGE: f32 = 14_400.0;
const MAX_FONT_SIZE: f32 = 1638.0;
/// Room for text that has to be left between the margins, in points.
const MIN_TEXT_AREA: f32 = 36.0;
/// How deep lists can be nested, as in Word.
pub const LIST_LEVELS: u8 = 9;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Template {
    #[serde(rename = "format")]
    _format: String,
    version: u64,
    #[serde(default)]
    pub title: String,
    /// What PDF programs show about the document.
    #[serde(default)]
    pub details: Details,
    /// The language of the text, such as `en-US`.
    #[serde(default = "default_language")]
    pub language: String,
    #[serde(default)]
    pub page: PageSetup,
    pub styles: BTreeMap<String, Style>,
    /// Font families to try for letters that the chosen font doesn't have.
    #[serde(default)]
    pub fallback_fonts: Vec<String>,
    /// Fonts of existing PDFs often only have the letters that the PDF needs. This says which family is closest to each of
    /// them, for words with other letters.
    #[serde(default)]
    pub font_substitutes: BTreeMap<String, String>,
    #[serde(default)]
    pub inputs: Vec<Input>,
    /// A complete example of the data.
    #[serde(default)]
    pub sample: Map<String, Value>,
    #[serde(default)]
    pub header: Vec<Block>,
    pub body: Vec<Block>,
    #[serde(default)]
    pub footer: Vec<Block>,
    /// The header and footer of the first page, if they are different there.
    #[serde(default)]
    pub first_page: Option<HeaderFooter>,
    /// Those of all pages with an even number, if they are different there. The others are for odd ones then.
    #[serde(default)]
    pub even_pages: Option<HeaderFooter>,
    #[serde(default)]
    pub page_numbers: PageNumbering,
    #[serde(default)]
    pub bookmarks: Bookmarks,
    /// Files that every PDF gets.
    #[serde(default)]
    pub attachments: Vec<Attachment>,
}

/// Without a title of its own, the PDF gets that of the template.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Details {
    pub title: Words,
    pub author: Words,
    pub subject: Words,
    pub keywords: Words,
}

/// Which bookmarks a PDF has.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bookmarks {
    /// One for each heading.
    #[default]
    Headings,
    /// The same, and PDF programs show them when they open the file.
    Shown,
    None,
}

/// A file inside of the PDF, which isn't shown on its pages.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attachment {
    /// The name of a file next to the template, such as `attachments/terms.pdf`.
    pub file: String,
    /// What it's called in the PDF. Without it, the same as next to the template.
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub relationship: Relationship,
    /// Such as `application/pdf`. Without it, the ending of the name decides.
    #[serde(default, rename = "type")]
    kind: Option<String>,
}

impl Attachment {
    pub fn name(&self) -> &str {
        self.name.as_deref().unwrap_or_else(|| self.file.rsplit('/').next().unwrap_or_default())
    }

    pub fn kind(&self) -> &str {
        self.kind.as_deref().unwrap_or_else(|| attachments::kind_of(self.name()))
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct HeaderFooter {
    pub header: Vec<Block>,
    pub footer: Vec<Block>,
}

/// How page numbers are written, and which one the first page has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PageNumbering {
    pub format: Numerals,
    pub start: u32,
}

impl Default for PageNumbering {
    fn default() -> Self {
        PageNumbering { format: Numerals::Digits, start: 1 }
    }
}

impl PageNumbering {
    /// The number that a page has. The first one is page 1 here, whatever its number is.
    pub fn number(&self, page: usize) -> u32 {
        self.start.saturating_add(u32::try_from(page - 1).unwrap_or(u32::MAX))
    }

    pub fn write(&self, page: usize) -> String {
        self.format.write(self.number(page))
    }

    /// The page whose number is the widest in most fonts.
    pub fn widest(&self, pages: impl Iterator<Item = usize>) -> Option<usize> {
        let width = |letter: char| match letter {
            'm' | 'w' | 'M' | 'W' => 3,
            'i' | 'j' | 'l' | 'I' => 1,
            _ => 2,
        };
        pages.max_by_key(|page| self.write(*page).chars().map(width).sum::<u32>())
    }
}

fn default_language() -> String {
    "en-US".into()
}

/// Page size and margins in points (1/72 inch).
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct PageSetup {
    pub width: f32,
    pub height: f32,
    pub margins: Margins,
    /// From the top edge of the page to the header.
    pub header_distance: f32,
    /// From the footer to the bottom edge of the page.
    pub footer_distance: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Margins {
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub left: f32,
}

impl Default for PageSetup {
    fn default() -> Self {
        // A4 with Word's default margins of one inch.
        PageSetup {
            width: 595.28,
            height: 841.89,
            margins: Margins { top: 72.0, right: 72.0, bottom: 72.0, left: 72.0 },
            header_distance: 36.0,
            footer_distance: 36.0,
        }
    }
}

impl PageSetup {
    pub fn text_width(&self) -> f32 {
        self.width - self.margins.left - self.margins.right
    }

    pub fn text_height(&self) -> f32 {
        self.height - self.margins.top - self.margins.bottom
    }
}

/// A named look for paragraphs, like the styles in Word.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Style {
    pub name: String,
    #[serde(default)]
    pub role: Role,
    pub font: String,
    pub size: f32,
    pub color: Color,
    /// Multiples of the font's own line height, as in Word. 1 is single spacing.
    pub line_spacing: f32,
    #[serde(default)]
    pub bold: bool,
    #[serde(default)]
    pub italic: bool,
    #[serde(default)]
    pub underline: bool,
    #[serde(default)]
    pub strike: bool,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub indent: Indent,
    #[serde(default)]
    pub space_before: f32,
    #[serde(default)]
    pub space_after: f32,
    #[serde(default)]
    pub keep_with_next: bool,
}

/// How far text stays away from the edges, in points.
#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct Indent {
    /// The side where lines start: left in English, right in Arabic.
    pub start: f32,
    pub end: f32,
    /// Added to the first line only. Below zero, the other lines are further in than the first. The first line starts at
    /// the edge at the most.
    pub first_line: f32,
}

/// What a paragraph is, for people using a screen reader and for the outline of the document.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    #[default]
    Paragraph,
    Heading1,
    Heading2,
    Heading3,
    Heading4,
    Heading5,
    Heading6,
}

impl Role {
    /// The heading level, or 0 for ordinary text.
    pub fn level(self) -> u8 {
        self as u8
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Align {
    /// Left in English, right in Arabic.
    #[default]
    Start,
    Center,
    End,
    Justify,
}

/// `#RRGGBB` in the sRGB colour space. Other colour spaces will get their own notation, such as `cmyk(...)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Color(pub [u8; 3]);

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Color([red, green, blue]) = self;
        write!(f, "#{red:02X}{green:02X}{blue:02X}")
    }
}

impl Serialize for Color {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Color {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        let digits = text.strip_prefix('#').filter(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()));
        match digits.and_then(|d| u32::from_str_radix(d, 16).ok()) {
            Some(v) => Ok(Color([(v >> 16) as u8, (v >> 8) as u8, v as u8])),
            None => Err(de::Error::custom(format!("\"{text}\" is not a colour like #1A56DB"))),
        }
    }
}

/// Something the template needs from the data.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    /// Dots group values: `customer.name` is `{"customer": {"name": ...}}` in the data.
    pub name: String,
    #[serde(rename = "type")]
    pub kind: InputType,
    #[serde(default)]
    pub required: bool,
    /// What each entry of a list contains. That can be lists as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<Input>,
}

/// An input, and the lists that it's in.
pub struct Found<'a, 'n> {
    pub input: &'a Input,
    /// The full names of these lists, from the outside in, such as `orders` and `orders.items`.
    pub lists: Vec<&'n str>,
    /// What the input is called within an entry of the last one.
    pub name: &'n str,
}

/// Finds an input by its full name, such as `orders.items.price`.
pub fn find_input<'a, 'n>(inputs: &'a [Input], name: &'n str) -> Option<Found<'a, 'n>> {
    let (mut inputs, mut start) = (inputs, 0);
    let mut lists = Vec::new();
    loop {
        let rest = &name[start..];
        if let Some(input) = inputs.iter().find(|input| input.name == rest) {
            return Some(Found { input, lists, name: rest });
        }
        let list = inputs.iter().find(|input| input.kind == InputType::List && is_inside(rest, &input.name))?;
        let end = start + list.name.len();
        lists.push(&name[..end]);
        (inputs, start) = (&list.fields, end + 1);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum InputType {
    Text,
    Number,
    /// A day, with or without a time.
    Date,
    /// Yes or no.
    Boolean,
    Image,
    List,
}

impl InputType {
    /// What it is, as it's called in messages.
    pub fn name(self) -> &'static str {
        match self {
            InputType::Text => "text",
            InputType::Number => "a number",
            InputType::Date => "a date",
            InputType::Boolean => "yes or no",
            InputType::Image => "an image",
            InputType::List => "a list",
        }
    }

    /// Whether its values can be printed in a line of text.
    pub fn is_text(self) -> bool {
        !matches!(self, InputType::Image | InputType::List)
    }
}

/// What says whether a file is a template that this version can read.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Kind {
    format: Value,
    version: Value,
}

#[derive(Debug, Clone)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    Image(Image, ObjectPlace),
    Barcode(Barcode, ObjectPlace),
    Shape(Shape, ObjectPlace),
    FormField(FormField, FieldLook, ObjectPlace),
    PageBreak(PageBreak),
    PdfPage(PdfPage),
    Section(Section),
}

/// What follows starts on a new page.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PageBreak {
    pub when: Option<Condition>,
}

/// Several blocks that appear once for each entry of a list.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Section {
    /// The name of the list.
    pub repeat: String,
    /// When an entry is shown. This is checked for each of them.
    #[serde(default)]
    pub when: Option<Condition>,
    /// Starts every entry but the first one on a new page.
    #[serde(default)]
    pub new_page: bool,
    #[serde(default)]
    pub content: Vec<Block>,
}

impl<'de> Deserialize<'de> for Block {
    // Written by hand because serde's tagged enums can't hold the decimal numbers that serde_json produces here.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        deserializer.deserialize_map(BlockVisitor)
    }
}

struct BlockVisitor;

impl<'de> Visitor<'de> for BlockVisitor {
    type Value = Block;

    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a block")
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> std::result::Result<Block, A::Error> {
        let mut fields = Map::new();
        while let Some(name) = map.next_key::<String>()? {
            let value: Value = map.next_value()?;
            // The editor always writes the type first. Then the rest doesn't have to be kept until that's known, which
            // makes a difference for the large pages of existing PDFs.
            if name == "type" && fields.is_empty() {
                let rest = MapAccessDeserializer::new(&mut map);
                match value.as_str() {
                    Some("paragraph") => return Paragraph::deserialize(rest).map(Block::Paragraph),
                    Some("table") => return Table::deserialize(rest).map(Block::Table),
                    Some("pdf-page") => return PdfPage::deserialize(rest).map(Block::PdfPage),
                    _ => {}
                }
            }
            fields.insert(name, value);
        }
        let Some(Value::String(kind)) = fields.remove("type") else {
            return Err(de::Error::custom("a block has no \"type\""));
        };
        let block = match kind.as_str() {
            "paragraph" => serde_json::from_value(Value::Object(fields)).map(Block::Paragraph),
            "table" => serde_json::from_value(Value::Object(fields)).map(Block::Table),
            "image" => object(fields).map(|(image, place)| Block::Image(image, place)),
            "barcode" => object(fields).map(|(barcode, place)| Block::Barcode(barcode, place)),
            "shape" => object(fields).map(|(shape, place)| Block::Shape(shape, place)),
            "form-field" => take(&mut fields, &["font", "size", "color", "bold", "italic"]).and_then(|look| {
                let (field, place) = object(fields)?;
                Ok(Block::FormField(field, look, place))
            }),
            "page-break" => serde_json::from_value(Value::Object(fields)).map(Block::PageBreak),
            "pdf-page" => serde_json::from_value(Value::Object(fields)).map(Block::PdfPage),
            "section" => serde_json::from_value(Value::Object(fields)).map(Block::Section),
            other => return Err(de::Error::custom(format!("unknown block type \"{other}\""))),
        };
        block.map_err(de::Error::custom)
    }
}

/// Reads an object that isn't part of a line of text, apart from where it is.
fn object<T: DeserializeOwned>(mut fields: Map<String, Value>) -> serde_json::Result<(T, ObjectPlace)> {
    let place = take(&mut fields, &["align", "spaceAfter", "placement", "when"])?;
    Ok((serde_json::from_value(Value::Object(fields))?, place))
}

/// Takes some of the fields out, and reads them on their own.
fn take<T: DeserializeOwned>(fields: &mut Map<String, Value>, names: &[&str]) -> serde_json::Result<T> {
    let own = names.iter().filter_map(|name| fields.remove_entry(*name)).collect();
    serde_json::from_value(Value::Object(own))
}

/// Everything that is set here goes before what the style says.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Paragraph {
    #[serde(default = "default_style")]
    pub style: String,
    #[serde(default)]
    pub align: Option<Align>,
    #[serde(default)]
    pub line_spacing: Option<f32>,
    /// On pages of an existing PDF, the exact distance between lines in points, instead of `line_spacing`.
    #[serde(default)]
    pub line_height: Option<f32>,
    /// On pages of an existing PDF, it can be negative.
    #[serde(default)]
    pub space_before: Option<f32>,
    #[serde(default)]
    pub space_after: Option<f32>,
    #[serde(default)]
    pub indent: Option<Indent>,
    #[serde(default)]
    pub list: Option<ListItem>,
    #[serde(default)]
    pub when: Option<Condition>,
    #[serde(default)]
    pub content: Vec<Inline>,
    #[serde(default)]
    pub original: Option<Original>,
}

fn default_style() -> String {
    "normal".into()
}

impl Default for Paragraph {
    fn default() -> Self {
        Paragraph {
            style: default_style(),
            align: None,
            line_spacing: None,
            line_height: None,
            space_before: None,
            space_after: None,
            indent: None,
            list: None,
            when: None,
            content: Vec::new(),
            original: None,
        }
    }
}

/// How a paragraph looks in the PDF that it comes from. Lines that haven't changed are taken from there.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Original {
    /// Where the paragraph is, from the top of the page. What belongs next to it or below it moves along. Without a
    /// height, it's unknown.
    pub y: f32,
    pub height: f32,
    /// The number or bullet in front of the first line.
    pub label: Option<String>,
    pub lines: Vec<OriginalLine>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OriginalLine {
    /// The text of the line, with the space at its end. Positions count UTF-16 units, and a variable, page number or
    /// picture as one.
    pub from: usize,
    pub to: usize,
    /// Where the line starts, from the left edge of the frame or table cell, and how wide it is without that space.
    pub x: f32,
    pub width: f32,
    /// Where the letters stand, from the top of the page.
    pub y: f32,
    /// The parts of the page that show this line. Without any, only the end of the line stays where it was.
    #[serde(default)]
    pub pieces: Vec<u32>,
    /// The page number and the number of pages that these parts show, if there are any in the line. Where they are others,
    /// the line is written again.
    pub numbers: Option<[usize; 2]>,
}

/// Makes a paragraph an entry of a list. Entries that follow each other are one list.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ListItem {
    #[serde(rename = "type")]
    pub kind: ListKind,
    /// 0 for the outermost list.
    #[serde(default)]
    pub level: u8,
    /// The character of a bullet, or a number in the wanted notation: `1.`, `a)`, `(i)`, `A.`, or `1.1.` for numbers
    /// that include those of the levels above.
    #[serde(default)]
    pub label: Option<String>,
    #[serde(default)]
    pub start: Option<Start>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListKind {
    Bullet,
    Number,
    /// A further paragraph of the entry above, without a label.
    Plain,
}

/// Where the numbers of a list start, if it isn't at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Start {
    At(u32),
    /// Goes on from the last list, although there is other text in between.
    Continue,
}

impl<'de> Deserialize<'de> for Start {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let number = value.as_u64().and_then(|number| u32::try_from(number).ok());
        match (number, value.as_str()) {
            (Some(number), _) if number <= MAX_NUMBER => Ok(Start::At(number)),
            (_, Some("continue")) => Ok(Start::Continue),
            _ => Err(de::Error::custom(format!("a list can't start at {value}"))),
        }
    }
}

const MAX_NUMBER: u32 = 999_999;

/// A text with variables in it that isn't a line of the document, such as the description of an image or what is in a
/// barcode. In the template, it's a list of pieces, or only the text if there is no variable.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Words(pub Vec<Part>);

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Part {
    pub text: Option<String>,
    pub variable: Option<String>,
    /// How the variable is printed.
    pub format: Option<Format>,
}

impl Words {
    /// The text, if nothing in it comes from the data.
    pub fn plain(&self) -> Option<String> {
        self.0.iter().map(|part| part.text.as_deref().filter(|_| part.variable.is_none())).collect()
    }
}

impl<'de> Deserialize<'de> for Words {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::Null => Ok(Words::default()),
            Value::String(text) => Ok(Words(vec![Part { text: Some(text), variable: None, format: None }])),
            parts @ Value::Array(_) => serde_json::from_value(parts).map(Words).map_err(de::Error::custom),
            other => Err(de::Error::custom(format!("{other} is neither a text nor a list of pieces"))),
        }
    }
}

/// A stretch of text, a variable, a page number, an image, a barcode or a field to fill in, and how it differs from the
/// paragraph's style.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Inline {
    pub text: Option<String>,
    /// The name of an input. Fields of a list are written `items.price`.
    pub variable: Option<String>,
    /// How a variable is printed. Without one, it's printed as it is in the data.
    pub format: Option<Format>,
    pub field: Option<Field>,
    pub image: Option<Image>,
    pub barcode: Option<Barcode>,
    #[serde(rename = "formField")]
    pub form_field: Option<FormField>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub strike: Option<bool>,
    pub size: Option<f32>,
    pub color: Option<Color>,
    pub highlight: Option<Color>,
    pub font: Option<String>,
    pub position: Option<Position>,
    /// A web address.
    pub link: Option<String>,
    pub when: Option<Condition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Field {
    PageNumber,
    PageCount,
    /// The number of the entry in what repeats for a list, counted from 1. Entries that aren't shown don't count.
    EntryNumber,
}

/// Small text above or below the others.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Position {
    #[serde(skip)]
    #[default]
    Normal,
    Superscript,
    Subscript,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Image {
    /// The name of a file next to the template, such as `images/3f9a01c2.png`.
    #[serde(default)]
    pub source: Option<String>,
    /// The name of an input that has the image, in place of `source`. If there is none in the data, the room stays empty.
    #[serde(default)]
    pub variable: Option<String>,
    pub width: f32,
    pub height: f32,
    /// Without it, an image from the template is stretched, and one from the data keeps its proportions.
    #[serde(default)]
    pub fit: Option<Fit>,
    #[serde(default)]
    pub anchor: Anchor,
    /// What the image shows, for people who can't see it.
    #[serde(default)]
    pub alt: Words,
    /// Says that the image has no meaning, so screen readers skip it.
    #[serde(default)]
    pub decorative: bool,
}

/// How an image fills its room.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// As large as possible. Some of the room can stay empty.
    Contain,
    /// So large that no room is left. What doesn't fit is cut off.
    Cover,
    /// Exactly as large as the room, whatever that does to its proportions.
    Stretch,
}

/// Where an image is that leaves some of its room empty, or which part of it is never cut off.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    #[default]
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
}

impl Anchor {
    /// How much of the room that is left over goes to the left of something, and above it.
    pub fn shares(self) -> [f32; 2] {
        let x = match self {
            Anchor::TopLeft | Anchor::Left | Anchor::BottomLeft => 0.0,
            Anchor::Top | Anchor::Center | Anchor::Bottom => 0.5,
            Anchor::TopRight | Anchor::Right | Anchor::BottomRight => 1.0,
        };
        let y = match self {
            Anchor::TopLeft | Anchor::Top | Anchor::TopRight => 0.0,
            Anchor::Left | Anchor::Center | Anchor::Right => 0.5,
            Anchor::BottomLeft | Anchor::Bottom | Anchor::BottomRight => 1.0,
        };
        [x, y]
    }
}

/// A QR code or barcode. It's as large as its bars, so it needs some white space around it.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Barcode {
    pub kind: BarcodeKind,
    #[serde(default)]
    pub content: Words,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub color: Color,
    /// Prints the content below the bars, for people. That makes the bars shorter, not the barcode higher.
    #[serde(default)]
    pub show_text: bool,
    /// What the code is for, for people who can't see it. Without it, they get its content.
    #[serde(default)]
    pub alt: Words,
}

/// Something in the finished PDF that somebody can fill in, tick or sign with a PDF program.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FormField {
    pub kind: FieldKind,
    /// The name under which programs find what somebody has filled in. Dots group names, as those of inputs. Fields with
    /// the same name are one field that is there in several places. In something that repeats, the number of the entry
    /// is added to it.
    pub name: String,
    /// What to fill in, for people who can't see the page. PDF programs also show it next to the mouse.
    #[serde(default)]
    pub label: Words,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub required: bool,
    /// Shows a value that nobody can change.
    #[serde(default)]
    pub read_only: bool,
    #[serde(default)]
    pub fill: Option<Color>,
    #[serde(default)]
    pub border: Option<Line>,
    /// What is in a text or a dropdown at first.
    #[serde(default)]
    pub value: Words,
    #[serde(default)]
    pub text_align: Align,
    /// Lets a text have several lines.
    #[serde(default)]
    pub multiline: bool,
    /// The most letters that a text can have.
    #[serde(default)]
    pub max_length: Option<u32>,
    /// Whether a checkbox or radio button is on at first.
    #[serde(default)]
    pub checked: Checked,
    /// What a radio button stands for. Of the buttons with the same name, only one can be on.
    #[serde(default)]
    pub option: Option<String>,
    /// What a dropdown has to choose from.
    #[serde(default)]
    pub options: Vec<Choice>,
    /// Also takes other texts than the options of a dropdown.
    #[serde(default)]
    pub editable: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum FieldKind {
    Text,
    Checkbox,
    Radio,
    Dropdown,
    /// Where somebody can sign, with a certificate.
    Signature,
}

impl FieldKind {
    /// What it is, as it's called in messages.
    pub fn name(self) -> &'static str {
        match self {
            FieldKind::Text => "a text field",
            FieldKind::Checkbox => "a checkbox",
            FieldKind::Radio => "a radio button",
            FieldKind::Dropdown => "a dropdown",
            FieldKind::Signature => "a signature box",
        }
    }

    /// Whether there is text in it.
    pub fn has_text(self) -> bool {
        matches!(self, FieldKind::Text | FieldKind::Dropdown)
    }

    /// Whether it can be on or off.
    pub fn has_state(self) -> bool {
        matches!(self, FieldKind::Checkbox | FieldKind::Radio)
    }
}

/// Whether something is on: always, never, or if a condition is met.
#[derive(Debug, Clone, PartialEq)]
pub enum Checked {
    Always(bool),
    When(Condition),
}

impl Default for Checked {
    fn default() -> Self {
        Checked::Always(false)
    }
}

impl<'de> Deserialize<'de> for Checked {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        match Value::deserialize(deserializer)? {
            Value::Bool(is_on) => Ok(Checked::Always(is_on)),
            condition => serde_json::from_value(condition).map(Checked::When).map_err(de::Error::custom),
        }
    }
}

/// What people see in a dropdown, and the value that programs get. In the template, it's only a text if both are the same.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub text: String,
    pub value: String,
}

impl<'de> Deserialize<'de> for Choice {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Both {
            text: String,
            value: String,
        }
        let Both { text, value } = match Value::deserialize(deserializer)? {
            Value::String(text) => Both { value: text.clone(), text },
            both => serde_json::from_value(both).map_err(de::Error::custom)?,
        };
        Ok(Choice { text: data::one_line(&text), value: data::one_line(&value) })
    }
}

/// How the text in a field looks that isn't part of a line of text. What isn't there is as in the style `normal`.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct FieldLook {
    pub font: Option<String>,
    pub size: Option<f32>,
    pub color: Option<Color>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
}

/// Where an image, barcode, shape or field is that isn't part of a line of text.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct ObjectPlace {
    /// Only counts without a placement.
    pub align: Align,
    pub space_after: f32,
    pub placement: Option<Placement>,
    pub when: Option<Condition>,
}

/// A line, a rectangle or another figure. With text in it, it's a text box.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Shape {
    pub shape: ShapeKind,
    pub width: f32,
    /// If the text needs more room, the shape becomes higher.
    pub height: f32,
    /// The corner where a line or an arrow starts. It ends in the opposite one.
    #[serde(default)]
    pub from: Corner,
    #[serde(default)]
    pub fill: Option<Color>,
    #[serde(default)]
    pub border: Option<Line>,
    #[serde(default = "default_box_padding")]
    pub padding: Padding,
    #[serde(default)]
    pub vertical_align: VerticalAlign,
    #[serde(default)]
    pub content: Vec<Block>,
    /// What the shape shows, for people who can't see it. Without it, screen readers only get the text inside.
    #[serde(default)]
    pub alt: Words,
}

fn default_box_padding() -> Padding {
    Padding { x: 7.2, y: 3.6 }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ShapeKind {
    Rectangle,
    RoundedRectangle,
    Ellipse,
    Triangle,
    Diamond,
    Line,
    Arrow,
}

impl ShapeKind {
    /// Whether there is an inside that text can be in.
    pub fn has_inside(self) -> bool {
        !matches!(self, ShapeKind::Line | ShapeKind::Arrow)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Corner {
    #[default]
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// Takes an image, barcode, shape or field out of the text. Without it, the object has a line of its own between the
/// paragraphs.
///
/// The object belongs to the block after it, and moves along with it. On a page of an existing PDF, it lies on top of the
/// page instead, or behind the text there, and moves down together with what is above it in the PDF.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement {
    pub wrap: Wrap,
    #[serde(default)]
    pub x: f32,
    #[serde(default)]
    pub y: f32,
    #[serde(default)]
    pub origin: Origin,
}

/// What the text does where the object is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Wrap {
    /// Flows next to it, on the side with more room.
    Square,
    /// Stops above it and goes on below.
    TopBottom,
    /// Nothing, and is drawn over it.
    Behind,
    /// Nothing, and is covered by it.
    Front,
}

/// Where `x` and `y` count from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    /// The left edge of the text, and the top of the block after the object. On a page of an existing PDF, it's the top
    /// left corner of the page before anything on it has moved.
    #[default]
    Text,
    /// The top left corner of the page. The object stays there, even if other things on the page of a PDF move.
    Page,
}

/// How a border is drawn. A width of 0 means that there is none.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Line {
    #[serde(default = "default_border_color")]
    pub color: Color,
    pub width: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VerticalAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Table {
    /// Relative column widths.
    pub columns: Vec<f32>,
    /// How much of the width of the text the table takes up. 1 is all of it.
    #[serde(default = "full_width")]
    pub width: f32,
    /// Where a table is that is narrower than the text.
    #[serde(default)]
    pub align: Align,
    /// How many rows at the top are headings. They are repeated on every page.
    #[serde(default)]
    pub header_rows: usize,
    /// How many columns at the start are headings for their rows. That only makes a difference for people who can't see
    /// the table.
    #[serde(default)]
    pub header_columns: usize,
    /// Says that the table only puts things next to each other. Screen readers then read them one after the other, as if
    /// there were no table.
    #[serde(default)]
    pub layout: bool,
    #[serde(default)]
    pub borders: Borders,
    #[serde(default = "default_border_color")]
    pub border_color: Color,
    #[serde(default = "default_border_width")]
    pub border_width: f32,
    #[serde(default = "default_padding")]
    pub cell_padding: Padding,
    #[serde(default)]
    pub space_after: f32,
    #[serde(default)]
    pub when: Option<Condition>,
    pub rows: Vec<Row>,
    #[serde(default)]
    pub original: Option<OriginalTable>,
}

fn full_width() -> f32 {
    1.0
}

fn default_border_color() -> Color {
    Color([0, 0, 0])
}

fn default_border_width() -> f32 {
    0.5
}

fn default_padding() -> Padding {
    Padding { x: 5.4, y: 3.0 }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Borders {
    #[default]
    None,
    /// A line under each row.
    Rows,
    Grid,
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Padding {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// The name of a list. The row then appears once for each of its entries. Rows below each other for the same list, or
    /// for lists inside of it, are repeated together.
    #[serde(default)]
    pub repeat: Option<String>,
    /// When the row is shown. If it repeats, this is checked for each entry.
    #[serde(default)]
    pub when: Option<Condition>,
    /// The least height, in points.
    #[serde(default)]
    pub height: f32,
    /// The cells that start in this row. Places that a cell further up reaches into are left out, as in HTML.
    pub cells: Vec<Cell>,
    #[serde(default)]
    pub original: Option<OriginalRow>,
    /// How every second entry looks if the row repeats and the colours of the rows take turns.
    #[serde(default)]
    pub alternate: Option<OriginalRow>,
}

/// Where a table was in the PDF that it comes from.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OriginalTable {
    pub y: f32,
    pub height: f32,
    /// What reaches over several rows, such as a line between two columns: all rows between the two heights.
    pub spans: Vec<OriginalRow>,
}

/// The lines, areas and pictures of one or more table rows in the PDF that they come from.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct OriginalRow {
    pub y: f32,
    pub height: f32,
    /// Parts of the page that become longer with the row.
    pub shapes: Vec<u32>,
    /// Parts of the page that keep their size.
    pub pictures: Vec<u32>,
}

/// A page of an existing PDF. The PDF is cut into pieces with numbers, and the template says what they belong to. What
/// nobody changes is taken from the PDF as it is.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfPage {
    /// The name of a file next to the template, such as `pdf/3f9a01c2.pdf`.
    pub source: String,
    /// Which page of it, counted from 0.
    pub page: usize,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub when: Option<Condition>,
    /// Where content starts and ends on the pages that follow if this one becomes too long. What is repeated and ends above
    /// `top` is the header of the page. It moves what is below it, also on those pages if it becomes longer.
    #[serde(default)]
    pub top: Option<f32>,
    #[serde(default)]
    pub bottom: Option<f32>,
    /// The pieces that stay where they are, also on the pages that follow.
    #[serde(default)]
    pub background: Vec<u32>,
    #[serde(default)]
    pub shapes: Vec<PdfShape>,
    /// The text. Without it, the whole page stays as it is.
    #[serde(default)]
    pub frames: Option<Vec<PdfFrame>>,
    /// Images, barcodes, shapes, text boxes and fields on top of everything else.
    #[serde(default)]
    pub objects: Vec<Block>,
}

/// Where text is on a page of an existing PDF. If it becomes longer, everything below it moves down.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfFrame {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Whether it's on the pages that follow as well, in the same place.
    #[serde(default)]
    pub repeat: bool,
    pub content: Vec<Block>,
}

/// A line, an area or a picture on a page of an existing PDF.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PdfShape {
    #[serde(default)]
    pub pieces: Vec<u32>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// Moves, but always keeps its height.
    #[serde(default)]
    pub rigid: bool,
    /// Whether it's on the pages that follow as well, in the same place.
    #[serde(default)]
    pub repeat: bool,
    /// A web address, or `#page=3` for a page of the same PDF, counted from 1.
    #[serde(default)]
    pub link: Option<String>,
}

impl PdfPage {
    /// What is in the frames and on top of the page.
    pub fn contents(&self) -> impl Iterator<Item = &[Block]> {
        self.frames.iter().flatten().map(|frame| &*frame.content).chain([&*self.objects])
    }

    /// The numbers of all pieces that the page uses.
    pub fn pieces(&self) -> impl Iterator<Item = u32> {
        let mut used = self.background.clone();
        used.extend(self.shapes.iter().flat_map(|shape| &shape.pieces));
        let rows = |row: &OriginalRow| row.shapes.iter().chain(&row.pictures).copied().collect::<Vec<u32>>();
        for content in self.contents() {
            each_paragraph(content, &mut |p| {
                used.extend(p.original.iter().flat_map(|original| &original.lines).flat_map(|line| &line.pieces));
            });
            for block in content {
                let Block::Table(table) = block else { continue };
                let own = table.rows.iter().flat_map(|row| [&row.original, &row.alternate]).flatten();
                let spans = table.original.iter().flat_map(|original| &original.spans);
                used.extend(own.chain(spans).flat_map(rows));
            }
        }
        used.into_iter()
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Cell {
    /// How many columns the cell is wide.
    #[serde(default = "one")]
    pub colspan: usize,
    /// How many rows the cell is high.
    #[serde(default = "one")]
    pub rowspan: usize,
    #[serde(default)]
    pub background: Option<Color>,
    /// Goes before the borders of the table.
    #[serde(default)]
    pub borders: CellBorders,
    #[serde(default)]
    pub vertical_align: VerticalAlign,
    #[serde(default)]
    pub content: Vec<Block>,
}

fn one() -> usize {
    1
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CellBorders {
    pub top: Option<Line>,
    pub right: Option<Line>,
    pub bottom: Option<Line>,
    pub left: Option<Line>,
}

/// Works out the columns of cells, row by row. A cell that is several rows high takes up room in the rows below it.
pub struct Grid {
    /// For each column, how many of the next rows a cell from above still reaches into.
    taken: Vec<usize>,
}

impl Grid {
    pub fn new(columns: usize) -> Self {
        Grid { taken: vec![0; columns] }
    }

    /// The first column of each cell, and whether the cells fill the row exactly. Cells without room get no column.
    pub fn row(&mut self, spans: impl Iterator<Item = (usize, usize)>) -> (Vec<Option<usize>>, bool) {
        let columns = self.taken.len();
        let mut fits = true;
        let mut next = 0;
        let mut starts = Vec::new();
        let mut row = vec![0; columns];
        for (colspan, rowspan) in spans {
            while next < columns && self.taken[next] > 0 {
                next += 1;
            }
            let end = next.saturating_add(colspan);
            let has_room =
                colspan > 0 && rowspan > 0 && end <= columns && self.taken[next..end].iter().all(|t| *t == 0);
            fits &= has_room;
            starts.push(has_room.then_some(next));
            if has_room {
                row[next..end].fill(rowspan);
                next = end;
            }
        }
        fits &= row.iter().zip(&self.taken).all(|(new, old)| *new > 0 || *old > 0);
        for (taken, new) in self.taken.iter_mut().zip(row) {
            *taken = (*taken).max(new).saturating_sub(1);
        }
        (starts, fits)
    }

    /// Whether no cell reaches into the next row.
    pub fn is_even(&self) -> bool {
        self.taken.iter().all(|taken| *taken == 0)
    }
}

impl Template {
    /// Reads and checks `template.json`.
    pub fn parse(json: &str) -> Result<Template> {
        let template = Template::read(json)?;
        let problems = template.mistakes();
        if problems.is_empty() {
            Ok(template)
        } else {
            Err(Error::from_problems(Code::InvalidTemplate, "The template has mistakes.", problems))
        }
    }

    /// Reads a template that may still be work in progress. Names in it can point nowhere.
    pub fn read(json: &str) -> Result<Template> {
        let unreadable =
            |e: serde_json::Error| Error::new(Code::InvalidTemplate, format!("The template can't be read: {e}."));
        let kind: Kind =
            json::read(json).or_else(|e| if e.is_data() { Ok(Kind::default()) } else { Err(unreadable(e)) })?;
        if kind.format.as_str() != Some(FORMAT) {
            let message = format!("This isn't a template: \"format\" must be \"{FORMAT}\".");
            return Err(Error::new(Code::InvalidTemplate, message));
        }
        match kind.version.as_u64() {
            Some(1..=VERSION) => {}
            Some(newer) if newer > VERSION => {
                let message = format!(
                    "This template uses format version {newer}, but this library only knows versions up to {VERSION}. Update the library."
                );
                return Err(Error::new(Code::UnsupportedTemplate, message));
            }
            _ => return Err(Error::new(Code::InvalidTemplate, "The template has no valid \"version\".")),
        }
        let mut template: Template = json::read(json).map_err(unreadable)?;
        let others = [&mut template.first_page, &mut template.even_pages].into_iter().flatten();
        let others = others.flat_map(|pages| [&mut pages.header, &mut pages.footer]);
        for story in [&mut template.header, &mut template.body, &mut template.footer].into_iter().chain(others) {
            fill_empty_cells(story);
        }
        Ok(template)
    }

    /// Everything that keeps the template from being used.
    pub fn mistakes(&self) -> Vec<Problem> {
        Check::run(self)
    }

    /// The separate texts of the document, and where they are in it.
    pub fn stories(&self) -> Vec<(&'static str, &[Block])> {
        let mut stories = vec![("header", &*self.header), ("body", &*self.body), ("footer", &*self.footer)];
        if let Some(first) = &self.first_page {
            stories.extend([("firstPage.header", &*first.header), ("firstPage.footer", &*first.footer)]);
        }
        if let Some(even) = &self.even_pages {
            stories.extend([("evenPages.header", &*even.header), ("evenPages.footer", &*even.footer)]);
        }
        stories
    }

    /// Whether tabs lead to places on the line.
    pub fn has_tabs(&self) -> bool {
        self.version >= FIRST_WITH_TABS
    }

    /// How text looks that doesn't belong to a paragraph.
    pub fn usual_style(&self) -> Option<&Style> {
        self.styles.get("normal").or_else(|| self.styles.values().next())
    }

    /// The names of all images in the document and in the sample data.
    pub fn images_used(&self) -> BTreeSet<&str> {
        let mut used = BTreeSet::new();
        for (_, blocks) in self.stories() {
            used.extend(with_objects(blocks).filter_map(|block| match block {
                Block::Image(image, _) => image.source.as_deref(),
                _ => None,
            }));
            each_paragraph(blocks, &mut |p| {
                used.extend(p.content.iter().filter_map(|run| run.image.as_ref()?.source.as_deref()));
            });
        }
        sample_images(&self.inputs, &|name| self.sample_value(name), &mut used);
        used
    }

    /// A value of the sample data.
    pub fn sample_value(&self, name: &str) -> Option<&Value> {
        let mut parts = name.split('.');
        let first = self.sample.get(parts.next()?)?;
        parts.try_fold(first, |value, part| value.get(part))
    }

    /// All pages of existing PDFs.
    pub fn pdf_pages(&self) -> impl Iterator<Item = &PdfPage> {
        flat(&self.body).into_iter().filter_map(Block::pdf_page)
    }

    /// Every font family the document uses, with bold and italic, in the order of first use. Fallback fonts come last.
    pub fn fonts_used(&self) -> Vec<(String, bool, bool)> {
        let mut used = Vec::new();
        let mut add = |font: &str, bold: bool, italic: bool| {
            let entry = (font.to_string(), bold, italic);
            if !used.contains(&entry) {
                used.push(entry);
            }
        };
        for (_, blocks) in self.stories() {
            if let Some(style) = self.usual_style() {
                for block in with_objects(blocks) {
                    match block {
                        Block::Barcode(barcode, _) if barcode.show_text => add(&style.font, style.bold, style.italic),
                        Block::FormField(field, look, _) if field.kind.has_text() => {
                            let font = look.font.as_deref().unwrap_or(&style.font);
                            add(font, look.bold.unwrap_or(style.bold), look.italic.unwrap_or(style.italic));
                        }
                        _ => {}
                    }
                }
            }
            each_paragraph(blocks, &mut |p| {
                let Some(style) = self.styles.get(&p.style) else { return };
                // On a page of an existing PDF, every piece of text says how it looks.
                if p.line_height.is_none() || p.content.is_empty() {
                    add(&style.font, style.bold, style.italic);
                }
                let is_untouched = p.is_untouched();
                for run in &p.content {
                    let font = run.font.as_deref().unwrap_or(&style.font);
                    let (bold, italic) = (run.bold.unwrap_or(style.bold), run.italic.unwrap_or(style.italic));
                    add(font, bold, italic);
                    if let Some(substitute) = self.font_substitutes.get(font).filter(|_| !is_untouched) {
                        add(substitute, bold, italic);
                    }
                }
            });
        }
        let mut looks: Vec<(bool, bool)> = Vec::new();
        for (_, bold, italic) in &used {
            if !looks.contains(&(*bold, *italic)) {
                looks.push((*bold, *italic));
            }
        }
        for font in &self.fallback_fonts {
            for (bold, italic) in &looks {
                let entry = (font.clone(), *bold, *italic);
                if !used.contains(&entry) {
                    used.push(entry);
                }
            }
        }
        used
    }

    /// The fonts that a template file has. Images from the data, such as charts, can have text even if the template has none
    /// itself, so the font of normal text is the first one then. Only files that were made before can lack it.
    pub fn fonts_to_keep(&self) -> Vec<(String, bool, bool)> {
        let style = self.usual_style().filter(|_| takes_images(&self.inputs));
        let mut fonts: Vec<_> = style.map(|style| (style.font.clone(), style.bold, style.italic)).into_iter().collect();
        for font in self.fonts_used() {
            if !fonts.contains(&font) {
                fonts.push(font);
            }
        }
        fonts
    }
}

fn takes_images(inputs: &[Input]) -> bool {
    inputs.iter().any(|input| input.kind == InputType::Image || takes_images(&input.fields))
}

/// Adds the names of the images in the sample data. Images in a list can be in any of its entries.
fn sample_images<'a>(inputs: &[Input], find: &dyn Fn(&str) -> Option<&'a Value>, used: &mut BTreeSet<&'a str>) {
    for input in inputs {
        let Some(value) = find(&input.name) else { continue };
        match input.kind {
            InputType::Image => used.extend(value.as_str().filter(|name| name.starts_with(IMAGES))),
            InputType::List => {
                for entry in value.as_array().into_iter().flatten() {
                    sample_images(&input.fields, &|name| data::lookup(entry, name), used);
                }
            }
            _ => {}
        }
    }
}

/// The blocks with the content of sections in their place.
fn flat(blocks: &[Block]) -> Vec<&Block> {
    let mut found = Vec::with_capacity(blocks.len());
    for block in blocks {
        match block {
            Block::Section(section) => found.append(&mut flat(&section.content)),
            other => found.push(other),
        }
    }
    found
}

/// The same, followed by everything that lies on top of pages from existing PDFs.
fn with_objects(blocks: &[Block]) -> impl Iterator<Item = &Block> {
    let blocks = flat(blocks);
    let pages: Vec<&PdfPage> = blocks.iter().filter_map(|block| block.pdf_page()).collect();
    blocks.into_iter().chain(pages.into_iter().flat_map(|page| &page.objects))
}

impl Block {
    pub fn pdf_page(&self) -> Option<&PdfPage> {
        match self {
            Block::PdfPage(page) => Some(page),
            _ => None,
        }
    }

    /// When it's shown. For a section, that's checked for each entry.
    pub fn when(&self) -> Option<&Condition> {
        match self {
            Block::Paragraph(Paragraph { when, .. }) | Block::Table(Table { when, .. }) => when,
            Block::PageBreak(PageBreak { when }) => when,
            Block::PdfPage(PdfPage { when, .. }) | Block::Section(Section { when, .. }) => when,
            object => &object.place()?.when,
        }
        .as_ref()
    }

    /// Where it is, if it's an image, a barcode, a shape or a field.
    pub fn place(&self) -> Option<&ObjectPlace> {
        match self {
            Block::Image(_, place) | Block::Barcode(_, place) | Block::Shape(_, place) => Some(place),
            Block::FormField(_, _, place) => Some(place),
            _ => None,
        }
    }
}

impl FormField {
    /// The option of a dropdown with this value or text.
    pub fn choice(&self, value: &str) -> Option<&Choice> {
        let value = data::one_line(value);
        let with = |of: fn(&Choice) -> &str| self.options.iter().find(|choice| of(choice).trim() == value.trim());
        with(|choice| &choice.value).or_else(|| with(|choice| &choice.text))
    }

    /// What's wrong with a value that isn't one of the options, as a sentence without the full stop.
    pub fn problem(&self, value: &str) -> Option<String> {
        let (name, length) = (&self.name, value.chars().count());
        if self.kind == FieldKind::Dropdown && !self.editable && !value.trim().is_empty() {
            return Some(format!("\"{value}\" isn't one of the options of the field {name}"));
        }
        let most = self.max_length.filter(|most| length > *most as usize)?;
        Some(format!("The text for the field {name} is {length} characters long, but it can only have {most}"))
    }

    /// What would have to be the same as in another field with the same name, but isn't. Radio buttons can be on or off
    /// one by one.
    fn difference(&self, other: &FormField) -> Option<&'static str> {
        let settings = [
            ("label", self.label == other.label),
            ("required", self.required == other.required),
            ("readOnly", self.read_only == other.read_only),
            ("value", self.value == other.value),
            ("multiline", self.multiline == other.multiline),
            ("maxLength", self.max_length == other.max_length),
            ("options", self.options == other.options),
            ("editable", self.editable == other.editable),
            ("checked", self.checked == other.checked || self.kind == FieldKind::Radio),
        ];
        settings.into_iter().find(|(_, is_same)| !is_same).map(|(setting, _)| setting)
    }
}

impl Paragraph {
    /// Whether all of it is taken from an existing PDF. The number of an entry in a list can always change.
    fn is_untouched(&self) -> bool {
        let Some(original) = self.original.as_ref().filter(|_| self.list.is_none()) else { return false };
        let length: usize = self.content.iter().map(Inline::length).sum();
        let mut end = 0;
        for line in &original.lines {
            if line.from != end || line.pieces.is_empty() || line.numbers.is_some() {
                return false;
            }
            end = line.to;
        }
        end == length
    }
}

impl Inline {
    /// The number of positions in it.
    pub fn length(&self) -> usize {
        self.text.as_ref().map_or(1, |text| text.encode_utf16().count())
    }
}

/// An empty cell is as high as an empty line, so it gets one.
pub fn fill_empty_cells(blocks: &mut [Block]) {
    for block in blocks {
        match block {
            Block::Table(table) => {
                let cells = table.rows.iter_mut().flat_map(|row| &mut row.cells);
                for cell in cells.filter(|cell| cell.content.is_empty()) {
                    cell.content.push(Block::Paragraph(Paragraph::default()));
                }
            }
            Block::PdfPage(page) => {
                page.frames.iter_mut().flatten().for_each(|frame| fill_empty_cells(&mut frame.content));
            }
            Block::Section(section) => fill_empty_cells(&mut section.content),
            _ => {}
        }
    }
}

fn each_paragraph<'a>(blocks: &'a [Block], f: &mut dyn FnMut(&'a Paragraph)) {
    for block in blocks {
        match block {
            Block::Paragraph(p) => f(p),
            Block::Table(t) => t.rows.iter().flat_map(|r| &r.cells).for_each(|c| each_paragraph(&c.content, f)),
            Block::Shape(shape, _) => each_paragraph(&shape.content, f),
            Block::PdfPage(page) => page.contents().for_each(|content| each_paragraph(content, f)),
            Block::Section(section) => each_paragraph(&section.content, f),
            Block::Image(..) | Block::Barcode(..) | Block::FormField(..) | Block::PageBreak(_) => {}
        }
    }
}

/// Finds what `serde` can't: names that point nowhere, tables with missing cells, impossible sizes.
struct Check<'a> {
    template: &'a Template,
    /// The full names of the lists that the current part of the document is repeated for.
    repeated: Vec<&'a str>,
    fields: Vec<FoundField<'a>>,
    problems: Vec<Problem>,
}

struct FoundField<'a> {
    field: &'a FormField,
    /// The lists that it's repeated for.
    lists: Vec<&'a str>,
    path: String,
}

impl<'a> Check<'a> {
    fn run(template: &'a Template) -> Vec<Problem> {
        let mut check = Check { template, repeated: Vec::new(), fields: Vec::new(), problems: Vec::new() };
        let valid_part = |part: &str| (1..=8).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_alphanumeric());
        if !template.language.split('-').all(valid_part) {
            check.add(
                "language",
                "bad-language",
                format!("\"{}\" isn't a language code like en or en-US", template.language),
            );
        }
        check.page();
        check.attachments();
        for (id, style) in &template.styles {
            let path = format!("styles.{id}");
            check.font_size(&path, style.size);
            check.spacing(&path, &[Some(style.line_spacing), Some(style.space_before), Some(style.space_after)]);
            check.indent(&path, style.indent);
        }
        check.names(&template.inputs, "");
        let Details { title, author, subject, keywords } = &template.details;
        for (name, words) in [("title", title), ("author", author), ("subject", subject), ("keywords", keywords)] {
            check.words(words, &format!("details.{name}"));
        }
        for (story, blocks) in template.stories() {
            let has_page_numbers = story != "body";
            check.blocks(blocks, story, Place { inside: None, has_page_numbers, is_pdf: false });
        }
        check.same_fields();
        check.problems
    }

    fn add(&mut self, path: impl Into<String>, code: &'static str, message: String) {
        self.problems.push(Problem::new(path, code, message));
    }

    fn page(&mut self) {
        let p = &self.template.page;
        let m = &p.margins;
        let sizes = [p.width, p.height, m.top, m.right, m.bottom, m.left, p.header_distance, p.footer_distance];
        if sizes.iter().any(|v| !(0.0..=MAX_PAGE).contains(v)) {
            self.add("page", "bad-size", format!("Page sizes and margins must be between 0 and {MAX_PAGE} points"));
        } else if p.text_width() < MIN_TEXT_AREA || p.text_height() < MIN_TEXT_AREA {
            self.add("page", "bad-size", "The margins leave no room for text".into());
        }
        let PageNumbering { format, start } = self.template.page_numbers;
        if start > MAX_NUMBER {
            let message = format!("Page numbers can't start at more than {MAX_NUMBER}");
            self.add("pageNumbers.start", "bad-page-numbers", message);
        } else if start == 0 && format != Numerals::Digits {
            let message = "There is no 0 in letters and Roman numerals, so such page numbers can't start there";
            self.add("pageNumbers.start", "bad-page-numbers", message.into());
        }
    }

    fn attachments(&mut self) {
        let mut names = BTreeSet::new();
        for (i, attachment) in self.template.attachments.iter().enumerate() {
            let (path, name) = (format!("attachments[{i}]"), attachment.name());
            if !attachment.file.starts_with(ATTACHMENTS) {
                let message = format!("The name of a file must start with \"{ATTACHMENTS}\"");
                self.add(&path, "bad-attachment", message);
            }
            if let Some(problem) = attachments::problem(name, attachment.kind.as_deref()) {
                self.add(&path, "bad-attachment", problem);
            } else if !names.insert(name) {
                self.add(&path, "bad-attachment", format!("There are two attachments called {name}"));
            }
        }
    }

    fn font_size(&mut self, path: &str, size: f32) {
        if !(1.0..=MAX_FONT_SIZE).contains(&size) {
            self.add(path, "bad-size", format!("Font sizes must be between 1 and {MAX_FONT_SIZE} points"));
        }
    }

    /// Line spacing, then the space before and after.
    fn spacing(&mut self, path: &str, values: &[Option<f32>; 3]) {
        let is_impossible = |v: &f32| !(0.0..=MAX_PAGE).contains(v);
        if values.iter().flatten().any(is_impossible) || values[0].is_some_and(|line| line <= 0.0) {
            let message = "Line spacing must be more than 0, and the space above and below can't be negative";
            self.add(path, "bad-size", message.into());
        }
    }

    fn indent(&mut self, path: &str, indent: Indent) {
        let Indent { start, end, first_line } = indent;
        if [start, end, first_line.abs()].iter().any(|v| !(0.0..=MAX_PAGE).contains(v)) {
            let message = format!("Indents must be between 0 and {MAX_PAGE} points. Only the first line can stand out");
            self.add(path, "bad-size", message);
        }
    }

    /// The size of an image, barcode, shape or field. Only lines can have no height or no width.
    fn object_size(&mut self, path: &str, [width, height]: [f32; 2], is_line: bool) {
        let is_possible = |v: f32| (0.0..=MAX_PAGE).contains(&v) && (v > 0.0 || is_line);
        if !is_possible(width) || !is_possible(height) || width + height <= 0.0 {
            let message = format!("Images, barcodes, shapes and fields must be between 0 and {MAX_PAGE} points large");
            self.add(path, "bad-size", message);
        }
    }

    fn object_place(&mut self, path: &str, &ObjectPlace { ref placement, space_after, .. }: &ObjectPlace) {
        let mut distances = placement.iter().flat_map(|p| [p.x, p.y]).chain([space_after]);
        if distances.any(|v| !(-MAX_PAGE..=MAX_PAGE).contains(&v)) || space_after < 0.0 {
            self.add(path, "bad-size", "An image, barcode, shape or field is at an impossible place".into());
        }
    }

    fn list_item(&mut self, path: &str, item: &ListItem) {
        if item.level >= LIST_LEVELS {
            self.add(path, "bad-list", format!("Lists can only be {LIST_LEVELS} levels deep"));
        }
        let Some(label) = &item.label else { return };
        let is_fine = match item.kind {
            ListKind::Bullet => (1..=3).contains(&label.chars().count()) && !label.contains(char::is_whitespace),
            ListKind::Number => is_number_label(label),
            ListKind::Plain => false,
        };
        if !is_fine {
            self.add(path, "bad-list", format!("\"{label}\" can't be the label of a list"));
        }
    }

    fn names(&mut self, inputs: &[Input], list: &str) {
        for (i, input) in inputs.iter().enumerate() {
            let path = if list.is_empty() { input.name.clone() } else { format!("{list}.{}", input.name) };
            self.name("an input", &input.name, &path);
            for other in &inputs[..i] {
                if other.name == input.name {
                    self.add(&path, "bad-name", format!("There are two inputs called {path}"));
                } else if is_inside(&other.name, &input.name) || is_inside(&input.name, &other.name) {
                    let message = format!(
                        "The names {} and {} can't both be used, because one is inside the other",
                        other.name, input.name
                    );
                    self.add(&path, "bad-name", message);
                }
            }
            if input.kind == InputType::List {
                self.names(&input.fields, &path);
            } else if !input.fields.is_empty() {
                self.add(&path, "unsupported", format!("{path} has fields, but only lists can have them"));
            }
        }
    }

    fn name(&mut self, what: &str, name: &str, path: &str) {
        if !valid_name(name) {
            let rule = "Names use letters, digits, - and _, with dots to group them";
            self.add(path, "bad-name", format!("\"{name}\" can't be the name of {what}. {rule}"));
        }
    }

    /// Checks something that repeats for a list. `inside` checks what is in it, where the fields of the list can be used.
    fn repeat(&mut self, what: &str, list: &'a str, path: &str, inside: impl FnOnce(&mut Self)) {
        let before = self.repeated.len();
        match find_input(&self.template.inputs, list).filter(|found| found.input.kind == InputType::List) {
            Some(_) if self.repeated.contains(&list) => {
                let message = format!("{what} repeats for {list} inside of something that already repeats for it");
                self.add(path, "misplaced-variable", message);
            }
            Some(found) => {
                // For the entries of all orders, for example, it's also known which order each belongs to.
                for name in found.lists.into_iter().chain([list]) {
                    if !self.repeated.contains(&name) {
                        self.repeated.push(name);
                    }
                }
            }
            None => {
                let message = format!("{what} repeats for {list}, which isn't a list in the inputs");
                self.add(path, "unknown-input", message);
            }
        }
        inside(self);
        self.repeated.truncate(before);
    }

    /// Finds an input that is used somewhere. If that isn't possible there, this says so.
    fn input(&mut self, user: &str, name: &str, path: &str) -> Option<InputType> {
        let Some(found) = find_input(&self.template.inputs, name) else {
            self.add(path, "unknown-input", format!("{user} uses {name}, which isn't in the list of inputs"));
            return None;
        };
        if let Some(list) = found.lists.last().filter(|list| !self.repeated.contains(list)) {
            let message = format!("{name} only works in a table row or section that repeats for {list}");
            self.add(path, "misplaced-variable", message);
        }
        Some(found.input.kind)
    }

    fn condition(&mut self, when: Option<&Condition>, path: &str) {
        let Some(condition) = when else { return };
        if condition.tests().is_empty() {
            self.add(path, "bad-condition", "A condition needs at least one comparison".into());
        }
        for test in condition.tests() {
            let problem = self.input("A condition", &test.input, path).and_then(|kind| test.problem(kind));
            if let Some(problem) = problem {
                self.add(path, "bad-condition", problem);
            }
        }
    }

    fn blocks(&mut self, blocks: &'a [Block], path: &str, place: Place) {
        for (i, block) in blocks.iter().enumerate() {
            let path = format!("{path}[{i}]");
            if !matches!(block, Block::Section(_)) {
                self.condition(block.when(), &path);
            }
            if place.is_pdf && place.inside.is_none() && !matches!(block, Block::Paragraph(_) | Block::Table(_)) {
                let message = "The frames of a page from an existing PDF can only have paragraphs and tables in them";
                self.add(path, "unsupported", message.into());
                continue;
            }
            match (block, place.inside) {
                (Block::Paragraph(p), _) => self.paragraph(p, &path, place),
                (Block::Table(_), Some(container)) => {
                    self.add(path, "unsupported", format!("Tables inside {container} aren't supported yet"));
                }
                (Block::Table(t), None) => self.table(t, &path, place),
                (Block::Image(..) | Block::Barcode(..) | Block::Shape(..) | Block::FormField(..), Some(container)) => {
                    let message = format!(
                        "Inside {container}, only images, barcodes and fields that are part of the text are supported yet"
                    );
                    self.add(path, "unsupported", message);
                }
                (Block::Image(image, at), None) => {
                    self.image(image, &path);
                    self.object_place(&path, at);
                }
                (Block::Barcode(barcode, at), None) => {
                    self.barcode(barcode, &path);
                    self.object_place(&path, at);
                }
                (Block::Shape(shape, at), None) => {
                    self.shape(shape, &path, place);
                    self.object_place(&path, at);
                }
                (Block::FormField(field, look, at), None) => {
                    self.form_field(field, &path, place);
                    if let Some(size) = look.size {
                        self.font_size(&path, size);
                    }
                    self.object_place(&path, at);
                }
                (Block::PageBreak(_), None) if !place.has_page_numbers => {}
                (Block::PdfPage(page), None) if !place.has_page_numbers => self.pdf_page(page, &path, place),
                (Block::PdfPage(_), _) => {
                    let message = "Pages of an existing PDF only work between the paragraphs of the page itself";
                    self.add(path, "unsupported", message.into());
                }
                (Block::PageBreak(_), _) => {
                    self.add(
                        path,
                        "unsupported",
                        "Page breaks only work between the paragraphs of the page itself".into(),
                    );
                }
                (Block::Section(section), None) => {
                    self.repeat("A section", &section.repeat, &path, |check| {
                        check.condition(section.when.as_ref(), &path);
                        check.blocks(&section.content, &format!("{path}.content"), place);
                    });
                }
                (Block::Section(_), Some(container)) => {
                    let message = format!("Sections that repeat aren't supported inside {container} yet");
                    self.add(path, "unsupported", message);
                }
            }
        }
    }

    fn pdf_page(&mut self, page: &'a PdfPage, path: &str, place: Place) {
        let PdfPage { width, height, .. } = *page;
        let (top, bottom) = (page.top.unwrap_or(0.0), page.bottom.unwrap_or(height));
        let is_possible = |size: f32| size > 0.0 && size <= MAX_PAGE;
        if !is_possible(width) || !is_possible(height) || top < 0.0 || bottom > height || bottom - top < 1.0 {
            self.add(path, "bad-size", "A page of an existing PDF has an impossible size".into());
        }
        let frames = page.frames.iter().flatten();
        let boxes = frames.clone().map(|frame| [frame.x, frame.y, frame.width, frame.height]);
        let boxes = boxes.chain(page.shapes.iter().map(|shape| [shape.x, shape.y, shape.width, shape.height]));
        if boxes.into_iter().any(|sizes| !sizes.into_iter().all(is_near) || sizes[2] < 0.0 || sizes[3] < 0.0) {
            self.add(path, "bad-size", "Something on a page of an existing PDF has an impossible size".into());
        }
        for (i, shape) in page.shapes.iter().enumerate() {
            if let Some(link) = shape.link.as_ref().filter(|link| page_link(link).is_none()) {
                self.link(link, &format!("{path}.shapes[{i}]"));
            }
        }
        for (i, frame) in frames.enumerate() {
            let place = Place { is_pdf: true, has_page_numbers: frame.repeat, ..place };
            self.blocks(&frame.content, &format!("{path}.frames[{i}].content"), place);
        }
        for (i, object) in page.objects.iter().enumerate() {
            if object.place().is_none_or(|place| place.placement.is_none()) {
                let message =
                    "On a page of an existing PDF, there can only be images, barcodes, shapes and fields with a place";
                self.add(format!("{path}.objects[{i}]"), "unsupported", message.into());
            }
        }
        self.blocks(&page.objects, &format!("{path}.objects"), place);
    }

    fn shape(&mut self, shape: &'a Shape, path: &str, place: Place) {
        self.object_size(path, [shape.width, shape.height], !shape.shape.has_inside());
        let sizes = [shape.padding.x, shape.padding.y, shape.border.map_or(0.0, |border| border.width)];
        if sizes.iter().any(|v| !(0.0..=MAX_PAGE).contains(v)) {
            self.add(path, "bad-size", "The border or padding of a shape has an impossible size".into());
        }
        if !shape.shape.has_inside() && !shape.content.is_empty() {
            self.add(path, "bad-content", "Lines and arrows can't have text inside".into());
        }
        self.words(&shape.alt, &format!("{path}.alt"));
        let place = Place { inside: Some("text boxes"), is_pdf: false, ..place };
        self.blocks(&shape.content, &format!("{path}.content"), place);
    }

    fn image(&mut self, image: &'a Image, path: &str) {
        self.object_size(path, [image.width, image.height], false);
        match (&image.source, &image.variable) {
            (Some(_), None) => {}
            (None, Some(name)) => {
                if let Some(kind) = self.input("An image", name, path).filter(|kind| *kind != InputType::Image) {
                    let message = format!("{name} can't be used as an image, because it's {}", kind.name());
                    self.add(path, "wrong-type", message);
                }
            }
            _ => self.add(path, "bad-content", "An image needs either \"source\" or \"variable\"".into()),
        }
        self.words(&image.alt, &format!("{path}.alt"));
    }

    fn barcode(&mut self, barcode: &'a Barcode, path: &str) {
        self.object_size(path, [barcode.width, barcode.height], false);
        self.words(&barcode.content, &format!("{path}.content"));
        self.words(&barcode.alt, &format!("{path}.alt"));
        // Without any content, nothing is drawn.
        let text = barcode.content.plain().filter(|text| !text.is_empty());
        if let Some(problem) = text.and_then(|text| barcode.kind.problem(&text)) {
            self.add(path, "bad-barcode", problem);
        }
    }

    fn words(&mut self, words: &'a Words, path: &str) {
        for (i, part) in words.0.iter().enumerate() {
            let path = format!("{path}[{i}]");
            match (&part.text, &part.variable) {
                (Some(_), None) if part.format.is_none() => {}
                (Some(_), None) => self.add(&path, "bad-content", "Only a variable can have a \"format\"".into()),
                (None, Some(name)) => self.variable(name, part.format.as_ref(), &path),
                _ => {
                    let message = "Each piece needs either \"text\" or \"variable\"";
                    self.add(&path, "bad-content", message.into());
                }
            }
        }
    }

    fn form_field(&mut self, field: &'a FormField, path: &str, place: Place) {
        let kind = field.kind;
        if place.has_page_numbers {
            let message =
                "Fields don't work in headers, in footers and in what repeats on the pages of a PDF, only on one page";
            self.add(path, "unsupported", message.into());
        }
        self.name("a field", &field.name, path);
        self.object_size(path, [field.width, field.height], false);
        if field.border.is_some_and(|border| !(0.0..=MAX_PAGE).contains(&border.width)) {
            self.add(path, "bad-size", "The border of a field has an impossible width".into());
        }
        let settings = [
            ("value", !field.value.0.is_empty(), kind.has_text()),
            ("textAlign", field.text_align != Align::Start, kind.has_text()),
            ("multiline", field.multiline, kind == FieldKind::Text),
            ("maxLength", field.max_length.is_some(), kind == FieldKind::Text),
            ("checked", field.checked != Checked::default(), kind.has_state()),
            ("option", field.option.is_some(), kind == FieldKind::Radio),
            ("options", !field.options.is_empty(), kind == FieldKind::Dropdown),
            ("editable", field.editable, kind == FieldKind::Dropdown),
            ("readOnly", field.read_only, kind != FieldKind::Signature),
        ];
        for (setting, _, _) in settings.into_iter().filter(|(_, is_there, fits)| *is_there && !fits) {
            self.add(path, "bad-field", format!("\"{setting}\" doesn't work for {}", kind.name()));
        }
        if field.text_align == Align::Justify {
            self.add(path, "bad-field", "The text in a field can't be justified".into());
        }
        if field.max_length == Some(0) {
            self.add(path, "bad-field", "\"maxLength\" must be at least 1".into());
        }
        if kind == FieldKind::Radio && field.option.as_ref().is_none_or(|option| option.trim().is_empty()) {
            self.add(path, "bad-field", "A radio button needs an \"option\", which says what it stands for".into());
        }
        if kind == FieldKind::Dropdown && field.options.is_empty() {
            self.add(path, "bad-field", "A dropdown needs at least one of \"options\"".into());
        }
        let mut values = BTreeSet::new();
        for choice in field.options.iter().filter(|choice| !values.insert(&choice.value)) {
            self.add(path, "bad-field", format!("A dropdown has the option \"{}\" twice", choice.value));
        }
        self.words(&field.label, &format!("{path}.label"));
        self.words(&field.value, &format!("{path}.value"));
        let value = field.value.plain().filter(|value| kind.has_text() && field.choice(value).is_none());
        if let Some(problem) = value.and_then(|value| field.problem(&value)) {
            self.add(path, "bad-value", problem);
        }
        if let Checked::When(condition) = &field.checked {
            self.condition(Some(condition), &format!("{path}.checked"));
        }
        self.fields.push(FoundField { field, lists: self.repeated.clone(), path: path.into() });
    }

    /// Fields with the same name are one field, so what it is and what it holds has to be the same everywhere.
    fn same_fields(&mut self) {
        let fields = std::mem::take(&mut self.fields);
        let mut known: BTreeMap<&str, &FoundField> = BTreeMap::new();
        for found in &fields {
            known.entry(&found.field.name).or_insert(found);
        }
        let mut options = BTreeSet::new();
        for found in &fields {
            let (field, name) = (found.field, &*found.field.name);
            let first = known[name];
            let is_first = std::ptr::eq(first, found);
            let group = name.match_indices('.').map(|(end, _)| &name[..end]).find(|group| known.contains_key(group));
            if let Some(group) = group.filter(|_| is_first) {
                let message =
                    format!("There can't be fields called {group} and {name}, because one is inside the other");
                self.add(&found.path, "bad-name", message);
            }
            if field.kind == FieldKind::Radio && !options.insert((name, &field.option)) {
                let option = field.option.as_deref().unwrap_or_default();
                let message = format!("Two radio buttons called {name} stand for the same option, \"{option}\"");
                self.add(&found.path, "bad-field", message);
            }
            if is_first {
                continue;
            }
            let (kind, other) = (field.kind, first.field.kind);
            let message = if kind != other {
                format!("Two fields are called {name}, but one is {} and the other is {}", other.name(), kind.name())
            } else if kind == FieldKind::Signature {
                format!("Two signature boxes are called {name}, but each one needs a name of its own")
            } else if found.lists != first.lists {
                format!(
                    "Fields called {name} are one field, so all of them have to repeat for the same list or for none"
                )
            } else if let Some(setting) = field.difference(first.field) {
                format!("Fields called {name} are one field, so \"{setting}\" has to be the same in all of them")
            } else {
                continue;
            };
            self.add(&found.path, "bad-field", message);
        }
    }

    fn paragraph(&mut self, p: &'a Paragraph, path: &str, place: Place) {
        if !self.template.styles.contains_key(&p.style) {
            self.add(path, "unknown-style", format!("There is no style called \"{}\"", p.style));
        }
        // Text in an existing PDF can be closer together than its lines are high.
        let space = |space: f32| if place.is_pdf { space.abs() } else { space };
        let spaces = [p.space_before.map(space), p.space_after.map(space)];
        self.spacing(path, &[p.line_spacing.or(p.line_height), spaces[0], spaces[1]]);
        self.indent(path, p.indent.unwrap_or_default());
        if !place.is_pdf && (p.line_height.is_some() || p.original.is_some()) {
            let message = "\"lineHeight\" and \"original\" only work on pages of an existing PDF";
            self.add(path, "unsupported", message.into());
        }
        if let Some(original) = &p.original {
            self.original(original, p, path);
        }
        if let Some(item) = &p.list {
            self.list_item(path, item);
        }
        for (i, run) in p.content.iter().enumerate() {
            let path = format!("{path}.content[{i}]");
            let kinds = [run.text.is_some(), run.variable.is_some(), run.field.is_some(), run.image.is_some()];
            let kinds = kinds.into_iter().chain([run.barcode.is_some(), run.form_field.is_some()]);
            if kinds.filter(|is_there| *is_there).count() != 1 {
                let kinds = "\"text\", \"variable\", \"field\", \"image\", \"barcode\" or \"formField\"";
                self.add(&path, "bad-content", format!("Each piece of text needs exactly one of {kinds}"));
            }
            if let Some(image) = &run.image {
                self.image(image, &path);
            }
            if let Some(barcode) = &run.barcode {
                self.barcode(barcode, &path);
            }
            if let Some(field) = &run.form_field {
                self.form_field(field, &path, place);
            }
            if let Some(size) = run.size {
                self.font_size(&path, size);
            }
            if let Some(name) = &run.variable {
                self.variable(name, run.format.as_ref(), &path);
            } else if run.format.is_some() {
                self.add(&path, "bad-content", "Only a variable can have a \"format\"".into());
            }
            self.condition(run.when.as_ref(), &path);
            if let Some(link) = run.link.as_ref().filter(|link| !place.is_pdf || page_link(link).is_none()) {
                self.link(link, &path);
            }
            match run.field {
                Some(Field::PageNumber | Field::PageCount) if !place.has_page_numbers => {
                    let message =
                        "Page numbers only work in the header and footer, and in what repeats on the pages of a PDF";
                    self.add(&path, "unsupported", message.into());
                }
                Some(Field::EntryNumber) if self.repeated.is_empty() => {
                    let message = "The number of an entry only works in a table row or section that repeats for a list";
                    self.add(&path, "misplaced-variable", message.into());
                }
                _ => {}
            }
        }
    }

    fn link(&mut self, link: &str, path: &str) {
        if !["https://", "http://", "mailto:", "tel:"].iter().any(|start| link.starts_with(start)) {
            let message =
                format!("\"{link}\" isn't a web address. Links start with https://, http://, mailto: or tel:");
            self.add(path, "bad-link", message);
        }
    }

    /// The lines have to follow each other. They only cover text that is always there, and page numbers if they say which.
    fn original(&mut self, original: &Original, p: &Paragraph, path: &str) {
        let mut runs: Vec<&Inline> = Vec::new();
        for run in &p.content {
            runs.resize(runs.len() + run.length(), run);
        }
        let mut end = 0;
        let mut fits = is_near(original.y) && is_near(original.height);
        for line in &original.lines {
            let covered = runs.get(line.from..line.to).filter(|_| line.from >= end && line.from < line.to);
            let is_known = |run: &&Inline| match run.field {
                Some(field) => field != Field::EntryNumber && line.numbers.is_some() && run.when.is_none(),
                None => run.text.is_some() && run.when.is_none(),
            };
            fits &= [line.x, line.y, line.width].into_iter().all(is_near) && line.width >= 0.0;
            fits &= covered.is_some_and(|runs| runs.iter().all(is_known));
            end = line.to;
        }
        if !fits {
            self.add(path, "bad-original", "The lines of a paragraph from an existing PDF don't fit its text".into());
        }
    }

    fn variable(&mut self, name: &str, format: Option<&Format>, path: &str) {
        let Some(kind) = self.input("The text", name, path) else { return };
        let message = match (kind, format) {
            (InputType::List, _) => {
                format!("{name} is a list. Use its fields in a table row or section that repeats for {name}")
            }
            (InputType::Image, _) => format!("{name} is an image, so it can't be printed as text"),
            (_, Some(format)) if format.kind() != kind => {
                format!("The format of {name} is one for {}, but it's {}", format.kind().name(), kind.name())
            }
            _ => match format.and_then(Format::problem) {
                Some(problem) => return self.add(path, "bad-format", problem),
                None => return,
            },
        };
        self.add(path, "wrong-type", message);
    }

    fn table(&mut self, t: &'a Table, path: &str, place: Place) {
        let sizes = [t.cell_padding.x, t.cell_padding.y, t.space_after, t.border_width];
        let mut sizes = sizes.into_iter().chain(t.rows.iter().map(|row| row.height));
        if t.columns.is_empty()
            || t.columns.iter().any(|w| !(*w > 0.0 && *w <= 1e6))
            || sizes.any(|v| !(0.0..=MAX_PAGE).contains(&v))
            || !(t.width > 0.0 && t.width <= 1.0)
        {
            self.add(
                path,
                "bad-size",
                "A table needs at least one column, and its sizes must be positive numbers".into(),
            );
        }
        if t.header_rows > t.rows.len() {
            self.add(path, "bad-table", "A table has fewer rows than heading rows".into());
        }
        if t.header_columns > t.columns.len() {
            self.add(path, "bad-table", "A table has fewer columns than heading columns".into());
        }
        let has_original = |row: &Row| row.original.is_some() || row.alternate.is_some();
        if !place.is_pdf && (t.original.is_some() || t.rows.iter().any(has_original)) {
            self.add(path, "unsupported", "\"original\" only works on pages of an existing PDF".into());
        }
        let mut grid = Grid::new(t.columns.len());
        for (r, row) in t.rows.iter().enumerate() {
            let path = format!("{path}.rows[{r}]");
            if r == t.header_rows && !grid.is_even() {
                self.add(&path, "bad-table", "A cell of the heading can't reach below it".into());
            } else if !grid.is_even() && !t.rows[r - 1].stays_with(row) {
                let message = "A cell can only reach into rows that repeat and are shown together with its own";
                self.add(&path, "bad-table", message.into());
            }
            let (_, fits) = grid.row(row.cells.iter().map(|cell| (cell.colspan, cell.rowspan)));
            if !fits {
                let message = format!(
                    "A table row has the wrong number of cells: {} for {} columns",
                    row.cells.iter().map(|cell| cell.colspan).sum::<usize>(),
                    t.columns.len()
                );
                self.add(&path, "bad-table", message);
            }
            match &row.repeat {
                Some(list) => {
                    if r < t.header_rows {
                        self.add(&path, "bad-table", "A heading row can't repeat for a list".into());
                    }
                    self.repeat("A table row", list, &path, |check| check.row(row, &path, place));
                }
                None => self.row(row, &path, place),
            }
        }
        if !grid.is_even() {
            self.add(path, "bad-table", "A cell reaches below the end of the table".into());
        }
    }

    fn row(&mut self, row: &'a Row, path: &str, place: Place) {
        self.condition(row.when.as_ref(), path);
        for (c, cell) in row.cells.iter().enumerate() {
            let path = format!("{path}.cells[{c}]");
            let borders = [cell.borders.top, cell.borders.right, cell.borders.bottom, cell.borders.left];
            if borders.iter().flatten().any(|line| !(0.0..=MAX_PAGE).contains(&line.width)) {
                self.add(&path, "bad-size", "The border of a cell has an impossible width".into());
            }
            self.blocks(&cell.content, &format!("{path}.content"), Place { inside: Some("tables"), ..place });
        }
    }
}

impl Table {
    /// Whether it needs headings but has none. A single row or column needs none.
    pub fn lacks_headings(&self) -> bool {
        let can_be_large = self.rows.len() > 1 || self.rows.iter().any(|row| row.repeat.is_some());
        can_be_large && self.columns.len() > 1 && self.header_rows + self.header_columns == 0 && !self.layout
    }
}

impl Row {
    /// Whether both rows are always there the same number of times, one right after the other.
    fn stays_with(&self, other: &Row) -> bool {
        self.repeat == other.repeat && self.when == other.when
    }
}

#[derive(Clone, Copy)]
struct Place {
    /// What the text is in, if it isn't directly on the page.
    inside: Option<&'static str>,
    has_page_numbers: bool,
    /// Whether the text is from an existing PDF.
    is_pdf: bool,
}

/// Pictures and text of existing PDFs can reach out of the page, even by far.
fn is_near(place: f32) -> bool {
    (-10.0 * MAX_PAGE..=10.0 * MAX_PAGE).contains(&place)
}

/// The page that a link leads to within an existing PDF, counted from 0.
pub fn page_link(link: &str) -> Option<usize> {
    link.strip_prefix("#page=")?.parse::<usize>().ok()?.checked_sub(1)
}

/// Whether this is `1.1`, or a single `1`, `a`, `A`, `i` or `I`, with nothing but signs around it.
fn is_number_label(label: &str) -> bool {
    let numbers: Vec<char> = label.chars().filter(|c| c.is_alphanumeric()).collect();
    let is_known = matches!(numbers[..], ['1' | 'a' | 'A' | 'i' | 'I']) || label.starts_with("1.1");
    let is_short = numbers.len() <= 2 && label.chars().count() <= 6;
    is_known && is_short && !label.contains(|c: char| c.is_whitespace() || c.is_control())
}

/// `customer.name` is inside `customer`.
fn is_inside(name: &str, group: &str) -> bool {
    name.strip_prefix(group).is_some_and(|rest| rest.starts_with('.'))
}

fn valid_name(name: &str) -> bool {
    // Besides letters and digits, the second one knows `_` and the signs that many languages add to letters.
    let fits = |c: char| c.is_alphanumeric() || unicode_ident::is_xid_continue(c) || c == '-';
    name.split('.').all(|part| !part.is_empty() && part.chars().all(fits))
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use serde_json::json;

    /// A template with the given parts replaced or added.
    pub fn template(parts: Value) -> String {
        let mut t = json!({
            "format": "pdf-template", "version": 1, "title": "Test",
            "styles": {
                "normal": { "name": "Normal", "font": "Carlito", "size": 11, "color": "#111111", "lineSpacing": 1.08, "spaceAfter": 8 },
                "heading1": { "name": "Heading 1", "role": "heading1", "font": "Carlito", "size": 20, "color": "#111111", "lineSpacing": 1, "keepWithNext": true }
            },
            "body": []
        });
        for (key, value) in parts.as_object().unwrap() {
            t[key] = value.clone();
        }
        t.to_string()
    }

    fn messages(parts: Value) -> Vec<String> {
        match Template::parse(&template(parts)) {
            Ok(_) => vec![],
            Err(e) if e.problems.is_empty() => vec![e.message],
            Err(e) => e.problems.into_iter().map(|p| format!("{}: {}", p.path, p.message)).collect(),
        }
    }

    #[test]
    fn reads_a_full_template() {
        let t = Template::parse(&template(json!({
            "page": { "width": 612, "height": 792, "margins": { "top": 72, "right": 72, "bottom": 72, "left": 72.5 } },
            "inputs": [
                { "name": "customer.name", "type": "text", "required": true },
                { "name": "items", "type": "list", "fields": [{ "name": "price", "type": "number" }] }
            ],
            "body": [
                { "type": "paragraph", "align": "center", "content": [{ "text": "Dear " }, { "variable": "customer.name", "bold": true, "size": 12.5 }] },
                { "type": "table", "columns": [1, 2.5], "headerRows": 1, "borders": "grid", "rows": [
                    { "cells": [{ "background": "#1F3A5F", "content": [] }, {}] },
                    { "repeat": "items", "cells": [{ "content": [{ "type": "paragraph", "content": [{ "variable": "items.price" }] }] }, {}] }
                ] },
                { "type": "page-break" }
            ]
        }))).unwrap();
        assert_eq!(t.page.margins.left, 72.5);
        assert_eq!(t.body.len(), 3);
        let Block::Table(table) = &t.body[1] else { panic!() };
        assert_eq!(table.columns, [1.0, 2.5]);
        assert_eq!(table.rows[0].cells[0].background, Some(Color([0x1F, 0x3A, 0x5F])));
        assert_eq!(t.fonts_used(), [("Carlito".into(), false, false), ("Carlito".into(), true, false)]);
    }

    #[test]
    fn refuses_what_it_does_not_know() {
        assert_eq!(
            messages(json!({ "version": 7 })),
            ["This template uses format version 7, but this library only knows versions up to 6. Update the library."]
        );
        assert_eq!(messages(json!({ "format": "x" })), ["This isn't a template: \"format\" must be \"pdf-template\"."]);
        assert_eq!(
            messages(json!({ "body": [{ "type": "chart" }] })),
            ["The template can't be read: unknown block type \"chart\" at line 1 column 25."]
        );
        assert!(
            messages(json!({ "body": [{ "type": "paragraph", "rotation": 5 }] }))[0]
                .contains("unknown field `rotation`")
        );
        assert!(
            messages(json!({ "body": [{ "type": "paragraph", "content": [{ "text": "a", "color": "red" }] }] }))[0]
                .contains("\"red\" is not a colour like #1A56DB")
        );
    }

    #[test]
    fn reads_everything_that_came_with_version_2() {
        let t = Template::parse(&template(json!({
            "version": 2,
            "firstPage": { "header": [{ "type": "paragraph", "content": [{ "image": { "source": "images/a.png", "width": 20, "height": 10 } }] }] },
            "body": [
                { "type": "paragraph", "lineSpacing": 2, "indent": { "start": 20, "firstLine": -20 }, "list": { "type": "number", "level": 1, "label": "(a)", "start": 3 },
                  "content": [{ "text": "x", "strike": true, "highlight": "#FFFF00", "position": "superscript" }] },
                { "type": "image", "source": "images/b.png", "width": 20, "height": 10, "decorative": true, "placement": { "wrap": "square", "x": 1, "y": 2, "origin": "page" } },
                { "type": "shape", "shape": "ellipse", "width": 200, "height": 100, "border": { "color": "#000000", "width": 1 }, "content": [
                    { "type": "paragraph", "content": [{ "image": { "source": "images/a.png", "width": 20, "height": 10 } }] }
                ] },
                { "type": "table", "columns": [1, 1], "headerRows": 1, "borders": "grid", "rows": [
                    { "cells": [{ "colspan": 2, "borders": { "bottom": { "color": "#000000", "width": 2 } } }] },
                    { "cells": [{ "rowspan": 2, "verticalAlign": "middle" }, {}] },
                    { "cells": [{}] }
                ] }
            ]
        })))
        .unwrap();
        assert_eq!(t.images_used().into_iter().collect::<Vec<_>>(), ["images/a.png", "images/b.png"]);
        let Block::Paragraph(p) = &t.body[0] else { panic!() };
        assert_eq!((p.indent.unwrap().first_line, p.content[0].position), (-20.0, Some(Position::Superscript)));
        assert_eq!(p.list.as_ref().unwrap().start, Some(Start::At(3)));
        let Block::Table(table) = &t.body[3] else { panic!() };
        assert_eq!(table.rows[0].cells[0].borders.bottom.unwrap().width, 2.0);
        // The first page is different although it has no footer at all.
        assert_eq!(
            t.stories().iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["header", "body", "footer", "firstPage.header", "firstPage.footer"]
        );
    }

    #[test]
    fn explains_mistakes_in_barcodes() {
        let with = |block: Value, row: Value| {
            messages(json!({
                "version": 2,
                "inputs": [{ "name": "code", "type": "text" }, { "name": "items", "type": "list", "fields": [{ "name": "ean", "type": "text" }] }],
                "body": [block, { "type": "table", "columns": [1], "rows": [{ "repeat": "items", "cells": [{ "content": [
                    { "type": "paragraph", "content": [{ "barcode": row }] }
                ] }] }] }]
            }))
        };
        let barcode =
            |kind: &str, content: Value| json!({ "kind": kind, "content": content, "width": 90, "height": 40 });
        let block = |kind: &str, content: Value| {
            let mut block = barcode(kind, content);
            block["type"] = json!("barcode");
            block
        };
        let of_items = json!([{ "variable": "items.ean" }]);
        let fine = barcode("ean-13", of_items.clone());
        assert!(
            with(block("qr", json!([{ "text": "https://a.example/" }, { "variable": "code" }])), fine.clone())
                .is_empty()
        );
        assert!(with(block("ean-8", json!([])), fine.clone()).is_empty(), "nothing is drawn for it");
        assert_eq!(
            with(block("ean-13", json!([{ "text": "40063813339" }, { "text": "32" }])), fine.clone()),
            ["body[0]: The EAN-13 barcode has the wrong check digit: \"4006381333932\" should end with 1"]
        );
        assert_eq!(
            with(block("code-39", of_items), barcode("qr", json!([{}, { "variable": "name" }]))),
            [
                "body[0].content[0]: items.ean only works in a table row or section that repeats for items",
                "body[1].rows[0].cells[0].content[0].content[0].content[0]: Each piece needs either \"text\" or \"variable\"",
                "body[1].rows[0].cells[0].content[0].content[0].content[1]: The text uses name, which isn't in the list of inputs",
            ]
        );
        let mut flat = block("qr", json!([]));
        flat["height"] = json!(0);
        assert_eq!(
            with(flat, fine.clone()),
            ["body[0]: Images, barcodes, shapes and fields must be between 0 and 14400 points large"]
        );
        assert!(with(block("aztec", json!([])), fine)[0].contains("unknown variant `aztec`"));
        assert_eq!(
            messages(
                json!({ "body": [{ "type": "paragraph", "content": [{ "text": "a", "barcode": barcode("qr", json!([])) }] }] })
            ),
            [
                "body[0].content[0]: Each piece of text needs exactly one of \"text\", \"variable\", \"field\", \"image\", \"barcode\" or \"formField\""
            ]
        );
        let misplaced = json!({ "body": [{ "type": "shape", "shape": "rectangle", "width": 9, "height": 9, "spaceAfter": 5, "align": "center", "placement": { "wrap": "square", "x": 1, "y": 2, "origin": "page" }, "rotation": 1 }] });
        assert!(messages(misplaced)[0].contains("unknown field `rotation`"));
    }

    #[test]
    fn explains_mistakes_in_lists_objects_and_merged_cells() {
        let of = |body: Value| messages(json!({ "version": 2, "body": body }));
        let list = |list: Value| of(json!([{ "type": "paragraph", "list": list }]));
        assert_eq!(list(json!({ "type": "bullet", "level": 9 })), ["body[0]: Lists can only be 9 levels deep"]);
        assert_eq!(list(json!({ "type": "number", "label": "x" })), ["body[0]: \"x\" can't be the label of a list"]);
        assert_eq!(
            list(json!({ "type": "bullet", "label": "a b" })),
            ["body[0]: \"a b\" can't be the label of a list"]
        );
        assert!(list(json!({ "type": "number", "label": "1.1)" })).is_empty());
        assert_eq!(
            of(json!([{ "type": "paragraph", "indent": { "start": -5 } }, { "type": "paragraph", "lineSpacing": 0 }])),
            [
                "body[0]: Indents must be between 0 and 14400 points. Only the first line can stand out",
                "body[1]: Line spacing must be more than 0, and the space above and below can't be negative"
            ]
        );
        let shape = |parts: Value| {
            let mut shape = json!({ "type": "shape", "shape": "rectangle", "width": 10, "height": 10 });
            shape.as_object_mut().unwrap().extend(parts.as_object().unwrap().clone());
            of(json!([shape]))
        };
        let text = json!([{ "type": "paragraph" }]);
        assert_eq!(
            shape(json!({ "width": 0 })),
            ["body[0]: Images, barcodes, shapes and fields must be between 0 and 14400 points large"]
        );
        assert!(shape(json!({ "shape": "line", "width": 0 })).is_empty(), "a line from top to bottom");
        assert_eq!(
            shape(json!({ "shape": "line", "content": text })),
            ["body[0]: Lines and arrows can't have text inside"]
        );
        assert_eq!(
            shape(json!({ "padding": { "x": -1, "y": 0 } })),
            ["body[0]: The border or padding of a shape has an impossible size"]
        );
        assert_eq!(
            shape(
                json!({ "content": [{ "type": "table", "columns": [1], "rows": [] }, { "type": "image", "source": "images/a.png", "width": 1, "height": 1 }] })
            ),
            [
                "body[0].content[0]: Tables inside text boxes aren't supported yet",
                "body[0].content[1]: Inside text boxes, only images, barcodes and fields that are part of the text are supported yet"
            ]
        );
        assert_eq!(
            shape(json!({ "placement": { "wrap": "square", "x": 1e6, "y": 0, "origin": "text" } })),
            ["body[0]: An image, barcode, shape or field is at an impossible place"]
        );

        let table = |header_rows: usize, rows: Value| {
            messages(json!({
                "version": 2, "inputs": [{ "name": "items", "type": "list", "fields": [] }],
                "body": [{ "type": "table", "columns": [1, 1], "headerRows": header_rows, "rows": rows }]
            }))
        };
        let high = json!({ "rowspan": 2 });
        assert!(table(0, json!([{ "cells": [high, {}] }, { "cells": [{}] }])).is_empty());
        assert_eq!(table(0, json!([{ "cells": [high, {}] }])), ["body[0]: A cell reaches below the end of the table"]);
        assert_eq!(
            table(1, json!([{ "cells": [high, {}] }, { "cells": [{}] }])),
            ["body[0].rows[1]: A cell of the heading can't reach below it"]
        );
        assert_eq!(
            table(0, json!([{ "repeat": "items", "cells": [high, {}] }, { "cells": [{}] }])),
            ["body[0].rows[1]: A cell can only reach into rows that repeat and are shown together with its own"]
        );
        assert_eq!(
            table(0, json!([{ "cells": [high, {}] }, { "cells": [{}, {}] }])),
            ["body[0].rows[1]: A table row has the wrong number of cells: 2 for 2 columns"]
        );
        for (columns, colspan) in [(json!([1, 1]), 5), (json!([1, 1]), 0), (json!([]), 1)] {
            let table = json!({ "type": "table", "columns": columns, "rows": [{ "cells": [{ "colspan": colspan }] }] });
            assert!(!of(json!([table])).is_empty(), "{table}");
        }
    }

    /// Orders with items, a photo of each, and some values of every type.
    pub fn orders() -> Value {
        json!([
            { "name": "due", "type": "date" }, { "name": "paid", "type": "boolean" }, { "name": "logo", "type": "image" },
            { "name": "orders", "type": "list", "fields": [
                { "name": "number", "type": "text" },
                { "name": "items", "type": "list", "fields": [
                    { "name": "price", "type": "number" }, { "name": "photo", "type": "image" }
                ] }
            ] },
            { "name": "notes", "type": "list", "fields": [{ "name": "text", "type": "text" }] }
        ])
    }

    #[test]
    fn reads_everything_that_came_with_version_4() {
        let t = Template::parse(&template(json!({
            "version": 4,
            "inputs": orders(),
            "sample": { "logo": "images/logo.png", "orders": [
                { "items": [{ "photo": "images/a.png" }, { "photo": "data:image/png;base64,AAAA" }] }, { "items": [{ "photo": "images/b.png" }] }
            ] },
            "header": [{ "type": "image", "variable": "logo", "width": 20, "height": 10, "fit": "cover", "anchor": "top-left" }],
            "body": [
                { "type": "paragraph", "when": { "all": [{ "input": "paid", "is": "no" }] }, "content": [
                    { "variable": "due", "format": { "type": "date", "pattern": "d MMMM y" }, "when": { "any": [{ "input": "due", "is": "given" }] } }
                ] },
                { "type": "section", "repeat": "orders", "newPage": true, "when": { "all": [{ "input": "orders.number", "is": "not-equal-to", "value": "0" }] }, "content": [
                    { "type": "barcode", "kind": "qr", "width": 40, "height": 40, "when": { "all": [{ "input": "orders.items", "is": "given" }] },
                      "content": [{ "text": "Order " }, { "variable": "orders.number" }] },
                    { "type": "section", "repeat": "orders.items", "content": [
                        { "type": "paragraph", "content": [{ "field": "entry-number" }, { "variable": "orders.items.price", "format": { "type": "number", "decimals": 2 } }, { "variable": "orders.number" }] },
                        { "type": "image", "source": "images/c.png", "width": 5, "height": 5 }
                    ] },
                    { "type": "page-break", "when": { "all": [{ "input": "paid", "is": "yes" }] } }
                ] },
                { "type": "table", "columns": [1], "when": { "all": [{ "input": "orders", "is": "given" }] }, "rows": [
                    { "repeat": "orders", "when": { "all": [{ "input": "orders.items", "is": "given" }] }, "cells": [{ "rowspan": 2 }] },
                    { "repeat": "orders", "when": { "all": [{ "input": "orders.items", "is": "given" }] }, "cells": [] },
                    { "repeat": "orders.items", "cells": [{ "content": [{ "type": "paragraph", "content": [{ "variable": "orders.number" }, { "image": { "variable": "orders.items.photo", "width": 5, "height": 5 } }] }] }] }
                ] }
            ]
        })))
        .unwrap();
        let images: Vec<&str> = t.images_used().into_iter().collect();
        assert_eq!(images, ["images/a.png", "images/b.png", "images/c.png", "images/logo.png"]);
        let Block::Section(section) = &t.body[1] else { panic!() };
        assert!(section.new_page && section.when.is_some() && section.content.len() == 3);
        let found = find_input(&t.inputs, "orders.items.price").unwrap();
        assert_eq!((found.lists, found.name), (vec!["orders", "orders.items"], "price"));
        assert!(find_input(&t.inputs, "orders.items.weight").is_none() && find_input(&t.inputs, "order").is_none());
    }

    #[test]
    fn explains_mistakes_in_conditions_formats_and_sections() {
        let of = |body: Value| messages(json!({ "version": 4, "inputs": orders(), "body": body }));
        let when = |test: Value| of(json!([{ "type": "paragraph", "when": { "all": [test] } }]));
        assert_eq!(
            when(json!({ "input": "orders.number", "is": "given" })),
            ["body[0]: orders.number only works in a table row or section that repeats for orders"]
        );
        assert_eq!(
            when(json!({ "input": "date", "is": "given" })),
            ["body[0]: A condition uses date, which isn't in the list of inputs"]
        );
        assert_eq!(
            when(json!({ "input": "due", "is": "more-than", "value": "soon" })),
            ["body[0]: A condition compares due with \"soon\", which isn't a date"]
        );
        assert!(when(json!({ "input": "due", "is": "bigger" }))[0].contains("unknown variant `bigger`"));
        assert_eq!(
            of(json!([{ "type": "page-break", "when": { "any": [] } }])),
            ["body[0]: A condition needs at least one comparison"]
        );
        assert!(of(json!([{ "type": "page-break", "height": 5 }]))[0].contains("unknown field `height`"));

        let text = |piece: Value| of(json!([{ "type": "paragraph", "content": [piece] }]));
        for (piece, message) in [
            (
                json!({ "variable": "due", "format": { "type": "number" } }),
                "The format of due is one for a number, but it's a date",
            ),
            (
                json!({ "variable": "due", "format": { "type": "date", "pattern": "dd.mm.jj" } }),
                "The date format \"dd.mm.jj\" has jj in it, which means nothing. Text goes between two ' signs",
            ),
            (json!({ "text": "a", "format": { "type": "number" } }), "Only a variable can have a \"format\""),
            (json!({ "variable": "logo" }), "logo is an image, so it can't be printed as text"),
            (
                json!({ "image": { "variable": "due", "width": 5, "height": 5 } }),
                "due can't be used as an image, because it's a date",
            ),
            (json!({ "image": { "width": 5, "height": 5 } }), "An image needs either \"source\" or \"variable\""),
            (
                json!({ "field": "entry-number" }),
                "The number of an entry only works in a table row or section that repeats for a list",
            ),
        ] {
            assert_eq!(text(piece), [format!("body[0].content[0]: {message}")]);
        }

        let section = |list: &str, content: Value| json!({ "type": "section", "repeat": list, "content": content });
        let number = json!({ "type": "paragraph", "content": [{ "variable": "orders.number" }] });
        assert!(of(json!([section("orders", json!([section("notes", json!([number]))]))])).is_empty());
        assert_eq!(
            of(json!([
                section("orders.items", json!([number, section("orders", json!([]))])),
                section("due", json!([]))
            ])),
            [
                "body[0].content[1]: A section repeats for orders inside of something that already repeats for it",
                "body[1]: A section repeats for due, which isn't a list in the inputs",
            ]
        );
        assert_eq!(
            of(
                json!([{ "type": "shape", "shape": "rectangle", "width": 9, "height": 9, "content": [section("notes", json!([]))] }])
            ),
            ["body[0].content[0]: Sections that repeat aren't supported inside text boxes yet"]
        );
        let page_break = json!({ "type": "page-break" });
        assert_eq!(
            messages(json!({ "inputs": orders(), "footer": [section("notes", json!([page_break]))] })),
            ["footer[0].content[0]: Page breaks only work between the paragraphs of the page itself"]
        );
        let hidden = json!({ "all": [{ "input": "paid", "is": "yes" }] });
        let rows = json!([{ "cells": [{ "rowspan": 2 }] }, { "when": hidden, "cells": [] }]);
        assert_eq!(
            of(json!([{ "type": "table", "columns": [1], "rows": rows }])),
            ["body[0].rows[1]: A cell can only reach into rows that repeat and are shown together with its own"]
        );
    }

    #[test]
    fn reads_everything_that_came_with_version_5() {
        let border = json!({ "color": "#808080", "width": 1 });
        let t = Template::parse(&template(json!({
            "version": 5,
            "inputs": orders(),
            "body": [
                { "type": "image", "source": "images/a.png", "width": 20, "height": 10, "alt": [{ "text": "Order " }, { "variable": "due", "format": { "type": "date", "pattern": "y" } }] },
                { "type": "form-field", "kind": "text", "name": "customer.note", "label": "Note", "width": 200, "height": 60, "border": border, "multiline": true, "maxLength": 500,
                  "value": "a", "font": "Caladea", "size": 9, "italic": true, "spaceAfter": 6, "when": { "all": [{ "input": "paid", "is": "no" }] } },
                { "type": "form-field", "kind": "signature", "name": "signature", "width": 200, "height": 60, "placement": { "wrap": "square", "x": 1, "y": 2 } },
                { "type": "paragraph", "content": [
                    { "formField": { "kind": "radio", "name": "plan", "option": "a", "width": 9, "height": 9, "checked": { "all": [{ "input": "paid", "is": "yes" }] } }, "size": 9 },
                    { "formField": { "kind": "radio", "name": "plan", "option": "b", "width": 9, "height": 9, "checked": true } },
                    { "formField": { "kind": "dropdown", "name": "country", "options": ["France", { "text": "Germany", "value": "DE" }], "width": 90, "height": 18, "editable": true, "textAlign": "end" } }
                ] },
                { "type": "table", "columns": [1, 1], "headerRows": 1, "headerColumns": 1, "rows": [{ "cells": [{}, {}] }] }
            ]
        })))
        .unwrap();
        let Block::Image(image, _) = &t.body[0] else { panic!() };
        assert_eq!((image.alt.0.len(), image.alt.plain()), (2, None));
        let Block::FormField(note, look, place) = &t.body[1] else { panic!() };
        assert_eq!((note.label.plain().as_deref(), look.size, look.bold), (Some("Note"), Some(9.0), None));
        assert!(place.space_after == 6.0 && place.when.is_some());
        let Block::Paragraph(p) = &t.body[3] else { panic!() };
        let fields: Vec<&FormField> = p.content.iter().map(|piece| piece.form_field.as_ref().unwrap()).collect();
        assert!(matches!(fields[0].checked, Checked::When(_)) && fields[1].checked == Checked::Always(true));
        assert_eq!(fields[2].options[0], Choice { text: "France".into(), value: "France".into() });
        assert_eq!(fields[2].choice(" Germany ").unwrap().value, "DE");
        let Block::Table(table) = &t.body[4] else { panic!() };
        assert_eq!(table.header_columns, 1);
        // Only fields with text in them need a font.
        assert_eq!(t.fonts_used(), [("Caladea".into(), false, true), ("Carlito".into(), false, false)]);
    }

    #[test]
    fn reads_everything_that_came_with_version_6() {
        let t = Template::parse(&template(json!({
            "version": 6,
            "header": [{ "type": "paragraph", "content": [{ "text": "Left\tMiddle\tRight" }] }],
            "evenPages": { "footer": [{ "type": "paragraph", "content": [{ "field": "page-number" }] }] },
            "pageNumbers": { "format": "i", "start": 3 }
        })))
        .unwrap();
        assert_eq!(
            t.stories().iter().map(|(name, _)| *name).collect::<Vec<_>>(),
            ["header", "body", "footer", "evenPages.header", "evenPages.footer"]
        );
        let numbers = t.page_numbers;
        assert_eq!((numbers.number(1), numbers.write(2)), (3, "iv".into()));
        assert_eq!(Template::parse(&template(json!({}))).unwrap().page_numbers, PageNumbering::default());

        // Mistakes are found in every story.
        let unknown = json!([{ "type": "paragraph", "content": [{ "variable": "nobody" }] }]);
        let found = messages(json!({ "evenPages": { "header": unknown, "footer": unknown } }));
        assert_eq!(found.len(), 2);
        assert!(found[0].starts_with("evenPages.header[0].content[0]: "), "{found:?}");
        assert!(found[1].starts_with("evenPages.footer[0].content[0]: "), "{found:?}");
    }

    #[test]
    fn explains_mistakes_in_page_numbers() {
        let with = |numbers: Value| messages(json!({ "pageNumbers": numbers }));
        assert_eq!(with(json!({ "format": "A", "start": 1 })), Vec::<String>::new());
        assert_eq!(with(json!({ "start": 0 })), Vec::<String>::new());
        assert_eq!(
            with(json!({ "format": "a", "start": 0 })),
            ["pageNumbers.start: There is no 0 in letters and Roman numerals, so such page numbers can't start there"]
        );
        assert_eq!(
            with(json!({ "start": 1_000_000 })),
            ["pageNumbers.start: Page numbers can't start at more than 999999"]
        );
        assert!(with(json!({ "format": "x" }))[0].contains("unknown variant `x`"));
        assert!(with(json!({ "start": -1 }))[0].contains("expected u32"));
        assert!(with(json!({ "from": 1 }))[0].contains("unknown field `from`"));
    }

    #[test]
    fn knows_which_page_number_is_the_widest() {
        let widest = |first: char, start: u32, count: usize| {
            let numbering = PageNumbering { format: Numerals::starting_with(first), start };
            numbering.widest(1..=count).map(|page| numbering.write(page))
        };
        assert_eq!(widest('1', 1, 120).unwrap(), "120");
        assert_eq!(widest('1', 95, 3).unwrap(), "97");
        assert_eq!(widest('I', 1, 12).unwrap(), "VIII");
        assert_eq!(widest('a', 1, 20).unwrap(), "m");
        assert_eq!(widest('a', 1, 0), None);
    }

    #[test]
    fn reads_what_a_document_is_and_what_comes_along() {
        let t = Template::parse(&template(json!({
            "version": 5,
            "inputs": orders(),
            "details": { "title": [{ "text": "Bill of " }, { "variable": "due" }], "keywords": "bill, tea" },
            "bookmarks": "shown",
            "attachments": [
                { "file": "attachments/terms.pdf" },
                { "file": "attachments/2.bin", "name": "Größe.csv", "description": "Sizes", "relationship": "data", "type": "text/x-sizes" }
            ]
        })))
        .unwrap();
        assert_eq!((t.details.title.0.len(), t.details.author.0.len()), (2, 0));
        assert_eq!(t.details.keywords.plain().as_deref(), Some("bill, tea"));
        assert_eq!(t.bookmarks, Bookmarks::Shown);
        let files: Vec<_> = t.attachments.iter().map(|file| (file.name(), file.kind(), file.relationship)).collect();
        assert_eq!(
            files,
            [
                ("terms.pdf", "application/pdf", Relationship::Unspecified),
                ("Größe.csv", "text/x-sizes", Relationship::Data)
            ]
        );
        let plain = Template::parse(&template(json!({}))).unwrap();
        assert!(plain.bookmarks == Bookmarks::Headings && plain.attachments.is_empty());
    }

    #[test]
    fn explains_mistakes_in_details_and_attachments() {
        let of = |mut parts: Value| {
            parts["version"] = json!(5);
            parts["inputs"] = orders();
            messages(parts)
        };
        assert_eq!(
            of(
                json!({ "details": { "title": [{ "variable": "du" }], "author": [{ "text": "By " }, { "variable": "logo" }] } })
            ),
            [
                "details.title[0]: The text uses du, which isn't in the list of inputs",
                "details.author[1]: logo is an image, so it can't be printed as text"
            ]
        );
        assert_eq!(
            of(json!({ "attachments": [
                { "file": "terms.pdf" }, { "file": "attachments/" }, { "file": "attachments/a.txt", "type": "text" },
                { "file": "attachments/b.txt" }, { "file": "attachments/c.txt", "name": "b.txt" }
            ] })),
            [
                "attachments[0]: The name of a file must start with \"attachments/\"",
                "attachments[1]: \"\" can't be the name of an attachment",
                "attachments[2]: \"text\" can't be the type of an attachment. A type is written like application/pdf",
                "attachments[4]: There are two attachments called b.txt"
            ]
        );
    }

    #[test]
    fn explains_mistakes_in_fields() {
        let of = |body: Value| messages(json!({ "version": 5, "inputs": orders(), "body": body }));
        let field = |kind: &str, name: &str, more: Value| {
            let mut field = json!({ "kind": kind, "name": name, "width": 90, "height": 18 });
            field.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
            field
        };
        let block = |kind: &str, name: &str, more: Value| {
            let mut block = field(kind, name, more);
            block["type"] = json!("form-field");
            block
        };
        let none = json!({});
        for (kind, name, more, message) in [
            (
                "text",
                "",
                none.clone(),
                "\"\" can't be the name of a field. Names use letters, digits, - and _, with dots to group them",
            ),
            (
                "text",
                "a",
                json!({ "height": 0 }),
                "Images, barcodes, shapes and fields must be between 0 and 14400 points large",
            ),
            ("text", "a", json!({ "checked": true }), "\"checked\" doesn't work for a text field"),
            ("checkbox", "a", json!({ "value": "x" }), "\"value\" doesn't work for a checkbox"),
            ("signature", "a", json!({ "readOnly": true }), "\"readOnly\" doesn't work for a signature box"),
            ("text", "a", json!({ "textAlign": "justify" }), "The text in a field can't be justified"),
            ("text", "a", json!({ "maxLength": 0 }), "\"maxLength\" must be at least 1"),
            (
                "radio",
                "a",
                json!({ "option": " " }),
                "A radio button needs an \"option\", which says what it stands for",
            ),
            ("dropdown", "a", none.clone(), "A dropdown needs at least one of \"options\""),
            (
                "dropdown",
                "a",
                json!({ "options": ["x", { "text": "y", "value": "x" }] }),
                "A dropdown has the option \"x\" twice",
            ),
            (
                "dropdown",
                "a",
                json!({ "options": ["x"], "value": "y" }),
                "\"y\" isn't one of the options of the field a",
            ),
            (
                "text",
                "a",
                json!({ "maxLength": 3, "value": "four" }),
                "The text for the field a is 4 characters long, but it can only have 3",
            ),
        ] {
            assert_eq!(of(json!([block(kind, name, more)])), [format!("body[0]: {message}")]);
        }
        assert!(
            of(json!([block("dropdown", "a", json!({ "options": ["x"], "value": "y", "editable": true }))])).is_empty()
        );
        assert!(of(json!([block("button", "a", none.clone())]))[0].contains("unknown variant `button`"));
        assert!(of(json!([block("text", "a", json!({ "underline": true }))]))[0].contains("unknown field `underline`"));
        assert_eq!(
            of(json!([block(
                "text",
                "a",
                json!({ "label": [{ "variable": "orders.number" }], "value": [{ "variable": "logo" }] })
            )])),
            [
                "body[0].label[0]: orders.number only works in a table row or section that repeats for orders",
                "body[0].value[0]: logo is an image, so it can't be printed as text"
            ]
        );
        assert_eq!(
            of(json!([block("checkbox", "a", json!({ "checked": { "all": [{ "input": "old", "is": "yes" }] } }))])),
            ["body[0].checked: A condition uses old, which isn't in the list of inputs"]
        );
        let line = json!({ "type": "paragraph", "content": [{ "formField": field("text", "a", none.clone()) }] });
        assert_eq!(
            messages(json!({ "version": 5, "footer": [line.clone()] })),
            [
                "footer[0].content[0]: Fields don't work in headers, in footers and in what repeats on the pages of a PDF, only on one page"
            ]
        );

        // Fields with the same name are one field.
        let two = |a: Value, b: Value| of(json!([a, b]));
        let text = |more: Value| block("text", "a", more);
        assert!(two(text(none.clone()), line).is_empty());
        assert!(two(text(json!({ "size": 9 })), text(json!({ "width": 50, "fill": "#FFFFFF" }))).is_empty());
        let radio = |more: Value| block("radio", "a", more);
        assert!(two(radio(json!({ "option": "x" })), radio(json!({ "option": "y", "checked": true }))).is_empty());
        for (a, b, message) in [
            (
                text(none.clone()),
                block("checkbox", "a", none.clone()),
                "Two fields are called a, but one is a text field and the other is a checkbox",
            ),
            (
                text(none.clone()),
                text(json!({ "required": true })),
                "Fields called a are one field, so \"required\" has to be the same in all of them",
            ),
            (
                text(json!({ "value": "x" })),
                text(none.clone()),
                "Fields called a are one field, so \"value\" has to be the same in all of them",
            ),
            (
                radio(json!({ "option": "x" })),
                radio(json!({ "option": "x" })),
                "Two radio buttons called a stand for the same option, \"x\"",
            ),
            (
                block("signature", "a", none.clone()),
                block("signature", "a", none.clone()),
                "Two signature boxes are called a, but each one needs a name of its own",
            ),
            (
                text(none.clone()),
                block("text", "a.b", none.clone()),
                "There can't be fields called a and a.b, because one is inside the other",
            ),
            (
                text(none.clone()),
                json!({ "type": "section", "repeat": "orders", "content": [text(none.clone())] }),
                "Fields called a are one field, so all of them have to repeat for the same list or for none",
            ),
        ] {
            let path = if b["type"] == "section" { "body[1].content[0]" } else { "body[1]" };
            assert_eq!(two(a, b), [format!("{path}: {message}")]);
        }
        assert_eq!(
            of(json!([{ "type": "table", "columns": [1], "headerColumns": 2, "rows": [{ "cells": [{}] }] }])),
            ["body[0]: A table has fewer columns than heading columns"]
        );
    }

    #[test]
    fn inputs_can_have_names_in_any_language() {
        let fits = ["customer.name", "unit-price_2", "cafe\u{301}", "प्रिय", "ลูกค้า", "имя", "名前"];
        assert_eq!(fits.map(valid_name), [true; 7]);
        let wrong = ["", ".", "a..b", "a b", "a/b", "{a}", "a\u{200b}b", "€"];
        assert_eq!(wrong.map(valid_name), [false; 8]);
    }

    #[test]
    fn explains_mistakes() {
        let inputs = json!([{ "name": "items", "type": "list", "fields": [{ "name": "price", "type": "number" }] }, { "name": "items.x", "type": "text" }, { "name": "a b", "type": "text" }]);
        let row = |repeat: Value, name: &str| json!({ "repeat": repeat, "cells": [{ "content": [{ "type": "paragraph", "content": [{ "variable": name }] }] }] });
        let found = messages(json!({
            "inputs": inputs,
            "body": [
                { "type": "paragraph", "style": "fancy", "content": [{ "variable": "missing" }, { "variable": "items" }, { "variable": "items.price" }] },
                { "type": "table", "columns": [1], "rows": [row(json!("items"), "items.price"), row(json!("nothing"), "items.price"), { "cells": [] }] }
            ],
            "header": [{ "type": "page-break" }]
        }));
        assert_eq!(
            found,
            [
                "items.x: The names items and items.x can't both be used, because one is inside the other",
                "a b: \"a b\" can't be the name of an input. Names use letters, digits, - and _, with dots to group them",
                "header[0]: Page breaks only work between the paragraphs of the page itself",
                "body[0]: There is no style called \"fancy\"",
                "body[0].content[0]: The text uses missing, which isn't in the list of inputs",
                "body[0].content[1]: items is a list. Use its fields in a table row or section that repeats for items",
                "body[0].content[2]: items.price only works in a table row or section that repeats for items",
                "body[1].rows[1]: A table row repeats for nothing, which isn't a list in the inputs",
                "body[1].rows[1].cells[0].content[0].content[0]: items.price only works in a table row or section that repeats for items",
                "body[1].rows[2]: A table row has the wrong number of cells: 0 for 1 columns",
            ]
        );
    }
}
