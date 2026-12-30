//! A document that is ready to be laid out: styles are resolved and variables have become text.
//!
//! Both uses of the engine go through this step. The generator puts in the data, repeats rows and sections, and leaves out
//! what has a condition that isn't met. The editor shows each variable's sample value or name, and everything once.

use crate::barcodes::{BarcodeKind, Symbol};
use crate::conditions::Condition;
use crate::data::{self, Typed};
use crate::error::Problem;
use crate::format::Format as ValueFormat;
use crate::layout::page::Rect;
use crate::layout::text::is_from_right;
use crate::template::{self, Align, Anchor, Borders, CellBorders, Checked, Choice, Color, Corner, Field, FieldKind};
use crate::template::{FieldLook, find_input};
use crate::template::{Fit, Indent, InputType, Line, ListItem, ObjectPlace, Original, OriginalRow, OriginalTable};
use crate::template::{Padding, Part, PdfShape, Placement, Position, Role, ShapeKind, Template, VerticalAlign, Words};
use serde_json::Value;
use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

/// What PDF programs show about the document. Texts that aren't there are empty.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Details {
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
}

#[derive(Debug, Clone)]
pub enum Block {
    Paragraph(Paragraph),
    Table(Table),
    Object(Object),
    PageBreak,
    PdfPage(Rc<PdfPage>),
}

impl Block {
    /// Its paragraphs, also those in the cells of a table.
    pub fn paragraphs(&self) -> Box<dyn Iterator<Item = &Paragraph> + '_> {
        match self {
            Block::Paragraph(paragraph) => Box::new(std::iter::once(paragraph)),
            Block::Table(table) => {
                Box::new(table.rows.iter().flat_map(|row| &row.cells).flat_map(|cell| &cell.content))
            }
            Block::Object(object) => Box::new(object.content.iter()),
            Block::PageBreak | Block::PdfPage(_) => Box::new(std::iter::empty()),
        }
    }
}

/// A page of an existing PDF. The fields are those of [`template::PdfPage`].
#[derive(Debug)]
pub struct PdfPage {
    pub source: Rc<str>,
    pub page: usize,
    pub size: [f32; 2],
    pub top: f32,
    pub bottom: f32,
    pub background: Vec<u32>,
    pub shapes: Vec<PdfShape>,
    pub frames: Option<Vec<Frame>>,
    pub objects: Vec<Object>,
}

#[derive(Debug)]
pub struct Frame {
    pub rect: Rect,
    pub repeat: bool,
    pub content: Vec<Block>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Paragraph {
    pub format: Format,
    pub align: Align,
    pub line_spacing: f32,
    /// The exact distance between lines, on pages of an existing PDF.
    pub line_height: Option<f32>,
    pub original: Option<Rc<Original>>,
    pub indent: Indent,
    pub stops: Stops,
    /// How text looks where nothing else is said. Decides the height of an empty paragraph.
    pub look: Look,
    pub runs: Vec<Run>,
}

/// Where the text after a tab goes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Stops {
    /// To the next one of many places that are equally far from each other.
    #[default]
    Even,
    /// To the middle of the line after the first tab, and to its end after the second one, as in Word's headers.
    MiddleAndEnd,
}

/// What matters about a paragraph when it's placed on a page.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Format {
    pub style: Rc<str>,
    pub role: Role,
    pub space_before: f32,
    pub space_after: f32,
    /// Entries of a list with the same style stay close together. This is the space between them, which is only there
    /// if it was asked for in the entry itself.
    pub entry_space: (f32, f32),
    pub keep_with_next: bool,
    pub list: Option<ListItem>,
}

impl Format {
    /// The space between this paragraph and the one below it.
    pub fn space_to(&self, below: &Format) -> f32 {
        let are_entries = self.list.is_some() && below.list.is_some() && self.role == Role::Paragraph;
        if below.space_before < 0.0 {
            self.space_after + below.space_before // only on pages of an existing PDF
        } else if are_entries && self.style == below.style {
            self.entry_space.1.max(below.entry_space.0)
        } else {
            self.space_after.max(below.space_before)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub look: Look,
    pub content: RunContent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RunContent {
    /// Tabs in it are characters, too.
    Text(String),
    Value(Filled),
    PageNumber,
    PageCount,
    Picture(Rc<Picture>),
}

/// What a variable is replaced with.
#[derive(Debug, Clone, PartialEq)]
pub struct Filled {
    pub text: String,
    /// Where it is in the data.
    pub path: Rc<str>,
    /// Whether there is such an input, and whether it works where the variable is, with the format that it has there.
    pub fits: bool,
}

/// An image, a barcode or a field.
#[derive(Debug, Clone, PartialEq)]
pub struct Picture {
    pub kind: PictureKind,
    pub width: f32,
    pub height: f32,
    /// What it shows, or what a field is for. `None` means that nobody said it.
    pub alt: Option<Rc<str>>,
    /// Whether it has no meaning of its own.
    pub decorative: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum PictureKind {
    Image(Image),
    Barcode(Rc<Barcode>),
    Field(Rc<FormField>),
}

/// An image and how it fills its room.
#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// The name of its file. `None` if there is none in the data or the sample.
    pub file: Option<Rc<str>>,
    pub fit: Fit,
    pub anchor: Anchor,
    /// The input that it comes from.
    pub input: Option<Rc<str>>,
    /// What's wrong with using this input. Only the editor shows such an image.
    pub problem: Option<String>,
}

/// A QR code or barcode, ready to be drawn.
#[derive(Debug, PartialEq)]
pub struct Barcode {
    /// `None` if there's nothing in it.
    pub symbol: Option<Symbol>,
    pub color: Color,
    /// How the text below it looks, if there is one.
    pub caption: Option<Look>,
    /// Where in the data the text comes from, or the first part of it. `None` if it's from the template itself.
    pub input: Option<Rc<str>>,
    /// What's wrong with its content. Only the editor shows such a barcode, and draws an example in its place.
    pub problem: Option<String>,
}

/// Something that people can fill in, tick or sign. What isn't explained here is as in [`template::FormField`].
#[derive(Debug, Clone, PartialEq)]
pub struct FormField {
    pub kind: FieldKind,
    /// In something that repeats, it ends with the numbers of the entries.
    pub name: String,
    /// What the field is for. For a radio button, that's what its group is for.
    pub label: Option<Rc<str>>,
    pub required: bool,
    pub read_only: bool,
    pub fill: Option<Color>,
    pub border: Option<Line>,
    /// How the text in it looks. A tick has the same colour.
    pub look: Look,
    /// Whether text in it starts on the right.
    pub is_rtl: bool,
    pub align: Align,
    pub multiline: bool,
    pub max_length: Option<u32>,
    /// The text that it has at first, piece by piece.
    pub text: Vec<Filled>,
    /// The same for programs. An option of a dropdown can have another value than its text.
    pub value: String,
    pub is_on: bool,
    /// What a radio button stands for.
    pub option: String,
    pub options: Vec<Choice>,
    pub editable: bool,
    /// What's wrong with its value. Only the editor shows such a field.
    pub problem: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Look {
    pub font: Rc<str>,
    pub size: f32,
    pub color: Color,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub highlight: Option<Color>,
    pub position: Position,
    pub link: Option<Rc<str>>,
}

#[derive(Debug, Clone)]
pub struct Table {
    pub columns: Vec<f32>,
    pub width: f32,
    pub align: Align,
    pub header_rows: usize,
    pub header_columns: usize,
    /// Whether it only puts things next to each other.
    pub is_layout: bool,
    pub borders: Borders,
    /// The line that `borders` stands for.
    pub border: Line,
    pub cell_padding: Padding,
    pub space_after: f32,
    pub rows: Vec<Row>,
    pub original: Option<OriginalTable>,
}

#[derive(Debug, Clone)]
pub struct Row {
    /// The least height.
    pub height: f32,
    pub cells: Vec<Cell>,
    pub original: Option<Rc<OriginalRow>>,
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub colspan: usize,
    pub rowspan: usize,
    pub background: Option<Color>,
    pub borders: CellBorders,
    pub vertical_align: VerticalAlign,
    pub content: Vec<Paragraph>,
}

/// An image, a barcode, a field, a shape or a text box that isn't part of a line of text.
#[derive(Debug, Clone)]
pub struct Object {
    pub kind: ObjectKind,
    pub width: f32,
    pub height: f32,
    pub align: Align,
    pub space_after: f32,
    pub placement: Option<Placement>,
    /// What it shows. `None` means that nobody said it.
    pub alt: Option<Rc<str>>,
    /// Whether it has no meaning of its own.
    pub decorative: bool,
    /// Where it is in the template, if there is text in it.
    pub path: Rc<str>,
    /// The text in a text box.
    pub content: Vec<Paragraph>,
}

#[derive(Debug, Clone)]
pub enum ObjectKind {
    Picture(PictureKind),
    Shape {
        shape: ShapeKind,
        from: Corner,
        fill: Option<Color>,
        border: Option<Line>,
        padding: Padding,
        vertical_align: VerticalAlign,
    },
}

/// What a variable is replaced with.
#[derive(Clone, Copy)]
pub enum Values<'a> {
    /// The real data. What repeats is there once for each entry, and what has a condition only if that's met.
    Data(&'a Value),
    /// The template's own sample. Everything is there once, and shows the first entry of each list.
    Sample,
    /// The variable's name. Everything is there once.
    Names,
}

/// The entries of lists that a part of the document is repeated for, from the outside in.
#[derive(Clone, Default)]
struct Scope<'a>(Vec<Entry<'a>>);

#[derive(Clone)]
struct Entry<'a> {
    /// The full name of the list, such as `orders.items`.
    list: &'a str,
    /// Where the entry is in the data, such as `orders[0].items[2]`.
    path: Rc<str>,
    /// `None` if there's nothing in the sample.
    value: Option<&'a Value>,
    /// Which one it is in the data, counted from 0.
    index: usize,
    /// Which one it is of those that are shown, counted from 1.
    number: usize,
}

impl<'a> Scope<'a> {
    fn entry(&self, list: &str) -> Option<&Entry<'a>> {
        self.0.iter().find(|entry| entry.list == list)
    }

    fn with(&self, entry: Entry<'a>) -> Scope<'a> {
        Scope(self.0.iter().cloned().chain([entry]).collect())
    }
}

pub struct Filler<'a> {
    pub template: &'a Template,
    values: Values<'a>,
    /// Barcodes and fields that can't hold the text from the data.
    pub problems: RefCell<Vec<Problem>>,
}

impl<'a> Filler<'a> {
    pub fn new(template: &'a Template, values: Values<'a>) -> Self {
        Filler { template, values, problems: RefCell::default() }
    }

