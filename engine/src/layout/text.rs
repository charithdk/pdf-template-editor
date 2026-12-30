//! One paragraph: shaping, line breaks, and the glyphs of each line.

use super::lists::Numbering;
use super::page::Rect;
use super::pictures::{Caption, depth, fit};
use super::tabs::{self, Tabs};
use crate::content::{Filled, Format, Look, Paragraph, Picture, PictureKind, Run, RunContent, Stops};
use crate::fonts::{Fonts, style, weight};
use crate::template::{Align, ListKind, Original, OriginalLine, PageNumbering, Position};
use parley::layout::{BreakLines, BreakReason};
use parley::style::{FontFamily, FontFamilyName, OverflowWrap, StyleProperty};
use parley::{Alignment, BaseDirection, IndentOptions, InlineBox, Layout, LineHeight, TextWrapMode, VerticalAlign};
use serde::Serialize;
use skrifa::MetadataProvider;
use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;
use std::rc::Rc;

/// How large superscript and subscript are, as a share of the usual size.
const SMALL: f32 = 0.65;
/// How much further in the text of a list is on each level, as in Word.
const LEVEL_INDENT: f32 = 36.0;
/// How far a number or bullet starts before the text, and the least distance between the two.
const LABEL_WIDTH: f32 = 18.0;
const LABEL_GAP: f32 = 4.0;
/// Indents leave at least this much of a line for text.
const MIN_LINE: f32 = 36.0;
/// How much of an exact line height is above the line that the letters stand on.
const ABOVE_BASELINE: f32 = 0.8;
/// Stands for pictures and tabs in the text.
const OBJECT: char = '\u{fffc}';
/// Signs that nobody sees. They say that text runs from left to right, or from right to left.
const DIRECTIONS: [char; 2] = ['\u{200e}', '\u{200f}'];

/// What travels with each letter through the layout.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Brush {
    pub color: [u8; 3],
    pub highlight: Option<[u8; 3]>,
    pub underline: bool,
    pub strike: bool,
    /// How far the letter stands above the line, in points. Not 0 for superscript and subscript.
    pub raise: f32,
    /// 0 for no link, otherwise one more than the position in [`TextBlock::links`].
    pub link: u16,
    /// 0 for ordinary text, otherwise one more than the position in [`TextBlock::pieces`]. Marks variables, page numbers,
    /// pictures and tabs.
    pub chip: u16,
}

/// A paragraph that has been broken into lines.
#[derive(Clone)]
pub struct TextBlock {
    /// Never used twice, so the editor can tell whether it has already drawn a line.
    pub id: u32,
    pub layout: Layout<Brush>,
    pub text: String,
    pub pieces: Vec<Piece>,
    pub links: Vec<Link>,
    pub format: Format,
    /// Where the lines start, from the left edge of the space for the paragraph.
    pub left: f32,
    /// How far in the paragraph is on the side where lines start.
    indent: f32,
    pub lines: Vec<Line>,
    pub has_highlights: bool,
    /// How a number or bullet in front of the paragraph looks.
    label_look: Look,
    /// Where it starts, counted from the text, if that's the same for every number.
    label_start: Option<f32>,
    /// The lines in an existing PDF that [`Line::original`] counts.
    pub original: Option<Rc<Original>>,
    /// `None` if there are no tabs in it.
    pub tabs: Option<Tabs>,
    /// What it was made from, if that's still needed.
    recipe: Option<Rc<Recipe>>,
}

/// Everything that the look of a paragraph depends on, apart from the fonts.
#[derive(Debug, Clone, PartialEq)]
struct Recipe {
    paragraph: Paragraph,
    width: f32,
    numbers: PageNumbers,
    direction: BaseDirection,
    max_height: f32,
}

impl Recipe {
    /// The same for the same text. It doesn't have to be different for others.
    fn key(&self) -> u64 {
        let text = self.paragraph.runs.iter().map(|run| match &run.content {
            RunContent::Text(text) | RunContent::Value(Filled { text, .. }) => text.as_bytes(),
            RunContent::PageNumber | RunContent::PageCount | RunContent::Picture(_) => &[],
        });
        let hash = |hash: u64, byte: &u8| (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        text.flatten().fold(0xcbf2_9ce4_8422_2325, hash)
    }
}

/// The paragraphs of a block that somebody is changing. Most of them stay the same, and don't have to be shaped again.
#[derive(Default)]
pub struct Known(RefCell<BTreeMap<u64, Vec<Rc<TextBlock>>>>);

impl Known {
    pub fn add(&self, block: &Rc<TextBlock>) {
        if let Some(recipe) = &block.recipe {
            self.0.borrow_mut().entry(recipe.key()).or_default().push(block.clone());
        }
    }

    /// Hands out every paragraph only once, because no two on a page have the same number.
    fn take(&self, recipe: &Recipe) -> Option<Rc<TextBlock>> {
        let mut known = self.0.borrow_mut();
        let same = known.get_mut(&recipe.key())?;
        let index = same.iter().position(|block| block.recipe.as_deref() == Some(recipe))?;
        Some(same.remove(index))
    }
}

/// The number or bullet in front of a paragraph.
pub struct Label {
    /// What the template asks for, even if no font has it.
    asked: String,
    pub block: Rc<TextBlock>,
}

/// Where a line is, from the left edge of the lines and the top of the paragraph.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Line {
    pub top: f32,
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    /// Where the letters stand.
    pub baseline: f32,
    /// Where the first letter starts.
    pub start: f32,
    /// How much wider the text is than the font says. Only lines from an existing PDF have something else than 1.
    pub stretch: f32,
    /// Which line of an existing PDF this is. It's taken from there, and not drawn anew.
    pub original: Option<usize>,
}

impl Line {
    /// A line whose text is still unknown.
    pub fn new(top: f32, bottom: f32, left: f32, right: f32) -> Line {
        Line { top, bottom, left, right, baseline: bottom, start: left, stretch: 1.0, original: None }
    }
}

/// Links positions as the editor counts them to bytes of [`TextBlock::text`]. The editor counts UTF-16 units, and a
/// variable, page number, picture or tab as one, whatever it shows.
#[derive(Clone)]
pub struct Piece {
    pub start: usize,
    pub bytes: Range<usize>,
    pub kind: PieceKind,
    /// The number of its run in the paragraph. Text with tabs is in several pieces.
    pub run: usize,
    /// Where the text came from in the data.
    pub path: Option<Rc<str>>,
    pub picture: Option<Rc<ShapedPicture>>,
}

/// An image, barcode or field in a line of text, as large as it is on the page.
#[derive(Clone)]
pub struct ShapedPicture {
    pub kind: PictureKind,
    pub width: f32,
    pub height: f32,
    /// How far it reaches below the line that the letters stand on. Below zero, it's above that.
    pub depth: f32,
    pub alt: Option<Rc<str>>,
    pub decorative: bool,
    /// The text below a barcode or in a field.
    pub caption: Option<Caption>,
}

impl ShapedPicture {
    /// From the top edge to the line that the letters stand on.
    pub fn ascent(&self) -> f32 {
        self.height - self.depth
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PieceKind {
    Text,
    Variable,
    /// A variable that isn't among the inputs, or that doesn't work where it is.
    Problem,
    /// The page number or the number of pages.
    Field,
    Picture,
    Tab,
}

impl Piece {
    /// Variables, page numbers, pictures and tabs are one thing to the editor, whatever text they show.
    pub fn is_atom(&self) -> bool {
        self.kind != PieceKind::Text
    }

    /// The number of positions in it.
    fn length(&self, text: &str) -> usize {
        if self.is_atom() { 1 } else { text[self.bytes.clone()].encode_utf16().count() }
    }
}

#[derive(Debug, Clone)]
pub struct Link {
    pub address: Rc<str>,
    pub bytes: Range<usize>,
}

/// The current page and the number of pages. The first one is page 1 here, whatever its number is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PageNumbers {
    pub page: usize,
    pub count: usize,
}

impl PageNumbers {
    /// For the body, where page numbers don't work.
    pub const NONE: PageNumbers = PageNumbers { page: 1, count: 1 };
}

/// What stays the same between paragraphs.
pub struct Shaper<'a> {
    pub fonts: &'a mut Fonts,
    pub fallback: &'a [String],
    /// The families that take the place of incomplete fonts from existing PDFs.
    pub substitutes: &'a BTreeMap<String, String>,
    pub numbering: PageNumbering,
    pub next_id: &'a Cell<u32>,
    /// Pictures in the text are never higher than this, so they fit on a page.
    pub max_height: f32,
    /// What has been shaped before. `None` if nothing will be shaped again.
    pub known: Option<&'a Known>,
}

/// A paragraph's text as one string, and what's where in it.
#[derive(Default)]
struct Source<'a> {
    text: String,
    /// Hyphens at which the line can't end.
    firm_hyphens: Vec<usize>,
    pieces: Vec<Piece>,
    links: Vec<Link>,
    /// How each of the pieces looks.
    spans: Vec<(Range<usize>, &'a Look, Brush)>,
    /// Text that stays on one line.
    together: Vec<Range<usize>>,
}

impl<'a> Source<'a> {
    fn add(&mut self, text: &str) {
        // Many fonts lack the hyphen at which lines don't end, as Word writes it. It looks the same as the usual one.
        for (i, part) in text.split('\u{2011}').enumerate() {
            if i > 0 {
                self.firm_hyphens.push(self.text.len());
                self.text.push('-');
            }
            self.text.push_str(part);
        }
    }