    /// What PDF programs show about the document, each on one line.
    pub fn details(&self) -> Details {
        let template::Details { title, author, subject, keywords } = &self.template.details;
        let one_line = |text: &str| data::clean(text).split_whitespace().collect::<Vec<_>>().join(" ");
        let fill = |words: &Words| one_line(&text_of(&self.words(words, &Scope::default())));
        let own_title = fill(title);
        Details {
            title: if own_title.is_empty() { one_line(&self.template.title) } else { own_title },
            author: fill(author),
            subject: fill(subject),
            keywords: fill(keywords),
        }
    }

    /// Fills in one of the stories of a document. `path` is where it is in the template.
    pub fn blocks(&self, blocks: &'a [template::Block], path: &str) -> Vec<Block> {
        let mut filled = Vec::with_capacity(blocks.len());
        self.fill(&mut filled, blocks, path, &Scope::default());
        filled
    }

    /// The same for a header or footer.
    pub fn furniture(&self, blocks: &'a [template::Block], path: &str) -> Vec<Block> {
        let mut filled = self.blocks(blocks, path);
        for block in &mut filled {
            if let Block::Paragraph(paragraph) = block {
                paragraph.stops = Stops::MiddleAndEnd;
            }
        }
        filled
    }

    fn fill(&self, filled: &mut Vec<Block>, blocks: &'a [template::Block], path: &str, scope: &Scope<'a>) {
        for (i, block) in blocks.iter().enumerate() {
            let template::Block::Section(section) = block else {
                if self.is_shown(block.when(), scope) {
                    filled.extend(self.block(block, scope, || format!("{path}[{i}]")));
                }
                continue;
            };
            let path = format!("{path}[{i}].content");
            let mut is_first = true;
            self.each_entry(&self.lists_to_repeat(&section.repeat, scope), scope, &mut |scope| {
                if !self.is_shown(section.when.as_ref(), scope) {
                    return false;
                }
                // After a page of an existing PDF, there is a new one anyway.
                let is_new_page = matches!(filled.last(), Some(Block::PageBreak | Block::PdfPage(_)));
                if section.new_page && !is_first && !is_new_page {
                    filled.push(Block::PageBreak);
                }
                is_first = false;
                self.fill(filled, &section.content, &path, scope);
                true
            });
        }
    }

    /// `None` if all of its text has a condition that isn't met.
    fn block(&self, block: &'a template::Block, scope: &Scope<'a>, path: impl Fn() -> String) -> Option<Block> {
        Some(match block {
            template::Block::Paragraph(p) => Block::Paragraph(self.paragraph(p, scope)?),
            template::Block::Table(t) => Block::Table(self.table(t, scope)),
            template::Block::Image(image, place) => Block::Object(object(self.image(image, scope), place)),
            template::Block::Barcode(barcode, place) => {
                let look = look_of(self.template.usual_style());
                Block::Object(object(self.barcode(barcode, &look, scope), place))
            }
            template::Block::Shape(shape, place) => Block::Object(self.shape(shape, place, scope, path)),
            template::Block::FormField(field, own, place) => {
                let look = look_of(self.template.usual_style());
                Block::Object(object(self.form_field(field, &field_look(own, look), scope), place))
            }
            template::Block::PageBreak(_) => Block::PageBreak,
            template::Block::PdfPage(page) => Block::PdfPage(Rc::new(self.pdf_page(page, scope, &path()))),
            template::Block::Section(_) => return None,
        })
    }