    /// Makes a piece of what has been added since the last one.
    fn finish(&mut self, (run, look): (usize, &'a Look), kind: PieceKind, path: Option<Rc<str>>) -> &mut Piece {
        let (start, from) =
            self.pieces.last().map_or((0, 0), |piece| (piece.start + piece.length(&self.text), piece.bytes.end));
        let bytes = from..self.text.len();
        let mut brush = Brush {
            color: look.color.0,
            highlight: look.highlight.map(|color| color.0),
            underline: look.underline,
            strike: look.strike,
            raise: look.size * raise(look.position),
            ..Brush::default()
        };
        if let Some(address) = look.link.as_ref().filter(|_| !bytes.is_empty()) {
            // A link that continues in the next run, for example because part of it is bold, stays one link.
            match self.links.last_mut() {
                Some(last) if last.address == *address && last.bytes.end == bytes.start => last.bytes.end = bytes.end,
                _ => self.links.push(Link { address: address.clone(), bytes: bytes.clone() }),
            }
            brush.link = self.links.len() as u16;
        }
        let piece = Piece { start, bytes: bytes.clone(), kind, run, path, picture: None };
        if piece.is_atom() {
            brush.chip = (self.pieces.len() + 1).min(u16::MAX as usize) as u16;
        }
        self.spans.push((bytes, look, brush));
        self.pieces.push(piece);
        self.pieces.last_mut().expect("there is one now")
    }

    fn has_tabs(&self) -> bool {
        self.pieces.iter().any(|piece| piece.kind == PieceKind::Tab)
    }
}

pub fn new_id(next_id: &Cell<u32>) -> u32 {
    next_id.set(next_id.get() + 1);
    next_id.get()
}

impl Shaper<'_> {
    pub fn reborrow(&mut self) -> Shaper<'_> {
        Shaper { fonts: self.fonts, ..*self }
    }

    /// Breaks a paragraph into lines, in a space with the given width.
    pub fn shape(&mut self, paragraph: &Paragraph, width: f32, numbers: PageNumbers) -> Rc<TextBlock> {
        self.shape_as(paragraph, width, numbers, BaseDirection::Auto)
    }

    /// The number or bullet of the next paragraph. `previous` is the one it has had so far, which stays if it's still
    /// right. If no font has a bullet, a common one takes its place.
    pub fn label(
        &mut self,
        numbering: &mut Numbering,
        block: &TextBlock,
        previous: Option<&Rc<Label>>,
    ) -> Option<Rc<Label>> {
        let item = block.format.list.as_ref();
        let text = numbering.next(item, block.format.role)?;
        if let Some(previous) = previous.filter(|label| label.asked == text) {
            return Some(previous.clone());
        }
        let direction = if block.is_rtl() { BaseDirection::Rtl } else { BaseDirection::Ltr };
        let content = |text: &str| RunContent::Text(text.to_string());
        let mut label = self.shape_line(&block.label_look, content(&text), direction);
        for other in ["•", "-"].iter().filter(|_| item.is_some_and(|item| item.kind == ListKind::Bullet)) {
            if label.glyphs(self.fonts, 0).glyphs.iter().all(|glyph| glyph.id != 0) {
                break;
            }
            label = self.shape_line(&block.label_look, content(other), direction);
        }
        Some(Rc::new(Label { asked: text, block: label }))
    }

    /// Shapes a paragraph together with its number or bullet. If that isn't the one it has in the PDF that it comes from,
    /// the first line can't be taken from there.
    pub fn shape_entry(
        &mut self,
        numbering: &mut Numbering,
        paragraph: &Paragraph,
        width: f32,
        numbers: PageNumbers,
    ) -> (Rc<TextBlock>, Option<Rc<Label>>) {
        let block = self.shape(paragraph, width, numbers);
        let label = self.label(numbering, &block, None);
        let Some(original) = paragraph.original.as_ref().filter(|_| block.lines[0].original.is_some()) else {
            return (block, label);
        };
        if original.label.as_ref() == label.as_ref().map(|label| &label.asked) {
            return (block, None);
        }
        let mut original = Original::clone(original);
        original.lines[0].pieces.clear();
        let paragraph = Paragraph { original: Some(Rc::new(original)), ..paragraph.clone() };
        (self.shape(&paragraph, width, numbers), label)
    }

    /// A single line of text.
    pub fn shape_line(&mut self, look: &Look, content: RunContent, direction: BaseDirection) -> Rc<TextBlock> {
        let run = Run { look: look.clone(), content };
        let paragraph = Paragraph { look: look.clone(), line_spacing: 1.0, runs: vec![run], ..Paragraph::default() };
        self.shape_as(&paragraph, f32::MAX, PageNumbers::NONE, direction)
    }

    pub fn shape_as(
        &mut self,
        paragraph: &Paragraph,
        width: f32,
        numbers: PageNumbers,
        direction: BaseDirection,
    ) -> Rc<TextBlock> {
        let max_height = self.max_height;
        let recipe = |_| Recipe { paragraph: paragraph.clone(), width, numbers, direction, max_height };
        let recipe = self.known.map(recipe);
        if let (Some(known), Some(recipe)) = (self.known, &recipe)
            && let Some(block) = known.take(recipe)
        {
            return block;
        }
        let mut indent = paragraph.indent;
        let mut label_start = None;
        (indent.start, indent.end) = (indent.start.max(0.0), indent.end.max(0.0));
        match (&paragraph.format.list, paragraph.line_height) {
            (Some(item), None) => {
                indent.start += LEVEL_INDENT * f32::from(item.level + 1);
                indent.first_line = 0.0;
            }
            // Here the indents say exactly where the text is, and the number is where the first line would start.
            (Some(_), Some(_)) => {
                label_start = Some(if indent.first_line < 0.0 { indent.first_line } else { -LABEL_WIDTH });
                indent.first_line = 0.0;
            }
            _ => {}
        }
        // However large the indents are, something of the line remains.
        let least = if paragraph.line_height.is_some() { 1.0 } else { MIN_LINE.min(width) };
        let (used, most) = (indent.start + indent.end, (width - least).max(0.0));
        if used > most {
            indent.start *= most / used;
            indent.end *= most / used;
        }
        let inner = width - indent.start - indent.end;
        indent.first_line = indent.first_line.min(inner - least.min(inner)).max(-indent.start);

        let mut source = self.source(paragraph, numbers, inner, None);
        let mut layout = self.build(paragraph, &source, direction);
        let tabs = source.has_tabs().then_some(Tabs {
            stops: paragraph.stops,
            width,
            inner,
            indent: indent.start,
            is_justified: paragraph.align == Align::Justify,
        });
        if tabs.is_some() {
            // So far, the layout only shows in which direction the text runs, and how wide its parts are.
            if source.text.contains(is_from_right) {
                let direction = if layout.is_rtl() { BaseDirection::Rtl } else { BaseDirection::Ltr };
                source = self.source(paragraph, numbers, inner, Some(direction));
                layout = self.build(paragraph, &source, direction);
            }
            if paragraph.stops == Stops::MiddleAndEnd {
                source.together = tabs::together(&mut layout, &source.text, inner - indent.first_line.max(0.0));
                let direction = if layout.is_rtl() { BaseDirection::Rtl } else { BaseDirection::Ltr };
                layout = self.build(paragraph, &source, direction);
            }
        }
        layout.set_text_indent(indent.first_line, IndentOptions::default());
        let left = if layout.is_rtl() { indent.end } else { indent.start };
        let mut lines: Vec<Line> = match paragraph.line_height {
            Some(height) => {
                let original = paragraph.original.as_deref().map(|original| &*original.lines).unwrap_or_default();
                let shown = [self.numbering.write(numbers.page), numbers.count.to_string()];
                let original = with_numbers(original, &source, paragraph, shown);
                break_exactly(&mut layout, &source, &original, left, inner, height)
            }
            None => {
                let break_lines = |layout: &mut Layout<Brush>, with_tabs: &[bool]| {
                    tabs::break_lines(layout, inner, with_tabs);
                    Some((layout.lines().map(|line| line_extent(&line, 0.0, inner)).collect(), ()))
                };
                tabs::settle(tabs, &mut layout, break_lines).map(|(lines, ())| lines).unwrap_or_default()
            }
        };
        if lines.is_empty() {
            let height = paragraph.line_height.unwrap_or(paragraph.look.size * paragraph.line_spacing * 1.2);
            lines.push(Line { baseline: height * ABOVE_BASELINE, ..Line::new(0.0, height, 0.0, inner) });
        }
        Rc::new(TextBlock {
            id: new_id(self.next_id),
            left,
            indent: indent.start,
            layout,
            has_highlights: source.spans.iter().any(|(_, _, brush)| brush.highlight.is_some()),
            text: source.text,
            pieces: source.pieces,
            links: source.links,
            format: paragraph.format.clone(),
            lines,
            label_look: label_look(paragraph),
            label_start,
            original: paragraph.original.clone(),
            tabs,
            recipe: recipe.map(Rc::new),
        })
    }

    /// `direction` is that of the paragraph, as far as it's known and tabs have to follow it.
    fn source<'p>(
        &mut self,
        paragraph: &'p Paragraph,
        numbers: PageNumbers,
        width: f32,
        direction: Option<BaseDirection>,
    ) -> Source<'p> {
        // Pictures stand on the line, and below that there is room for letters such as g.
        let below = paragraph.look.size * (0.3 + 0.6 * (paragraph.line_spacing - 1.0).max(0.0));
        let height = (self.max_height - below).max(1.0);
        let mut source = Source::default();
        for (number, Run { look, content }) in paragraph.runs.iter().enumerate() {
            let run = (number, look);
            match content {
                RunContent::Text(text) => {
                    for (i, text) in text.split('\t').enumerate() {
                        if i > 0 {
                            source.text.push(OBJECT);
                            // Keeps the texts on both sides apart if they run against the direction of the paragraph.
                            // Otherwise the one after the tab could be in front of the other.
                            source.text.extend(match direction {
                                Some(BaseDirection::Ltr) => Some(DIRECTIONS[0]),
                                Some(BaseDirection::Rtl) => Some(DIRECTIONS[1]),
                                _ => None,
                            });
                            source.finish(run, PieceKind::Tab, None);
                        }
                        source.add(text);
                        source.finish(run, PieceKind::Text, None);
                    }
                }
                RunContent::Value(Filled { text, path, fits }) => {
                    source.add(text);
                    let kind = if *fits { PieceKind::Variable } else { PieceKind::Problem };
                    source.finish(run, kind, Some(path.clone()));
                }
                RunContent::PageNumber => {
                    source.add(&self.numbering.write(numbers.page));
                    source.finish(run, PieceKind::Field, None);
                }
                RunContent::PageCount => {
                    source.add(&numbers.count.to_string());
                    source.finish(run, PieceKind::Field, None);
                }
                RunContent::Picture(original) => {
                    source.text.push(OBJECT);
                    let Picture { ref kind, ref alt, decorative, .. } = **original;
                    let size = fit(kind, [original.width, original.height], [width, height]);
                    let caption = Caption::new(self, kind, size);
                    let depth = depth(self, kind, caption.as_ref(), size);
                    let ([width, height], kind, alt) = (size, kind.clone(), alt.clone());
                    let picture = ShapedPicture { kind, width, height, depth, alt, decorative, caption };
                    source.finish(run, PieceKind::Picture, None).picture = Some(Rc::new(picture));
                }
            }
        }
        source
    }

    fn build(&mut self, paragraph: &Paragraph, source: &Source, direction: BaseDirection) -> Layout<Brush> {
        // The chosen font comes first, then every fallback. Asking for them by name, and not by script, keeps the
        // choice independent of tables inside the text library.
        let known = self.fonts.families();
        let incomplete = self.incomplete(source);
        let from_right = self.words_from_right(source);
        let is_known = |font: &str| known.iter().any(|name| name == font);
        let families = |font: &str| {
            let closest = self.substitutes.get(font).map(String::as_str);
            // The editor may still be loading a font. Until it's there, the others take its place. The fallbacks come after
            // them, because the one for signs has no letters.
            let is_there = is_known(font);
            let others = known.iter().filter(|name| !is_there && !self.fallback.contains(name)).map(String::as_str);
            let fallback = self.fallback.iter().map(String::as_str).filter(|f| *f != font);
            std::iter::once(font).chain(closest).chain(others).chain(fallback).map(str::to_string).collect::<Vec<_>>()
        };
        let list = |names: Vec<String>| {
            FontFamily::List(names.into_iter().map(|name| FontFamilyName::Named(Cow::Owned(name))).collect())
        };
        let base = &paragraph.look;
        let base_families = list(families(&base.font));
        let mut builder = self.fonts.layout_context.ranged_builder(&mut self.fonts.context, &source.text, 1.0, false);
        builder.set_base_direction(direction);
        builder.push_default(StyleProperty::FontFamily(base_families));
        builder.push_default(StyleProperty::FontSize(base.size));
        builder.push_default(StyleProperty::FontWeight(weight(base.bold)));
        builder.push_default(StyleProperty::FontStyle(style(base.italic)));
        builder.push_default(StyleProperty::LineHeight(LineHeight::MetricsRelative(paragraph.line_spacing)));
        // A word that is too long for its line is broken, so nothing ever runs out of its table cell.
        builder.push_default(StyleProperty::OverflowWrap(OverflowWrap::BreakWord));
        builder.push_default(StyleProperty::Brush(Brush { color: base.color.0, ..Brush::default() }));
        for ((range, look, brush), piece) in source.spans.iter().zip(&source.pieces) {
            if range.is_empty() {
                continue;
            }
            builder.push(StyleProperty::Brush(*brush), range.clone());
            if piece.kind == PieceKind::Tab {
                // Most fonts have nothing for it, so another one would be found, and the line under it would be higher or
                // lower than the one under the text beside it.
                let first = families(&look.font).into_iter().find(|name| is_known(name));
                builder.push(StyleProperty::FontFamily(list(first.into_iter().collect())), range.clone());
            } else if look.font != base.font {
                builder.push(StyleProperty::FontFamily(list(families(&look.font))), range.clone());
            }
            let size = if look.position == Position::Normal { look.size } else { look.size * SMALL };
            if size != base.size {
                builder.push(StyleProperty::FontSize(size), range.clone());
            }
            if look.bold != base.bold {
                builder.push(StyleProperty::FontWeight(weight(look.bold)), range.clone());
            }
            if look.italic != base.italic {
                builder.push(StyleProperty::FontStyle(style(look.italic)), range.clone());
            }
        }
        for (range, family) in incomplete.iter().chain(&from_right) {
            builder.push(StyleProperty::FontFamily(list(families(family))), range.clone());
        }
        for hyphen in &source.firm_hyphens {
            builder.push(StyleProperty::TextWrapMode(TextWrapMode::NoWrap), *hyphen..hyphen + 1);
        }
        for range in &source.together {
            builder.push(StyleProperty::TextWrapMode(TextWrapMode::NoWrap), range.clone());
        }
        // How many tabs there are since the last line break.
        let mut before = 0;
        for (number, piece) in source.pieces.iter().enumerate() {
            let index = piece.bytes.start;
            if let Some(picture) = &piece.picture {
                builder.push_inline_box(InlineBox {
                    id: number as u64,
                    index,
                    width: picture.width,
                    height: picture.height,
                    baseline: Some(picture.ascent()),
                    vertical_align: VerticalAlign::BASELINE,
                });
            } else if piece.kind == PieceKind::Tab {
                builder.push_inline_box(tabs::new_box(index, before));
                before += 1;
            } else if source.text[piece.bytes.clone()].contains('\n') {
                before = 0;
            }
        }
        let mut layout = builder.build(&source.text);
        let alignment = match paragraph.align {
            Align::Start => Alignment::Start,
            Align::Center => Alignment::Center,
            Align::End => Alignment::End,
            Align::Justify => Alignment::Justify,
        };
        layout.set_alignment(alignment, Default::default());
        layout
    }

    /// The parts of the text for which the font from an existing PDF lacks letters, and the family that shows them instead.
    /// All of a word looks the same, and so does all of a value from the data.
    fn incomplete(&mut self, source: &Source) -> Vec<(Range<usize>, String)> {
        let mut out = Vec::new();
        for ((bytes, look, _), piece) in source.spans.iter().zip(&source.pieces) {
            let has_letters = !matches!(piece.kind, PieceKind::Picture | PieceKind::Tab);
            let Some(substitute) = self.substitutes.get(&*look.font).filter(|_| has_letters) else { continue };
            let words = self.fonts.incomplete_words(&look.font, look.bold, look.italic, &source.text[bytes.clone()]);
            if piece.is_atom() && !words.is_empty() {
                out.push((bytes.clone(), substitute.clone()));
                continue;
            }
            out.extend(words.iter().map(|word| (bytes.start + word.start..bytes.start + word.end, substitute.clone())));
        }
        out
    }

    /// Words from right to left that the chosen font can't show, and the first family that can. Their punctuation, numbers
    /// after them and the spaces between all these come from there, too. Otherwise the font would change after every word,
    /// and many programs lose the spaces of such text when they copy it from the PDF.
    fn words_from_right(&mut self, source: &Source) -> Vec<(Range<usize>, String)> {
        let mut out: Vec<(Range<usize>, String)> = Vec::new();
        if !source.text.contains(is_from_right) {
            return out;
        }
        for (bytes, look, _) in &source.spans {
            let own = std::iter::once(&*look.font).chain(self.substitutes.get(&*look.font).map(String::as_str));
            let families: Vec<&str> = own.chain(self.fallback.iter().map(String::as_str)).collect();
            let mut start = bytes.start;
            for part in source.text[bytes.clone()].split_inclusive(char::is_whitespace) {
                let word = part.trim_end();
                let range = start..start + word.len();
                start += part.len();
                if word.is_empty() {
                    continue;
                }
                let mut has_all = |family: &str, wanted: fn(char) -> bool| {
                    let Some(index) = self.fonts.pick(family, look.bold, look.italic) else { return false };
                    let font = self.fonts.face(index).font();
                    let letters = font.charmap();
                    word.chars().filter(|c| wanted(*c)).all(|c| letters.map(c).is_some_and(|glyph| glyph.to_u32() > 0))
                };
                // The word before this one, if nothing but spaces is between them.
                let before = out.last().filter(|(last, _)| source.text[last.end..range.start].trim_start().is_empty());
                let family = if word.contains(|c: char| c.is_alphabetic() && !is_from_right(c)) {
                    None
                } else if word.contains(is_from_right) {
                    let first = families.iter().position(|family| has_all(family, is_from_right));
                    first.filter(|index| *index > 0).map(|index| families[index].to_string())
                } else {
                    before.map(|(_, family)| family.clone())
                };
                let Some(family) = family.filter(|family| has_all(family, |c| !c.is_control())) else { continue };
                let space = before.map(|(last, _)| last.end..range.start).filter(|space| !space.is_empty());
                out.extend(space.map(|space| (space, family.clone())));
                out.push((range, family));
            }
        }
        out
    }
}

/// Whether this belongs to a script that is written from right to left, such as Arabic and Hebrew.
pub fn is_from_right(c: char) -> bool {
    matches!(c, '\u{590}'..='\u{8ff}' | '\u{fb1d}'..='\u{fdff}' | '\u{fe70}'..='\u{fefe}')
        || matches!(c, '\u{10800}'..='\u{10fff}' | '\u{1e800}'..='\u{1efff}')
}

/// Whether it's a sign that only a certain font gives a meaning, as icon fonts do. Programs can't know what it stands for.
pub fn is_private(c: char) -> bool {
    matches!(c, '\u{e000}'..='\u{f8ff}' | '\u{f0000}'..='\u{ffffd}' | '\u{100000}'..='\u{10fffd}')
}

/// How far above the line the letters stand, as a share of their usual size.
fn raise(position: Position) -> f32 {
    match position {
        Position::Normal => 0.0,
        Position::Superscript => 0.33,
        Position::Subscript => -0.14,
    }
}

/// A number or bullet looks like the text after it, as far as all of that text looks the same. On pages of existing PDFs,
/// it looks like the start of the text.
fn label_look(paragraph: &Paragraph) -> Look {
    let mut look = paragraph.look.clone();
    let mut runs =
        paragraph.runs.iter().filter(|run| !matches!(run.content, RunContent::Picture(_))).map(|run| &run.look);
    if let Some(first) = runs.next() {
        let others: Vec<&Look> = if paragraph.line_height.is_some() { Vec::new() } else { runs.collect() };
        if others.iter().all(|other| other.font == first.font) {
            look.font = first.font.clone();
        }
        if others.iter().all(|other| other.size == first.size) {
            look.size = first.size;
        }
        if others.iter().all(|other| other.color == first.color) {
            look.color = first.color;
        }
        if others.iter().all(|other| other.bold == first.bold) {
            look.bold = first.bold;
        }
        if others.iter().all(|other| other.italic == first.italic) {
            look.italic = first.italic;
        }
    }
    Look { underline: false, strike: false, ..look }
}