    /// The lists that something repeats for, without those that are already repeated around it. In something that repeats
    /// for `orders.items`, that is this list, or also `orders` if it isn't repeated yet.
    fn lists_to_repeat(&self, list: &'a str, scope: &Scope) -> Vec<&'a str> {
        // Only the editor can come across an unknown list.
        let lists = find_input(&self.template.inputs, list).map(|found| found.lists).unwrap_or_default();
        lists.into_iter().chain([list]).filter(|list| scope.entry(list).is_none()).collect()
    }

    /// Calls `each` for every entry of a list, or of several lists that are inside each other. It returns whether the
    /// entry is shown, because only those have a number.
    fn each_entry(&self, lists: &[&'a str], scope: &Scope<'a>, each: &mut dyn FnMut(&Scope<'a>) -> bool) {
        self.entries_from(lists, scope, &mut 0, each);
    }

    fn entries_from(
        &self,
        lists: &[&'a str],
        scope: &Scope<'a>,
        shown: &mut usize,
        each: &mut dyn FnMut(&Scope<'a>) -> bool,
    ) {
        let Some((&list, inner)) = lists.split_first() else {
            *shown += usize::from(each(scope));
            return;
        };
        let (value, path) = self.look_up(list, scope);
        let entries = value.and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
        if !matches!(self.values, Values::Data(_)) {
            let entry = Entry { list, path, value: entries.first(), index: 0, number: 1 };
            return self.entries_from(inner, &scope.with(entry), shown, each);
        }
        for (index, value) in entries.iter().enumerate() {
            let path = format!("{path}[{index}]").into();
            let entry = Entry { list, path, value: Some(value), index, number: *shown + 1 };
            self.entries_from(inner, &scope.with(entry), shown, each);
        }
    }

    /// Finds a value by the full name of its input, and where it is in the data.
    fn look_up(&self, name: &str, scope: &Scope<'a>) -> (Option<&'a Value>, Rc<str>) {
        let list = find_input(&self.template.inputs, name).and_then(|found| Some((*found.lists.last()?, found.name)));
        let Some((list, field)) = list else {
            let value = match self.values {
                Values::Data(data) => data::lookup(data, name),
                _ => self.template.sample_value(name),
            };
            return (value, name.into());
        };
        let value = |value: Option<&'a Value>| value.and_then(|value| data::lookup(value, field));
        match scope.entry(list) {
            Some(entry) => (value(entry.value), format!("{}.{field}", entry.path).into()),
            // The editor shows it where it doesn't work, too.
            None => {
                let entries = self.look_up(list, scope).0.filter(|_| !matches!(self.values, Values::Data(_)));
                (value(entries.and_then(|entries| entries.get(0))), name.into())
            }
        }
    }

    /// The editor shows everything, whatever its condition is.
    fn is_shown(&self, when: Option<&Condition>, scope: &Scope<'a>) -> bool {
        !matches!(self.values, Values::Data(_)) || when.is_none_or(|condition| self.is_met(condition, scope))
    }

    fn is_met(&self, condition: &Condition, scope: &Scope<'a>) -> bool {
        condition.is_met(|name| {
            let kind = find_input(&self.template.inputs, name).map_or(InputType::Text, |found| found.input.kind);
            (self.look_up(name, scope).0.and_then(|value| Typed::read(value, kind)), kind)
        })
    }

    /// What's wrong with using an input at this place, or with a format for it. Only the editor can come across this.
    fn misuse(
        &self,
        name: &str,
        wanted: Option<InputType>,
        format: Option<&ValueFormat>,
        scope: &Scope,
    ) -> Option<String> {
        let Some(found) = find_input(&self.template.inputs, name) else {
            return Some(format!("There is no input called {name}"));
        };
        let kind = found.input.kind;
        if wanted.is_some_and(|wanted| wanted != kind) || wanted.is_none() && !kind.is_text() {
            return Some(format!("{name} doesn't work here, because it's {}", kind.name()));
        }
        if let Some(list) = found.lists.last().filter(|list| scope.entry(list).is_none()) {
            return Some(format!("{name} only works in a table row or section that repeats for {list}"));
        }
        let format = format?;
        if format.kind() != kind { Some(format!("The format of {name} doesn't fit")) } else { format.problem() }
    }

    fn pdf_page(&self, page: &'a template::PdfPage, scope: &Scope<'a>, path: &str) -> PdfPage {
        let blocks = |blocks: &'a [template::Block], path: String| {
            let mut filled = Vec::with_capacity(blocks.len());
            self.fill(&mut filled, blocks, &path, scope);
            filled
        };
        let frame = |(i, frame): (usize, &'a template::PdfFrame)| Frame {
            rect: Rect { x: frame.x, y: frame.y, width: frame.width, height: frame.height },
            repeat: frame.repeat,
            content: blocks(&frame.content, format!("{path}.frames[{i}].content")),
        };
        let objects = blocks(&page.objects, format!("{path}.objects")).into_iter().filter_map(|block| match block {
            Block::Object(object) => Some(object),
            _ => None,
        });
        PdfPage {
            source: page.source.as_str().into(),
            page: page.page,
            size: [page.width, page.height],
            top: page.top.unwrap_or(0.0),
            bottom: page.bottom.unwrap_or(page.height),
            background: page.background.clone(),
            shapes: page.shapes.clone(),
            frames: page.frames.as_ref().map(|frames| frames.iter().enumerate().map(frame).collect()),
            objects: objects.collect(),
        }
    }

    fn table(&self, table: &'a template::Table, scope: &Scope<'a>) -> Table {
        let mut rows = Vec::with_capacity(table.rows.len());
        let mut counts = vec![0; table.rows.len()];
        let heading = table.header_rows.min(table.rows.len());
        self.rows(&mut rows, &mut counts, &table.rows, 0..heading, scope);
        let header_rows = rows.len();
        self.rows(&mut rows, &mut counts, &table.rows, heading..table.rows.len(), scope);
        // In a single row or column, there's nothing that a heading could be about.
        let is_single = table.columns.len() == 1 || rows.len() == 1;
        Table {
            columns: table.columns.clone(),
            width: table.width,
            align: table.align,
            header_rows,
            header_columns: table.header_columns,
            is_layout: table.layout || is_single && header_rows + table.header_columns == 0,
            borders: table.borders,
            border: Line { color: table.border_color, width: table.border_width },
            cell_padding: table.cell_padding,
            space_after: table.space_after,
            rows,
            original: table.original.clone(),
        }
    }

    /// Adds some of the rows of a table. Those next to each other that repeat for the same list, or for lists inside of
    /// it, are repeated together. `counts` says how often each row is there already.
    fn rows(
        &self,
        filled: &mut Vec<Row>,
        counts: &mut [usize],
        rows: &'a [template::Row],
        range: Range<usize>,
        scope: &Scope<'a>,
    ) {
        let lists = |row: usize| rows[row].repeat.as_deref().map(|list| self.lists_to_repeat(list, scope));
        let mut at = range.start;
        while at < range.end {
            let mut together = lists(at).unwrap_or_default();
            if together.is_empty() {
                if self.is_shown(rows[at].when.as_ref(), scope) {
                    filled.push(self.row(&rows[at], counts[at] % 2 == 1, scope));
                    counts[at] += 1;
                }
                at += 1;
                continue;
            }
            let start = at;
            at += 1;
            while let Some(others) = Some(at).filter(|at| *at < range.end).and_then(&lists) {
                let same = together.iter().zip(&others).take_while(|(list, other)| list == other).count();
                if same == 0 {
                    break;
                }
                together.truncate(same);
                at += 1;
            }
            self.each_entry(&together, scope, &mut |scope| {
                let before = filled.len();
                self.rows(filled, counts, rows, start..at, scope);
                filled.len() > before
            });
        }
    }

    /// `is_second` says whether it's every second copy of the row.
    fn row(&self, row: &'a template::Row, is_second: bool, scope: &Scope<'a>) -> Row {
        let cell = |cell: &'a template::Cell| {
            let mut content = self.paragraphs(&cell.content, scope);
            if let (true, Some(template::Block::Paragraph(first))) = (content.is_empty(), cell.content.first()) {
                // The cell stays as high as a line.
                content.push(self.paragraph_with(first, Vec::new()));
            }
            Cell {
                colspan: cell.colspan,
                rowspan: cell.rowspan,
                background: cell.background,
                borders: cell.borders,
                vertical_align: cell.vertical_align,
                content,
            }
        };
        let original = row.alternate.as_ref().filter(|_| is_second).or(row.original.as_ref());
        Row {
            height: row.height,
            cells: row.cells.iter().map(cell).collect(),
            original: original.cloned().map(Rc::new),
        }
    }

    /// The text in a table cell or text box. Anything else was refused when the template was read.
    fn paragraphs(&self, blocks: &'a [template::Block], scope: &Scope<'a>) -> Vec<Paragraph> {
        let paragraph = |block: &'a template::Block| match block {
            template::Block::Paragraph(p) if self.is_shown(p.when.as_ref(), scope) => self.paragraph(p, scope),
            _ => None,
        };
        blocks.iter().filter_map(paragraph).collect()
    }

    fn image(&self, image: &template::Image, scope: &Scope<'a>) -> Picture {
        let (mut file, mut problem) = (image.source.as_deref().map(Rc::from), None);
        if let Some(name) = &image.variable {
            let value = self.look_up(name, scope).0.and_then(|value| Typed::read(value, InputType::Image));
            file = match value {
                Some(Typed::Image(file)) if !matches!(self.values, Values::Names) => Some(file.into()),
                _ => None,
            };
            if !matches!(self.values, Values::Data(_)) {
                problem = self.misuse(name, Some(InputType::Image), None, scope);
            }
        }
        Picture {
            width: image.width,
            height: image.height,
            alt: self.description(&image.alt, scope),
            decorative: image.decorative || file.is_none(),
            kind: PictureKind::Image(Image {
                file,
                fit: image.fit.unwrap_or(if image.variable.is_some() { Fit::Contain } else { Fit::Stretch }),
                anchor: image.anchor,
                input: image.variable.as_deref().map(Rc::from),
                problem,
            }),
        }
    }

    /// The pieces of a text that isn't part of a paragraph.
    fn words(&self, words: &Words, scope: &Scope<'a>) -> Vec<Filled> {
        let filled = |part: &Part| match &part.variable {
            Some(name) => self.value(name, part.format.as_ref(), scope),
            None => Filled { text: part.text.clone().unwrap_or_default(), path: "".into(), fits: true },
        };
        words.0.iter().map(filled).collect()
    }

    /// A description without anything in it is none.
    fn description(&self, words: &Words, scope: &Scope<'a>) -> Option<Rc<str>> {
        let text = data::clean(&text_of(&self.words(words, scope)));
        Some(text.trim()).filter(|text| !text.is_empty()).map(Rc::from)
    }

    /// What's wrong with a variable in such a text. Only the editor can come across this.
    fn misused(&self, words: &Words, values: &[Filled], scope: &Scope) -> Option<String> {
        let (part, _) = words.0.iter().zip(values).find(|(_, value)| !value.fits)?;
        self.misuse(part.variable.as_ref()?, None, part.format.as_ref(), scope)
    }

    /// `look` is how the text around it looks.
    fn barcode(&self, barcode: &template::Barcode, look: &Look, scope: &Scope<'a>) -> Picture {
        let template::Barcode { kind, width, height, color, .. } = *barcode;
        let values = self.words(&barcode.content, scope);
        let text = text_of(&values);
        let is_empty = text.trim().is_empty();
        let encoded = if is_empty { Err("has no content".to_string()) } else { kind.encode(&text) };
        let mut problem = None;
        let symbol = match (self.values, encoded) {
            (_, Ok(symbol)) => Some(symbol),
            (Values::Data(_), Err(_)) if is_empty => None,
            (Values::Data(_), Err(reason)) => {
                let paths: Vec<&str> =
                    values.iter().map(|value| &*value.path).filter(|path| !path.is_empty()).collect();
                let message = format!("The {} with {} {reason}", kind.name(), paths.join(", "));
                self.report(Problem::new(paths.first().copied().unwrap_or_default(), "bad-barcode", message));
                None
            }
            (_, Err(reason)) => {
                if has_all(&barcode.content, &values) {
                    problem = Some(format!("The {} {reason}", kind.name()));
                }
                kind.encode(kind.example()).ok().map(|example| Symbol { text, ..example })
            }
        };
        problem = self.misused(&barcode.content, &values, scope).or(problem);
        let what = if kind == BarcodeKind::Qr { "QR code" } else { "Barcode" };
        let content = || symbol.as_ref().map(|symbol| format!("{what}: {}", shortened(&symbol.text)).into());
        let alt = self.description(&barcode.alt, scope).or_else(content);
        let caption = barcode.show_text.then(|| {
            let Look { ref font, size, bold, italic, .. } = *look;
            Look { font: font.clone(), size, color, bold, italic, ..Look::default() }
        });
        let decorative = symbol.is_none();
        let input = values.iter().map(|value| &value.path).find(|path| !path.is_empty()).cloned();
        let kind = PictureKind::Barcode(Rc::new(Barcode { symbol, color, caption, input, problem }));
        Picture { kind, width, height, alt, decorative }
    }

    /// `look` is how the text around it looks.
    fn form_field(&self, field: &template::FormField, look: &Look, scope: &Scope<'a>) -> Picture {
        let is_data = matches!(self.values, Values::Data(_));
        let mut name = field.name.clone();
        for entry in scope.0.iter().filter(|_| is_data) {
            name += &format!(".{}", entry.index + 1);
        }
        let mut text = self.words(&field.value, scope);
        for piece in &mut text {
            piece.text = if field.multiline { data::clean(&piece.text) } else { data::one_line(&piece.text) };
        }
        let mut value = text_of(&text);
        let mut problem = None;
        if let Some(choice) = field.choice(&value) {
            let path = text.iter().map(|piece| &piece.path).find(|path| !path.is_empty()).cloned();
            let fits = text.iter().all(|piece| piece.fits);
            text = vec![Filled { text: choice.text.clone(), path: path.unwrap_or_default(), fits }];
            value = choice.value.clone();
        } else if let Some(reason) = field.problem(&value) {
            let path = text.iter().map(|piece| &*piece.path).find(|path| !path.is_empty()).unwrap_or_default();
            if is_data {
                self.report(Problem::new(path, "bad-value", reason));
            } else if has_all(&field.value, &text) {
                problem = Some(reason);
            }
        }
        problem = self.misused(&field.value, &text, scope).or(problem);
        let label = self.description(&field.label, scope);
        let option = field.option.clone().unwrap_or_default();
        // A number looks the same in all languages, and an empty field says nothing about what will be in it.
        let texts = [&*value, label.as_deref().unwrap_or_default()];
        let letter = texts.into_iter().find_map(|text| text.chars().find(|c| c.is_alphabetic()));
        let is_rtl = letter.map_or_else(|| is_language_from_right(&self.template.language), is_from_right);
        let alt = match &label {
            Some(label) if field.kind == FieldKind::Radio => Some(format!("{label}: {option}").into()),
            label => label.clone(),
        };
        // PDF programs cut off what reaches out of a field, but the editor would show it.
        let thickest = field.width.min(field.height) / 2.0;
        let filled = FormField {
            kind: field.kind,
            name,
            label,
            required: field.required,
            read_only: field.read_only,
            fill: field.fill,
            border: field
                .border
                .filter(|border| border.width > 0.0)
                .map(|Line { color, width }| Line { color, width: width.min(thickest) }),
            // PDF programs can't write in any other way.
            look: Look {
                underline: false,
                strike: false,
                highlight: None,
                position: Position::Normal,
                link: None,
                ..look.clone()
            },
            is_rtl,
            align: field.text_align,
            multiline: field.multiline,
            max_length: field.max_length,
            text,
            value,
            is_on: match &field.checked {
                Checked::Always(is_on) => *is_on,
                Checked::When(condition) => self.is_met(condition, scope),
            },
            option,
            options: field.options.clone(),
            editable: field.editable,
            problem,
        };
        let kind = PictureKind::Field(Rc::new(filled));
        Picture { kind, width: field.width, height: field.height, alt, decorative: false }
    }

    /// Something in a header is filled in only once, but text in a table can be wrong in the same way in many rows.
    fn report(&self, problem: Problem) {
        let mut problems = self.problems.borrow_mut();
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    }

    fn shape(
        &self,
        shape: &'a template::Shape,
        place: &ObjectPlace,
        scope: &Scope<'a>,
        path: impl Fn() -> String,
    ) -> Object {
        let template::Shape { shape: kind, from, fill, padding, vertical_align, .. } = *shape;
        let border = shape.border.filter(|border| border.width > 0.0);
        let alt = self.description(&shape.alt, scope);
        let content = self.paragraphs(&shape.content, scope);
        Object {
            kind: ObjectKind::Shape { shape: kind, from, fill, border, padding, vertical_align },
            width: shape.width,
            height: shape.height,
            align: place.align,
            space_after: place.space_after,
            placement: place.placement,
            // Most shapes only structure the page, so they have no meaning unless somebody describes one.
            decorative: alt.is_none(),
            alt,
            path: if content.is_empty() { "".into() } else { path().into() },
            content,
        }
    }

    /// `None` if all of its text has a condition that isn't met.
    fn paragraph(&self, p: &template::Paragraph, scope: &Scope<'a>) -> Option<Paragraph> {
        let is_shown = |run: &template::Inline| self.is_shown(run.when.as_ref(), scope);
        let shown: Vec<&template::Inline> = p.content.iter().filter(|run| is_shown(run)).collect();
        if shown.len() == p.content.len() {
            return Some(self.paragraph_with(p, self.runs(p, &shown, scope)));
        }
        let is_blank = |run: &&template::Inline| run.text.as_ref().is_some_and(|text| text.trim().is_empty());
        if shown.iter().all(is_blank) {
            return None;
        }
        let mut paragraph = self.paragraph_with(p, self.runs(p, &shown, scope));
        if let Some(original) = &mut paragraph.original {
            // The lines count positions in the whole text.
            let lines = &mut Rc::make_mut(original).lines;
            let mut at = 0;
            for run in &p.content {
                let length = run.length();
                if is_shown(run) {
                    at += length;
                    continue;
                }
                for line in lines.iter_mut().filter(|line| line.from >= at + length) {
                    (line.from, line.to) = (line.from - length, line.to - length);
                }
            }
        }
        Some(paragraph)
    }

    fn paragraph_with(&self, p: &template::Paragraph, runs: Vec<Run>) -> Paragraph {
        let style = self.style_of(p);
        Paragraph {
            format: Format {
                style: p.style.as_str().into(),
                role: style.map(|s| s.role).unwrap_or_default(),
                space_before: p.space_before.or(style.map(|s| s.space_before)).unwrap_or(0.0),
                space_after: p.space_after.or(style.map(|s| s.space_after)).unwrap_or(0.0),
                entry_space: (p.space_before.unwrap_or(0.0), p.space_after.unwrap_or(0.0)),
                keep_with_next: style.is_some_and(|s| s.keep_with_next),
                list: p.list.clone(),
            },
            align: p.align.or(style.map(|s| s.align)).unwrap_or_default(),
            line_spacing: p.line_spacing.or(style.map(|s| s.line_spacing)).unwrap_or(1.0),
            line_height: p.line_height,
            original: p.original.clone().filter(|_| p.line_height.is_some()).map(Rc::new),
            indent: p.indent.or(style.map(|s| s.indent)).unwrap_or_default(),
            stops: Stops::default(),
            look: look_of(style),
            runs,
        }
    }

    /// Only the editor can come across an unknown style, for example in text pasted from another document.
    fn style_of(&self, p: &template::Paragraph) -> Option<&'a template::Style> {
        self.template.styles.get(&p.style).or_else(|| self.template.usual_style())
    }

    fn runs(&self, p: &template::Paragraph, shown: &[&template::Inline], scope: &Scope<'a>) -> Vec<Run> {
        let look = look_of(self.style_of(p));
        // Lines of existing PDFs have none.
        let has_tabs = self.template.has_tabs() && p.line_height.is_none();
        shown.iter().map(|run| self.run(run, &look, has_tabs, scope)).collect()
    }

    fn run(&self, run: &template::Inline, base: &Look, has_tabs: bool, scope: &Scope<'a>) -> Run {
        let look = Look {
            font: run.font.as_deref().map_or_else(|| base.font.clone(), Rc::from),
            size: run.size.unwrap_or(base.size),
            color: run.color.unwrap_or(base.color),
            bold: run.bold.unwrap_or(base.bold),
            italic: run.italic.unwrap_or(base.italic),
            underline: run.underline.unwrap_or(base.underline),
            strike: run.strike.unwrap_or(base.strike),
            highlight: run.highlight,
            position: run.position.unwrap_or_default(),
            link: run.link.as_deref().map(Rc::from),
        };
        let content = if let Some(name) = &run.variable {
            RunContent::Value(self.value(name, run.format.as_ref(), scope))
        } else if let Some(field) = run.field {
            match field {
                Field::PageNumber => RunContent::PageNumber,
                Field::PageCount => RunContent::PageCount,
                Field::EntryNumber => RunContent::Value(entry_number(scope)),
            }
        } else if let Some(image) = &run.image {
            RunContent::Picture(Rc::new(self.image(image, scope)))
        } else if let Some(barcode) = &run.barcode {
            RunContent::Picture(Rc::new(self.barcode(barcode, &look, scope)))
        } else if let Some(field) = &run.form_field {
            RunContent::Picture(Rc::new(self.form_field(field, &look, scope)))
        } else {
            let text = run.text.as_deref().unwrap_or_default();
            RunContent::Text(match has_tabs && text.contains('\t') {
                true => text.split('\t').map(printable).collect::<Vec<_>>().join("\t"),
                false => printable(text),
            })
        };
        Run { look, content }
    }

    fn value(&self, name: &str, format: Option<&ValueFormat>, scope: &Scope<'a>) -> Filled {
        let is_data = matches!(self.values, Values::Data(_));
        let fits = is_data || self.misuse(name, None, format, scope).is_none();
        let kind = find_input(&self.template.inputs, name).map(|found| found.input.kind);
        let (value, path) = self.look_up(name, scope);
        let text = value.zip(kind).and_then(|(value, kind)| Typed::read(value, kind));
        let text = text.map(|value| value.print(format, &self.template.language)).unwrap_or_default();
        let is_name = !is_data && (matches!(self.values, Values::Names) || text.trim().is_empty());
        Filled { text: if is_name { placeholder(name) } else { text }, path, fits }
    }
}

/// The number of the entry that something is repeated for. If there are several, that's the innermost.
fn entry_number(scope: &Scope) -> Filled {
    let entry = scope.0.last();
    Filled {
        text: entry.map_or(1, |entry| entry.number).to_string(),
        path: entry.map_or_else(|| "".into(), |entry| entry.path.clone()),
        fits: entry.is_some(),
    }
}

fn look_of(style: Option<&template::Style>) -> Look {
    let Some(style) = style else { return Look { size: 11.0, ..Look::default() } };
    Look {
        font: style.font.as_str().into(),
        size: style.size,
        color: style.color,
        bold: style.bold,
        italic: style.italic,
        underline: style.underline,
        strike: style.strike,
        ..Look::default()
    }
}

/// The look of a field that isn't part of a line of text.
fn field_look(own: &FieldLook, usual: Look) -> Look {
    Look {
        font: own.font.as_deref().map_or(usual.font, Rc::from),
        size: own.size.unwrap_or(usual.size),
        color: own.color.unwrap_or(usual.color),
        bold: own.bold.unwrap_or(usual.bold),
        italic: own.italic.unwrap_or(usual.italic),
        ..usual
    }
}

/// An image, barcode or field that isn't part of a line of text.
fn object(picture: Picture, place: &ObjectPlace) -> Object {
    let Picture { kind, width, height, alt, decorative } = picture;
    let &ObjectPlace { align, space_after, placement, .. } = place;
    let (kind, path) = (ObjectKind::Picture(kind), "".into());
    Object { kind, width, height, align, space_after, placement, alt, decorative, path, content: Vec::new() }
}

/// The start of a text that may be too long for somebody to listen to.
fn shortened(text: &str) -> String {
    const MOST: usize = 200;
    let short: String = text.chars().take(MOST).collect();
    if short.len() < text.len() { format!("{short}...") } else { short }
}

/// Whether a language is written from right to left.
fn is_language_from_right(language: &str) -> bool {
    let mut parts = language.split('-');
    let language = parts.next().unwrap_or_default().to_ascii_lowercase();
    let languages = ["ar", "ckb", "dv", "fa", "he", "iw", "ks", "ps", "sd", "syr", "ug", "ur", "yi"];
    languages.contains(&&*language) && !parts.any(|script| script.eq_ignore_ascii_case("latn"))
}

fn text_of(pieces: &[Filled]) -> String {
    pieces.iter().map(|piece| piece.text.as_str()).collect()
}

fn placeholder(name: &str) -> String {
    format!("{{{name}}}")
}

/// Whether there is a value for every variable. The name of a variable says nothing about what it will be replaced with.
fn has_all(words: &Words, values: &[Filled]) -> bool {
    let is_there =
        |(part, value): (&Part, &Filled)| part.variable.as_ref().is_none_or(|name| value.text != placeholder(name));
    words.0.iter().zip(values).all(is_there)
}

/// The template's own text with characters that can't be drawn turned into spaces. The length stays the same, because
/// the editor counts positions in it.
pub fn printable(text: &str) -> String {
    let replaced = |c: char| {
        (c.is_control() && c != '\n') || matches!(c, '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffc}'..='\u{ffff}')
    };
    if text.contains(replaced) { text.replace(replaced, " ") } else { text.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::tests::{orders, template};
    use serde_json::json;

    fn cell(content: Value) -> Value {
        json!({ "content": [{ "type": "paragraph", "content": content }] })
    }

    fn invoice() -> Template {
        let json = template(json!({
            "inputs": [
                { "name": "customer.name", "type": "text" }, { "name": "total", "type": "number" },
                { "name": "items", "type": "list", "fields": [{ "name": "what", "type": "text" }, { "name": "price", "type": "number" }] }
            ],
            "sample": { "customer": { "name": "Ada" }, "items": [{ "what": "Tea" }] },
            "body": [
                { "type": "paragraph", "content": [{ "text": "For\t" }, { "variable": "customer.name", "bold": true }, { "text": ": " }, { "variable": "total" }] },
                { "type": "table", "columns": [2, 1], "rows": [{ "repeat": "items", "cells": [cell(json!([{ "variable": "items.what" }])), cell(json!([{ "variable": "items.price" }]))] }] }
            ]
        }));
        Template::parse(&json).unwrap()
    }

    fn text(p: &Paragraph) -> String {
        p.runs
            .iter()
            .map(|r| match &r.content {
                RunContent::Text(text) | RunContent::Value(Filled { text, .. }) => text.clone(),
                RunContent::PageNumber | RunContent::PageCount => format!("{:?}", r.content),
                RunContent::Picture(picture) => match &picture.kind {
                    PictureKind::Image(image) => image.file.as_deref().unwrap_or("-").to_string(),
                    PictureKind::Barcode(barcode) => barcode.symbol.as_ref().map_or("-", |s| &s.text).to_string(),
                    PictureKind::Field(field) if field.kind.has_state() => format!("{} {}", field.name, field.is_on),
                    PictureKind::Field(field) => format!("{}={}", field.name, text_of(&field.text)),
                },
            })
            .collect()
    }

    fn all_text(blocks: &[Block]) -> Vec<String> {
        blocks
            .iter()
            .flat_map(|b| match b {
                Block::Paragraph(p) => vec![text(p)],
                Block::Table(t) => t
                    .rows
                    .iter()
                    .map(|r| r.cells.iter().flat_map(|c| &c.content).map(text).collect::<Vec<_>>().join(" | "))
                    .collect(),
                Block::Object(o) => o.content.iter().map(text).collect(),
                Block::PageBreak => vec!["---".into()],
                Block::PdfPage(page) => {
                    page.frames.iter().flatten().flat_map(|frame| all_text(&frame.content)).collect()
                }
            })
            .collect()
    }

    #[test]
    fn fills_in_data_and_repeats_rows() {
        let t = invoice();
        let data = json!({ "customer": { "name": "Zoë" }, "total": 12.50, "items": [{ "what": "Tea", "price": "2.10" }, { "what": "Cake" }] });
        let filled = Filler::new(&t, Values::Data(&data)).blocks(&t.body, "body");
        assert_eq!(all_text(&filled), ["For Zoë: 12.5", "Tea | 2.10", "Cake | "]);
        let Block::Table(table) = &filled[1] else { panic!() };
        let RunContent::Value(Filled { path, .. }) = &table.rows[1].cells[0].content[0].runs[0].content else {
            panic!()
        };
        assert_eq!(&**path, "items[1].what");
        let Block::Paragraph(p) = &filled[0] else { panic!() };
        assert!(p.runs[1].look.bold && !p.runs[0].look.bold);
    }

    #[test]
    fn shows_samples_or_names_in_the_editor() {
        let t = invoice();
        assert_eq!(
            all_text(&Filler::new(&t, Values::Sample).blocks(&t.body, "body")),
            ["For Ada: {total}", "Tea | {items.price}"]
        );
        assert_eq!(
            all_text(&Filler::new(&t, Values::Names).blocks(&t.body, "body")),
            ["For {customer.name}: {total}", "{items.what} | {items.price}"]
        );
    }

    /// The text of a barcode, what it is to somebody who can't see it, and what's wrong with it.
    fn barcode(t: &Template, values: Values) -> (Option<String>, Option<String>, Option<String>, Vec<Problem>) {
        let filler = Filler::new(t, values);
        let Block::Object(object) = &filler.blocks(&t.body, "body")[0] else { panic!() };
        let ObjectKind::Picture(PictureKind::Barcode(barcode)) = &object.kind else { panic!() };
        assert_eq!(object.decorative, barcode.symbol.is_none());
        let text = barcode.symbol.as_ref().map(|symbol| symbol.text.clone());
        (text, object.alt.as_ref().map(|alt| alt.to_string()), barcode.problem.clone(), filler.problems.take())
    }

    #[test]
    fn makes_barcodes_from_text_and_data() {
        let with = |kind: &str, content: Value, sample: &str| {
            let json = template(json!({
                "inputs": [{ "name": "code", "type": "text" }],
                "sample": { "code": sample },
                "body": [{ "type": "barcode", "kind": kind, "width": 90, "height": 40, "content": content }]
            }));
            Template::parse(&json).unwrap()
        };
        let variable = json!([{ "variable": "code" }]);
        let some = |text: &str| Some(text.to_string());
        let link = with("qr", json!([{ "text": "https://a.example/" }, { "variable": "code" }]), "7");
        let data = |code: &str| json!({ "code": code });
        let filled = barcode(&link, Values::Data(&data("42")));
        assert_eq!(filled, (some("https://a.example/42"), some("QR code: https://a.example/42"), None, vec![]));
        assert_eq!(barcode(&link, Values::Sample).0, some("https://a.example/7"));
        assert_eq!(barcode(&link, Values::Names).0, some("https://a.example/{code}"));

        let ean = with("ean-13", variable.clone(), "123");
        let empty = barcode(&ean, Values::Data(&data(" ")));
        assert_eq!(empty, (None, None, None, vec![]), "optional data can be missing");
        let (text, _, problem, problems) = barcode(&ean, Values::Data(&data("123")));
        let message = "The EAN-13 barcode with code must have 13 digits, not \"123\"";
        assert_eq!((text, problem, problems), (None, None, vec![Problem::new("code", "bad-barcode", message)]));

        // The editor has an example in its place.
        let (text, _, problem, problems) = barcode(&ean, Values::Sample);
        let message = some("The EAN-13 barcode must have 13 digits, not \"123\"");
        assert_eq!((text, problem, problems), (some("123"), message, vec![]));
        let (text, _, problem, _) = barcode(&ean, Values::Names);
        assert_eq!((text, problem), (some("{code}"), None), "a name says nothing about the value");
        let (_, _, problem, _) = barcode(&with("qr", json!([]), ""), Values::Sample);
        assert_eq!(problem, some("The QR code has no content"));
        let mut unknown = ean;
        unknown.inputs.clear();
        assert_eq!(barcode(&unknown, Values::Sample).2, some("There is no input called code"));
    }

    /// Fills in a body for the inputs of [`orders`].
    fn filled(body: Value, data: Value) -> Vec<String> {
        let json = template(json!({ "version": 4, "inputs": orders(), "body": body }));
        let t = Template::parse(&json).unwrap_or_else(|error| panic!("{error}"));
        all_text(&Filler::new(&t, Values::Data(&data)).blocks(&t.body, "body"))
    }

    fn paragraph(content: Value) -> Value {
        json!({ "type": "paragraph", "content": content })
    }

    fn some_orders() -> Value {
        json!({ "paid": true, "orders": [
            { "number": "A", "items": [{ "price": 1 }, { "price": 25 }] },
            { "number": "B" },
            { "number": "C", "items": [{ "price": 30 }] }
        ] })
    }

    #[test]
    fn repeats_sections() {
        let section = |list: &str, parts: Value, content: Value| {
            let mut section = json!({ "type": "section", "repeat": list, "content": content });
            section.as_object_mut().unwrap().extend(parts.as_object().unwrap().clone());
            section
        };
        let number = json!({ "field": "entry-number" });
        let head = paragraph(json!([number, { "text": ". order " }, { "variable": "orders.number" }]));
        let item = paragraph(json!([number, { "text": ": " }, { "variable": "orders.items.price" }]));
        let items = section("orders.items", json!({}), json!([item]));
        assert_eq!(
            filled(json!([section("orders", json!({ "newPage": true }), json!([head, items]))]), some_orders()),
            ["1. order A", "1: 1", "2: 25", "---", "2. order B", "---", "3. order C", "1: 30"]
        );
        // The entries of all orders are one list, and it's known which order each belongs to.
        let item = paragraph(
            json!([number, { "text": ": " }, { "variable": "orders.number" }, { "variable": "orders.items.price" }]),
        );
        assert_eq!(
            filled(json!([section("orders.items", json!({}), json!([item]))]), some_orders()),
            ["1: A1", "2: A25", "3: C30"]
        );
        // What isn't shown isn't counted, and doesn't start a page.
        let when = json!({ "when": { "all": [{ "input": "orders.items", "is": "given" }] }, "newPage": true });
        assert_eq!(
            filled(json!([section("orders", when, json!([head]))]), some_orders()),
            ["1. order A", "---", "2. order C"]
        );
        assert_eq!(filled(json!([section("orders", json!({}), json!([head]))]), json!({})), [""; 0]);
        // A page doesn't end twice.
        let ended = json!([head, { "type": "page-break" }]);
        assert_eq!(
            filled(json!([section("orders", json!({ "newPage": true }), ended)]), some_orders()),
            ["1. order A", "---", "2. order B", "---", "3. order C", "---"]
        );
    }

    #[test]
    fn repeats_rows_together() {
        let cells = |content: Value| json!([cell(content)]);
        let row = |list: &str, content: Value| json!({ "repeat": list, "cells": cells(content) });
        let table = |rows: Value| json!([{ "type": "table", "columns": [1], "headerRows": 1, "rows": rows }]);
        let head = json!({ "cells": cells(json!([{ "text": "head" }])) });
        let (order, item) = (json!([{ "variable": "orders.number" }]), json!([{ "variable": "orders.items.price" }]));
        let total = json!([{ "text": "total " }, { "variable": "orders.number" }]);
        assert_eq!(
            filled(
                table(json!([
                    head,
                    row("orders", order.clone()),
                    row("orders.items", item.clone()),
                    row("orders", total)
                ])),
                some_orders()
            ),
            ["head", "A", "1", "25", "total A", "B", "total B", "C", "30", "total C"]
        );
        // Another list or a row that doesn't repeat ends the group.
        let plain = json!({ "cells": cells(json!([{ "text": "-" }])) });
        let rows = json!([head, row("orders", order.clone()), plain, row("orders", order), row("orders.items", item)]);
        assert_eq!(filled(table(rows), some_orders()), ["head", "A", "B", "C", "-", "A", "1", "25", "B", "C", "30"]);
    }

    #[test]
    fn colours_take_turns_among_the_rows_that_are_shown() {
        let of = |y: f32| json!({ "y": y, "height": 10 });
        let row = json!({ "repeat": "orders.items", "original": of(1.0), "alternate": of(2.0), "cells": [{}],
            "when": { "all": [{ "input": "orders.items.price", "is": "more-than", "value": 5 }] } });
        let frame = json!({ "x": 0, "y": 0, "width": 50, "height": 50, "content": [{ "type": "table", "columns": [1], "rows": [row] }] });
        let page = json!({ "type": "pdf-page", "source": "pdf/a.pdf", "page": 0, "width": 100, "height": 100, "frames": [frame] });
        let t = Template::parse(&template(json!({ "inputs": orders(), "body": [page] }))).unwrap();
        let prices = |prices: &[i32]| prices.iter().map(|price| json!({ "price": price })).collect::<Vec<_>>();
        let data = json!({ "orders": [{ "items": prices(&[9, 1, 8]) }, { "items": prices(&[7, 6]) }] });
        let blocks = Filler::new(&t, Values::Data(&data)).blocks(&t.body, "body");
        let Block::PdfPage(page) = &blocks[0] else { panic!() };
        let Block::Table(table) = &page.frames.as_ref().unwrap()[0].content[0] else { panic!() };
        let heights: Vec<f32> = table.rows.iter().map(|row| row.original.as_ref().unwrap().y).collect();
        assert_eq!(heights, [1.0, 2.0, 1.0, 2.0]);
    }

    #[test]
    fn shows_only_what_has_its_condition_met() {
        let paid = |is: &str| json!({ "all": [{ "input": "paid", "is": is }] });
        let with = |mut value: Value, is: &str| {
            value["when"] = paid(is);
            value
        };
        let text = |text: &str| json!({ "text": text });
        let paragraphs = json!([
            with(paragraph(json!([text("yes")])), "yes"),
            with(paragraph(json!([text("no")])), "no"),
            paragraph(json!([text("a "), with(text("yes"), "yes"), with(text("no"), "no")])),
            // Nothing is left of this one, but the one below was empty from the start.
            paragraph(json!([text(" "), with(text("no"), "no")])),
            paragraph(json!([])),
            with(json!({ "type": "page-break" }), "yes"),
            with(json!({ "type": "page-break" }), "no"),
        ]);
        assert_eq!(filled(paragraphs.clone(), json!({ "paid": true })), ["yes", "a yes", "", "---"]);
        assert_eq!(filled(paragraphs, json!({})), ["no", "a no", " no", "", "---"]);

        let row = |content: Value| json!({ "cells": [{ "content": content }] });
        let table = json!([{ "type": "table", "columns": [1], "headerRows": 2, "rows": [
            with(row(json!([paragraph(json!([text("head 1")]))])), "no"),
            row(json!([paragraph(json!([text("head 2")]))])),
            row(json!([with(paragraph(json!([text("no")])), "no"), paragraph(json!([with(text("no"), "no")]))]))
        ] }]);
        assert_eq!(filled(table.clone(), json!({ "paid": true })), ["head 2", ""], "a cell keeps an empty line");
        let t = Template::parse(&template(json!({ "inputs": orders(), "body": table }))).unwrap();
        let blocks = Filler::new(&t, Values::Data(&json!({ "paid": true }))).blocks(&t.body, "body");
        let Block::Table(table) = &blocks[0] else { panic!() };
        assert_eq!((table.header_rows, table.rows.len()), (1, 2));

        // The editor shows everything.
        let blocks = Filler::new(&t, Values::Sample).blocks(&t.body, "body");
        assert_eq!(all_text(&blocks), ["head 1", "head 2", "no | no"]);
    }

    #[test]
    fn lines_from_a_pdf_move_when_text_before_them_is_hidden() {
        let line =
            |from: usize, to: usize| json!({ "from": from, "to": to, "x": 0, "width": 10, "y": 10, "pieces": [from] });
        let hidden = json!({ "text": "é😀", "when": { "all": [{ "input": "paid", "is": "yes" }] } });
        let page = json!({ "type": "pdf-page", "source": "pdf/a.pdf", "page": 0, "width": 100, "height": 100, "frames": [
            { "x": 0, "y": 0, "width": 50, "height": 50, "content": [{ "type": "paragraph", "lineHeight": 12,
              "content": [{ "text": "one " }, hidden, { "text": "two" }, hidden, { "text": "three" }],
              "original": { "y": 0, "height": 24, "lines": [line(0, 4), line(7, 10), line(13, 18)] } }] }
        ] });
        let t = Template::parse(&template(json!({ "inputs": orders(), "body": [page] }))).unwrap();
        let lines = |paid: bool| -> Vec<(usize, usize)> {
            let blocks = Filler::new(&t, Values::Data(&json!({ "paid": paid }))).blocks(&t.body, "body");
            let Block::PdfPage(page) = &blocks[0] else { panic!() };
            let Block::Paragraph(p) = &page.frames.as_ref().unwrap()[0].content[0] else { panic!() };
            p.original.as_ref().unwrap().lines.iter().map(|line| (line.from, line.to)).collect()
        };
        assert_eq!(lines(true), [(0, 4), (7, 10), (13, 18)]);
        assert_eq!(lines(false), [(0, 4), (4, 7), (7, 12)]);
    }

    #[test]
    fn takes_images_from_the_data() {
        let photo = json!({ "image": { "variable": "orders.items.photo", "width": 5, "height": 5 } });
        let body = json!([
            { "type": "image", "variable": "logo", "width": 20, "height": 10, "fit": "cover" },
            { "type": "table", "columns": [1], "rows": [{ "repeat": "orders.items", "cells": [cell(json!([photo]))] }] }
        ]);
        let json = template(json!({ "inputs": orders(), "body": body, "sample": { "logo": "images/logo.png" } }));
        let t = Template::parse(&json).unwrap();
        let image = |values: Values| -> Image {
            let blocks = Filler::new(&t, values).blocks(&t.body, "body");
            let Block::Object(Object { kind: ObjectKind::Picture(PictureKind::Image(image)), decorative, .. }) =
                &blocks[0]
            else {
                panic!()
            };
            assert_eq!(*decorative, image.file.is_none(), "nobody has to describe an image that isn't there");
            image.clone()
        };
        let data = json!({ "logo": "data/1.png", "orders": [{ "items": [{ "photo": "data/2.jpg" }, {}] }] });
        assert_eq!(all_text(&Filler::new(&t, Values::Data(&data)).blocks(&t.body, "body")), ["data/2.jpg", "-"]);
        let logo = image(Values::Data(&data));
        assert_eq!((logo.file.as_deref(), logo.fit, logo.problem), (Some("data/1.png"), Fit::Cover, None));
        assert_eq!(image(Values::Data(&json!({}))).file, None);
        assert_eq!(image(Values::Sample).file.as_deref(), Some("images/logo.png"));
        let named = image(Values::Names);
        assert_eq!((named.file, named.input.as_deref()), (None, Some("logo")));
    }

    type Found = (Vec<FormField>, Vec<Problem>);

    #[test]
    fn fills_in_fields() {
        let field = |field: Value| {
            let mut all = json!({ "name": "a", "width": 90, "height": 18 });
            all.as_object_mut().unwrap().extend(field.as_object().unwrap().clone());
            json!({ "formField": all })
        };
        let body = |fields: Value| json!([{ "type": "paragraph", "content": fields }]);
        let of = |fields: Value, values: &dyn Fn(&Template) -> Found| {
            let mut inputs = orders();
            inputs.as_array_mut().unwrap().push(json!({ "name": "note", "type": "text" }));
            let sample = json!({ "orders": [{ "number": "A-1" }] });
            let json = template(json!({ "version": 5, "inputs": inputs, "sample": sample, "body": fields }));
            values(&Template::parse(&json).unwrap_or_else(|error| panic!("{error}")))
        };
        let fields = |t: &Template, values: Values| {
            let filler = Filler::new(t, values);
            let mut fields = Vec::new();
            for block in filler.blocks(&t.body, "body") {
                let Block::Paragraph(p) = block else { panic!() };
                for run in &p.runs {
                    let RunContent::Picture(picture) = &run.content else { panic!() };
                    let PictureKind::Field(field) = &picture.kind else { panic!() };
                    fields.push((**field).clone());
                }
            }
            (fields, filler.problems.take())
        };
        let with = |all: Value, data: Value| of(all, &|t| fields(t, Values::Data(&data)));

        // The place in the data is kept, so that a problem with a letter can be found.
        let text = json!({ "kind": "text", "value": [{ "text": "No.\u{7} " }, { "variable": "note" }], "label": " " });
        let (found, problems) = with(body(json!([field(text)])), json!({ "note": "1\n2" }));
        assert_eq!((&*found[0].value, found[0].label.clone(), problems.len()), ("No. 1 2", None, 0));
        assert_eq!(found[0].text.iter().map(|piece| &*piece.path).collect::<Vec<_>>(), ["", "note"]);
        let text = json!({ "kind": "text", "multiline": true, "value": [{ "variable": "note" }], "maxLength": 4 });
        let (found, problems) = with(body(json!([field(text.clone())])), json!({ "note": "1\n2" }));
        assert_eq!((&*found[0].value, problems.len()), ("1\n2", 0));
        let (_, problems) = with(body(json!([field(text)])), json!({ "note": "12345" }));
        let message = "The text for the field a is 5 characters long, but it can only have 4";
        assert_eq!(problems, [Problem::new("note", "bad-value", message)]);

        // A dropdown takes the text of an option as well as its value.
        let options = json!([{ "text": "Germany", "value": "DE" }, "Any\nother\u{7}"]);
        let country =
            json!([field(json!({ "kind": "dropdown", "options": options, "value": [{ "variable": "note" }] }))]);
        let choices =
            [("DE", "DE", "Germany"), ("Germany", "DE", "Germany"), ("Any\u{2028}other", "Any other", "Any other")];
        for (given, value, text) in choices {
            let (found, problems) = with(body(country.clone()), json!({ "note": given }));
            assert_eq!((&*found[0].value, &*text_of(&found[0].text), problems.len()), (value, text, 0));
        }
        let (_, problems) = with(body(country.clone()), json!({ "note": "Italy" }));
        let message = "\"Italy\" isn't one of the options of the field a";
        assert_eq!(problems, [Problem::new("note", "bad-value", message)]);
        assert!(with(body(country.clone()), json!({})).1.is_empty(), "nothing has to be chosen");
        let (found, _) = of(body(country), &|t| fields(t, Values::Names));
        assert_eq!((&*found[0].value, &found[0].problem), ("{note}", &None));

        // Borders stay inside of their fields, however thick they are.
        let border = json!({ "color": "#7F8A99", "width": 4.5 });
        let normal = field(json!({ "kind": "text", "border": border }));
        let narrow = field(json!({ "kind": "text", "border": border, "width": 2 }));
        let (found, _) = with(body(json!([normal, narrow])), json!({}));
        let widths: Vec<f32> = found.iter().map(|field| field.border.unwrap().width).collect();
        assert_eq!(widths, [4.5, 1.0]);

        // Ticks and labels come from the data, too. In something that repeats, each entry has a field of its own.
        let paid = json!({ "all": [{ "input": "orders.number", "is": "equal-to", "value": "B" }] });
        let label = json!([{ "text": "Order " }, { "variable": "orders.number" }]);
        let tick = field(json!({ "kind": "checkbox", "checked": paid, "label": label }));
        let shown = json!({ "all": [{ "input": "orders.number", "is": "not-equal-to", "value": "A" }] });
        let section = json!([{ "type": "section", "repeat": "orders", "when": shown, "content": body(json!([tick])) }]);
        let numbers = json!({ "orders": [{ "number": "A" }, { "number": "B" }, { "number": "C" }] });
        let (found, _) = with(section.clone(), numbers);
        let found: Vec<_> = found.iter().map(|f| (&*f.name, f.is_on, f.label.as_deref().unwrap())).collect();
        assert_eq!(found, [("a.2", true, "Order B"), ("a.3", false, "Order C")], "names count all entries");
        let (found, _) = of(section, &|t| fields(t, Values::Sample));
        assert_eq!((&*found[0].name, found[0].label.as_deref()), ("a", Some("Order A-1")));

        // Text starts on the right if it's Arabic or Hebrew, or if the label is. In an empty field, the language counts.
        let side = |label: &str, value: &str, language: &str| {
            let text = field(json!({ "kind": "text", "label": label, "value": value }));
            let mut t = Template::parse(&template(json!({ "version": 5, "body": body(json!([text])) }))).unwrap();
            t.language = language.into();
            fields(&t, Values::Data(&json!({}))).0[0].is_rtl
        };
        assert!(side("Name", "\u{5d0}", "en") && side("\u{645}", "", "en") && side("1", "2", "he-IL"));
        assert!(!side("\u{645}", "Ada", "ar") && !side("Name", "", "ar") && !side("", "", "az-Latn"));
    }

    #[test]
    fn the_editor_explains_what_does_not_work() {
        let mut t = Template::parse(&template(json!({
            "inputs": orders(),
            "sample": { "due": "2026-12-24", "orders": [{ "number": "A" }, { "number": "B" }] },
        })))
        .unwrap();
        let date = json!({ "type": "date", "pattern": "d.M." });
        let content = json!([
            { "variable": "due", "format": date }, { "variable": "due", "format": { "type": "number" } }, { "variable": "paid", "format": date },
            { "variable": "orders.number" }, { "variable": "logo" }, { "variable": "name" }, { "field": "entry-number" }
        ]);
        t.body = serde_json::from_value(json!([paragraph(content.clone())])).unwrap();
        let values = |t: &Template| -> Vec<(String, bool)> {
            let blocks = Filler::new(t, Values::Sample).blocks(&t.body, "");
            let Block::Paragraph(p) = &blocks[0] else { panic!() };
            let value = |run: &Run| match &run.content {
                RunContent::Value(filled) => (filled.text.clone(), filled.fits),
                _ => panic!(),
            };
            p.runs.iter().map(value).collect()
        };
        let owned = |texts: [(&str, bool); 7]| texts.map(|(text, fits)| (text.to_string(), fits));
        assert_eq!(
            values(&t),
            owned([
                ("24.12.", true),
                ("2026-12-24", false),
                ("{paid}", false),
                ("A", false),
                ("{logo}", false),
                ("{name}", false),
                ("1", false)
            ])
        );
        t.body =
            serde_json::from_value(json!([{ "type": "section", "repeat": "orders", "content": [paragraph(content)] }]))
                .unwrap();
        assert_eq!(
            values(&t)[3..],
            owned([("", true), ("", true), ("", true), ("A", true), ("{logo}", false), ("{name}", false), ("1", true)])
                [3..]
        );

        let image = |name: &str| -> Option<String> {
            let image = json!({ "type": "image", "variable": name, "width": 5, "height": 5 });
            let blocks: Vec<template::Block> = serde_json::from_value(json!([image])).unwrap();
            let blocks = Filler::new(&t, Values::Sample).blocks(&blocks, "");
            let Block::Object(Object { kind: ObjectKind::Picture(PictureKind::Image(image)), .. }) = &blocks[0] else {
                panic!()
            };
            image.problem.clone()
        };
        assert_eq!(image("logo"), None);
        assert_eq!(image("due").as_deref(), Some("due doesn't work here, because it's a date"));
        assert_eq!(
            image("orders.items.photo").as_deref(),
            Some("orders.items.photo only works in a table row or section that repeats for orders.items")
        );
        assert_eq!(image("name").as_deref(), Some("There is no input called name"));
    }

    #[test]
    fn keeps_the_exact_digits_of_numbers() {
        let t = invoice();
        let data: Value =
            serde_json::from_str(r#"{"customer":{"name":"A"},"total":12345678901234567890.120}"#).unwrap();
        assert_eq!(
            all_text(&Filler::new(&t, Values::Data(&data)).blocks(&t.body, "body"))[0],
            "For A: 12345678901234567890.120"
        );
    }
}