/// The extent of a line, whose text can be between `left` and `right`.
pub fn line_extent(line: &parley::Line<Brush>, left: f32, right: f32) -> Line {
    let metrics = line.metrics();
    Line {
        baseline: metrics.baseline,
        start: metrics.offset + metrics.inline_min_coord,
        ..Line::new(metrics.block_min_coord, metrics.block_max_coord, left, right)
    }
}

/// The lines of a paragraph in an existing PDF. Those that show another page number than this one can't be taken from there.
fn with_numbers<'a>(
    original: &'a [OriginalLine],
    source: &Source,
    paragraph: &Paragraph,
    [new_page, new_count]: [String; 2],
) -> Cow<'a, [OriginalLine]> {
    let has_changed = |line: &OriginalLine| {
        let Some(numbers) = line.numbers else { return false };
        let [page, count] = numbers.map(|number| number.to_string());
        source.pieces.iter().any(|piece| {
            let is_right = match paragraph.runs[piece.run].content {
                RunContent::PageNumber => page == new_page,
                RunContent::PageCount => count == new_count,
                _ => true,
            };
            !is_right && (line.from..line.to).contains(&piece.start)
        })
    };
    if !original.iter().any(has_changed) {
        return Cow::Borrowed(original);
    }
    let lines = original.iter().map(|line| {
        let pieces = if has_changed(line) { Vec::new() } else { line.pieces.clone() };
        OriginalLine { pieces, ..line.clone() }
    });
    Cow::Owned(lines.collect())
}

/// Breaks a paragraph on a page of an existing PDF into lines. A line that starts where one started in the PDF also ends
/// where that one did, so a change only moves what comes after it.
fn break_exactly(
    layout: &mut Layout<Brush>,
    source: &Source,
    original: &[OriginalLine],
    left: f32,
    width: f32,
    height: f32,
) -> Vec<Line> {
    let byte = |position: usize| byte_at(&source.pieces, &source.text, position);
    let mut known: Vec<(usize, Range<usize>)> = Vec::with_capacity(original.len());
    for (index, line) in original.iter().enumerate() {
        let (start, mut end) = (byte(line.from), byte(line.to));
        // Spaces and a line break that somebody has added at the end don't go on the next line.
        end += source.text[end..].bytes().take_while(|byte| *byte == b' ').count();
        end += usize::from(source.text[end..].starts_with('\n'));
        if start < end {
            known.push((index, start..end));
        }
    }
    // Which of the known lines each line is, as far as that's certain.
    let mut plan: Vec<Option<usize>> = Vec::new();
    let follow = |plan: &mut Vec<Option<usize>>, known: &[(usize, Range<usize>)], from: usize| {
        let mut end = known[from].1.start;
        for (number, (_, bytes)) in known.iter().enumerate().skip(from) {
            if bytes.start != end {
                break;
            }
            plan.push(Some(number));
            end = bytes.end;
        }
    };
    if known.first().is_some_and(|(_, bytes)| bytes.start == 0) {
        follow(&mut plan, &known, 0);
    }
    let set_width = |breaker: &mut BreakLines<Brush>, width: f32| {
        breaker.state_mut().set_layout_max_advance(width);
        breaker.state_mut().set_line_max_advance(width);
    };
    loop {
        let mut breaker = layout.break_lines();
        set_width(&mut breaker, width);
        for line in &plan {
            let Some((index, bytes)) = line.map(|number| &known[number]) else {
                breaker.break_next();
                continue;
            };
            let text = &source.text[bytes.clone()];
            if text.ends_with('\n') && !original[*index].pieces.is_empty() {
                // The breaker only adds an empty line after a line break at the very end if it has found that itself.
                set_width(&mut breaker, f32::INFINITY);
                breaker.break_next();
                set_width(&mut breaker, width);
            } else {
                breaker.break_next_with_length(text.chars().count() as u32);
            }
        }
        while breaker.break_next().is_some() {}
        drop(breaker);
        // A line that looks different now has to end somewhere else if it became too long.
        let too_long = layout.lines().zip(&plan).find_map(|(line, known_line)| {
            let (index, _) = known[(*known_line)?];
            let metrics = line.metrics();
            let used = metrics.indent + metrics.advance - metrics.hanging_advance;
            (original[index].pieces.is_empty() && used > width + 0.5).then_some((*known_line)?)
        });
        if let Some(number) = too_long {
            known.remove(number);
            let kept = plan.iter().position(|line| line.is_some_and(|line| line >= number)).unwrap_or(plan.len());
            plan.truncate(kept);
            continue;
        }
        // Where lines that were broken anew come back to one that's known.
        let found = layout.lines().enumerate().skip(plan.len()).find_map(|(index, line)| {
            let start = line.text_range().start;
            Some((index, known.iter().position(|(_, bytes)| bytes.start == start)?))
        });
        let Some((index, number)) = found else { break };
        plan.resize(index, None);
        follow(&mut plan, &known, number);
    }

    let mut lines: Vec<Line> = Vec::with_capacity(layout.len());
    // The height of the last line, and its number in the PDF.
    let mut above: Option<(f32, Option<usize>)> = None;
    for (number, line) in layout.lines().enumerate() {
        let index = plan.get(number).copied().flatten().map(|number| known[number].0);
        let index = index.filter(|index| !original[*index].pieces.is_empty());
        let (mut size, mut above_line, mut below_line) = (0f32, 0f32, 0f32);
        for run in line.runs() {
            let brush = run.clusters().next().map(|cluster| cluster.style().brush).unwrap_or_default();
            match source.pieces.get(usize::from(brush.chip).wrapping_sub(1)).and_then(|piece| piece.picture.as_ref()) {
                Some(picture) => {
                    above_line = above_line.max(picture.ascent());
                    below_line = below_line.max(picture.depth);
                }
                None => size = size.max(run.font_size()),
            }
        }
        // Letters that are much larger than usual need more room.
        let own_height = if index.is_none() && size > 1.25 * height { 1.2 * size } else { height };
        let ascent = (own_height * ABOVE_BASELINE).max(above_line);
        let baseline = match (above, lines.last()) {
            (Some((above_height, above_index)), Some(last)) => {
                let distance = match (above_index, index) {
                    (Some(above), Some(index)) if above + 1 == index => original[index].y - original[above].y,
                    _ => 0.0,
                };
                let usual = above_height * (1.0 - ABOVE_BASELINE) + ascent;
                last.baseline + if distance > 0.0 { distance } else { usual }
            }
            _ => ascent,
        };
        let mut placed = line_extent(&line, 0.0, width);
        (placed.top, placed.baseline) = (baseline - ascent, baseline);
        placed.bottom = baseline + (own_height * (1.0 - ABOVE_BASELINE)).max(below_line);
        if let Some(index) = index {
            let OriginalLine { x, width, .. } = original[index];
            let metrics = line.metrics();
            let natural = metrics.advance - metrics.hanging_advance;
            (placed.start, placed.original) = (x - left, Some(index));
            placed.stretch = if natural > 0.0 && width > 0.0 { (width / natural).clamp(0.1, 10.0) } else { 1.0 };
        }
        if let Some(last) = lines.last_mut() {
            last.bottom = placed.top.max(last.top);
        }
        lines.push(placed);
        above = Some((own_height, index));
    }
    lines
}

/// The byte that a position of the editor stands for.
fn byte_at(pieces: &[Piece], text: &str, position: usize) -> usize {
    for piece in pieces {
        let length = piece.length(text);
        if position < piece.start + length {
            if piece.is_atom() {
                return piece.bytes.start;
            }
            let mut units = piece.start;
            for (i, c) in text[piece.bytes.clone()].char_indices() {
                if units >= position {
                    return piece.bytes.start + i;
                }
                units += c.len_utf16();
            }
            return piece.bytes.end;
        }
    }
    text.len()
}

impl TextBlock {
    pub fn height(&self) -> f32 {
        self.lines.last().map_or(0.0, |line| line.bottom)
    }

    /// The same paragraph with other line breaks.
    pub fn broken_anew(&self, id: u32, layout: Layout<Brush>, lines: Vec<Line>) -> TextBlock {
        TextBlock {
            id,
            layout,
            text: self.text.clone(),
            pieces: self.pieces.clone(),
            links: self.links.clone(),
            format: self.format.clone(),
            left: self.left,
            indent: self.indent,
            lines,
            has_highlights: self.has_highlights,
            label_look: self.label_look.clone(),
            label_start: self.label_start,
            original: self.original.clone(),
            tabs: self.tabs,
            recipe: None,
        }
    }

    /// What a letter is when the text is read out or copied. Nothing keeps the words on both sides of a line break or tab
    /// apart but a space.
    pub fn spoken(&self, cluster: &Cluster) -> &str {
        if cluster.is_tab {
            let before = self.text[..cluster.text.start].trim_end_matches(DIRECTIONS);
            let is_after_word = before.ends_with(|letter: char| !letter.is_whitespace() && letter != OBJECT);
            return if is_after_word { " " } else { "" };
        }
        if cluster.is_line_break { " " } else { &self.text[cluster.text.clone()] }
    }

    /// Whether there is anything for a screen reader to read out.
    pub fn is_meaningful(&self) -> bool {
        let is_decorative = |piece: &Piece| piece.picture.as_ref().is_some_and(|picture| picture.decorative);
        let is_silent = |piece: &Piece| piece.kind == PieceKind::Tab || is_decorative(piece);
        self.pieces.iter().any(|piece| !piece.bytes.is_empty() && !is_silent(piece))
    }

    /// The picture that a piece of the layout stands for, and not a letter.
    pub fn picture_of(&self, cluster: &parley::Cluster<Brush>) -> Option<&Rc<ShapedPicture>> {
        self.picture(cluster.style().brush)
    }

    pub fn picture(&self, brush: Brush) -> Option<&Rc<ShapedPicture>> {
        self.pieces.get(usize::from(brush.chip).checked_sub(1)?)?.picture.as_ref()
    }

    pub fn is_tab(&self, chip: u16) -> bool {
        let number = usize::from(chip).checked_sub(1);
        number.and_then(|number| self.pieces.get(number)).is_some_and(|piece| piece.kind == PieceKind::Tab)
    }

    /// Where the number or bullet of this paragraph goes, from the top left corner of its lines.
    pub fn label_place(&self, label: &Label) -> (f32, f32) {
        let Line { start, baseline, .. } = self.lines[0];
        let y = baseline - label.block.lines[0].baseline;
        let [own, width] =
            [self, &*label.block].map(|block| block.layout.get(0).map_or(0.0, |line| line.metrics().advance));
        if let Some(label_start) = self.label_start.filter(|_| !self.is_rtl()) {
            // Next to text in the middle or at the end of a line, it stays as far away as at the start of one.
            return (label_start + start.max(0.0), y);
        }
        // The number starts at the same distance from the text everywhere, so that a list lines up. Only a narrow table
        // cell doesn't leave enough room. In text from right to left everything is the other way round.
        let distance = LABEL_WIDTH.max(width + LABEL_GAP).min(self.indent.max(width));
        (if self.is_rtl() { start + own + distance - width } else { start - distance }, y)
    }

    /// The number of positions the editor sees in this paragraph.
    pub fn length(&self) -> usize {
        self.pieces.last().map_or(0, |piece| piece.start + piece.length(&self.text))
    }

    /// The byte that a position of the editor stands for.
    pub fn byte_at(&self, position: usize) -> usize {
        byte_at(&self.pieces, &self.text, position)
    }

    /// The position of the editor for a byte. Inside a variable it's the end in the given direction, or the nearer one,
    /// and the second value says so.
    pub fn position_at(&self, byte: usize, forward: Option<bool>) -> (usize, bool) {
        for piece in &self.pieces {
            if byte < piece.bytes.end {
                if !piece.is_atom() {
                    let before = &self.text[piece.bytes.start..byte.max(piece.bytes.start)];
                    return (piece.start + before.encode_utf16().count(), false);
                }
                if byte <= piece.bytes.start {
                    return (piece.start, false);
                }
                let middle = piece.bytes.start + piece.bytes.len().div_ceil(2);
                return (piece.start + usize::from(forward.unwrap_or(byte >= middle)), true);
            }
        }
        (self.length(), false)
    }
}

/// The glyphs of one line, from left to right.
#[derive(Default)]
pub struct LineGlyphs {
    pub clusters: Vec<Cluster>,
    pub glyphs: Vec<Glyph>,
    pub baseline: f32,
    /// As in [`Line::stretch`].
    pub stretch: f32,
    /// Where the text of the line ends, without the space at which it was broken.
    text_end: usize,
}

/// The smallest piece of text that has glyphs of its own: usually a letter, sometimes a ligature. Or a picture or tab, which
/// have none. In text from right to left, the letters of a ligature are apart, because some programs can't turn them around
/// otherwise when they copy the text.
#[derive(Clone)]
pub struct Cluster {
    pub face: usize,
    pub size: f32,
    pub brush: Brush,
    pub text: Range<usize>,
    pub x: f32,
    pub width: f32,
    pub glyphs: Range<usize>,
    /// Part of text that runs from right to left.
    pub is_rtl: bool,
    /// Also for tabs.
    pub is_space: bool,
    pub is_line_break: bool,
    pub is_picture: bool,
    pub is_tab: bool,
    /// Has no glyph, because it's a part of the ligature that belongs to the letter in front of it.
    pub is_in_ligature: bool,
    pub metrics: Metrics,
}

/// Sizes of the font at the usual size of the text, also for superscript and subscript. All count from the line that the
/// letters stand on.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Metrics {
    pub ascent: f32,
    pub descent: f32,
    /// Down to the top of the underline.
    pub underline: f32,
    pub underline_thickness: f32,
    /// Up to the top of a line through the text.
    pub strike: f32,
    pub strike_thickness: f32,
}

/// A line under or through letters, or the background behind them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    pub rect: Rect,
    pub color: [u8; 3],
}

impl LineGlyphs {
    /// Whether no font has this letter.
    pub fn is_missing(&self, cluster: &Cluster) -> bool {
        self.glyphs[cluster.glyphs.clone()].iter().any(|glyph| glyph.id == 0)
    }

    /// The line in pieces that look the same, in the order in which people read them. Within a piece, everything is
    /// in the order of the page, from left to right, also where Latin words or numbers are between Arabic ones: programs
    /// that copy the text sort it out themselves, but lose spaces where the text jumps back. Pictures are pieces of their
    /// own.
    pub fn reading_order(&self) -> Vec<&[Cluster]> {
        let same_look = |a: &Cluster, b: &Cluster| {
            let is_text = !a.is_picture && !b.is_picture;
            let (one, other) = (&a.brush, &b.brush);
            is_text && a.face == b.face && a.size == b.size && one.color == other.color && one.link == other.link
        };
        let belong_together = |a: &Cluster, b: &Cluster| {
            let (first, second) = if a.is_rtl { (b, a) } else { (a, b) };
            same_look(a, b) && a.is_rtl == b.is_rtl && first.text.end == second.text.start
        };
        // Pieces next to each other become one if they look the same and nothing is missing between their texts.
        let mut pieces: Vec<(Range<usize>, Range<usize>)> = Vec::new();
        let mut at = 0;
        for piece in self.clusters.chunk_by(belong_together) {
            let (first, last) = (&piece[0], &piece[piece.len() - 1]);
            let (mut text, mut clusters) =
                (first.text.start.min(last.text.start)..first.text.end.max(last.text.end), at..at + piece.len());
            at = clusters.end;
            while let Some((before, place)) = pieces.last()
                && (before.end == text.start || text.end == before.start)
                && same_look(&self.clusters[place.end - 1], first)
            {
                text = before.start.min(text.start)..before.end.max(text.end);
                clusters.start = place.start;
                pieces.pop();
            }
            pieces.push((text, clusters));
        }
        pieces.sort_by_key(|(text, _)| text.start);
        pieces.into_iter().map(|(_, clusters)| &self.clusters[clusters]).collect()
    }

    /// The lines under and through some neighbouring letters of this line.
    pub fn decorations(&self, clusters: &[Cluster]) -> Vec<Mark> {
        let mut out = self.marks(clusters, |c| {
            c.brush.underline.then_some((c.brush.color, c.metrics.underline, c.metrics.underline_thickness))
        });
        out.extend(self.marks(clusters, |c| {
            c.brush.strike.then_some((c.brush.color, -c.metrics.strike, c.metrics.strike_thickness))
        }));
        out
    }

    /// The backgrounds of highlighted letters.
    pub fn highlights(&self) -> Vec<Mark> {
        self.marks(&self.clusters, |c| {
            c.brush.highlight.map(|color| (color, -c.metrics.ascent, c.metrics.ascent + c.metrics.descent))
        })
    }

    /// Collects bars behind, under or through letters. For each letter, `bar` gives the colour, the distance down to the
    /// top of the bar, and its height.
    fn marks(&self, clusters: &[Cluster], bar: impl Fn(&Cluster) -> Option<([u8; 3], f32, f32)>) -> Vec<Mark> {
        let mut out: Vec<Mark> = Vec::new();
        for cluster in clusters.iter().filter(|c| c.text.start < self.text_end && !c.is_line_break && !c.is_picture) {
            let Some((color, distance, height)) = bar(cluster) else { continue };
            let y = self.baseline + distance;
            match out.last_mut() {
                Some(last)
                    if last.color == color
                        && last.rect.y == y
                        && last.rect.height == height
                        && (last.rect.x + last.rect.width - cluster.x).abs() < 0.01 =>
                {
                    last.rect.width = cluster.x + cluster.width - last.rect.x;
                }
                _ => out.push(Mark { rect: Rect { x: cluster.x, y, width: cluster.width, height }, color }),
            }
        }
        out
    }
}

/// A glyph and its position in the paragraph.
#[derive(Debug, Clone, Copy)]
pub struct Glyph {
    pub id: u32,
    pub x: f32,
    pub y: f32,
}

impl TextBlock {
    pub fn glyphs(&self, fonts: &Fonts, line: usize) -> LineGlyphs {
        let (Some(line), Line { baseline, start, stretch, .. }) = (self.layout.get(line), self.lines[line]) else {
            return LineGlyphs::default();
        };
        let range = line.text_range();
        let text_end = match line.break_reason() {
            BreakReason::Regular | BreakReason::Emergency => range.start + self.text[range].trim_end().len(),
            _ => range.end,
        };
        let mut out = LineGlyphs { baseline, stretch, text_end, ..LineGlyphs::default() };
        let mut x = start;
        for run in line.runs() {
            if let Some(cluster) = run.clusters().next().filter(|cluster| self.picture_of(cluster).is_some()) {
                let left = x;
                x += cluster.advance();
                out.clusters.push(Cluster {
                    face: 0,
                    size: 0.0,
                    brush: cluster.style().brush,
                    text: cluster.text_range(),
                    x: left,
                    width: x - left,
                    glyphs: 0..0,
                    is_rtl: run.is_rtl(),
                    is_space: false,
                    is_line_break: false,
                    is_picture: true,
                    is_tab: false,
                    is_in_ligature: false,
                    metrics: Metrics::default(),
                });
                continue;
            }
            let face = fonts.index_of(run.font().data.id());
            let font = run.font_metrics();
            let metrics = Metrics {
                ascent: font.ascent,
                descent: font.descent,
                underline: -font.underline_offset,
                underline_thickness: font.underline_size,
                strike: font.strikethrough_offset,
                strike_thickness: font.strikethrough_size,
            };
            // In right-to-left text the other letters of a ligature lie to the left of the letter that owns its glyph.
            let mut ligature: Option<f32> = None;
            for cluster in run.visual_clusters() {
                let text = cluster.text_range();
                let left = x;
                x += cluster.advance() * stretch;
                let is_in_ligature = cluster.is_ligature_continuation();
                if is_in_ligature && !run.is_rtl() {
                    if let Some(last) = out.clusters.last_mut() {
                        last.text.end = last.text.end.max(text.end);
                        last.width += cluster.advance() * stretch;
                    }
                    continue;
                }
                let brush = cluster.style().brush;
                let first = out.glyphs.len();
                let is_tab = self.is_tab(brush.chip);
                if is_tab {
                    if !self.text[text.clone()].starts_with(OBJECT) {
                        // The sign next to it, which only says in which direction the text runs.
                        continue;
                    }
                } else if is_in_ligature {
                    ligature.get_or_insert(left);
                } else {
                    let mut pen = ligature.take().unwrap_or(left);
                    for glyph in cluster.glyphs() {
                        out.glyphs.push(Glyph { id: glyph.id, x: pen + glyph.x, y: baseline - brush.raise + glyph.y });
                        pen += glyph.advance;
                    }
                }
                out.clusters.push(Cluster {
                    face,
                    size: run.font_size(),
                    brush,
                    text,
                    x: left,
                    width: x - left,
                    glyphs: first..out.glyphs.len(),
                    is_rtl: run.is_rtl(),
                    is_space: is_tab || cluster.is_space_or_nbsp(),
                    is_line_break: cluster.is_hard_line_break(),
                    is_picture: false,
                    is_tab,
                    is_in_ligature,
                    metrics: metrics.at_usual_size(brush.raise),
                });
            }
        }
        out
    }
}

impl Metrics {
    /// Superscript and subscript are smaller, but have the same underline and background as the text next to them.
    fn at_usual_size(self, raise: f32) -> Metrics {
        if raise == 0.0 {
            return self;
        }
        Metrics {
            ascent: self.ascent / SMALL,
            descent: self.descent / SMALL,
            underline: self.underline / SMALL,
            underline_thickness: self.underline_thickness / SMALL,
            strike: self.strike + raise,
            strike_thickness: self.strike_thickness,
        }
    }
}
