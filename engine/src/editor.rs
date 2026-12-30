//! What the editor in the browser has to know: what to draw on a page, where the cursor is, what's under the mouse.
//!
//! The editor owns the text. It sends the whole document once and after that only the blocks that change. A place in the
//! text is the number of a paragraph, counted from the top of the body or of a header or footer, and a distance from its
//! start as the editor counts it. Paragraphs in table cells and text boxes count as well.

use crate::content::{Block, Filler, ObjectKind, PictureKind, Values};
use crate::engine::Engine;
use crate::error::{Code, Error, Result};
use crate::fonts::Fonts;
use crate::images::Images;
use crate::json;
use crate::layout;
use crate::layout::cursor::{self, Cursor};
use crate::layout::flow::{Paper, Rooms, Shaped, number};
use crate::layout::furniture::{Furniture, Pair};
use crate::layout::original::add_page_numbers;
pub use crate::layout::page::Story;
use crate::layout::page::{Page, PdfSheet, PlacedObject, PlacedPiece, PlacedText, Rect};
use crate::layout::pictures::{self, Caption, bars, edges, tick};
use crate::layout::shapes::{self, Outline};
use crate::layout::text::{Cluster, Known, LineGlyphs, Mark, PageNumbers, PieceKind, ShapedPicture, Shaper, TextBlock};
use crate::layout::{Wraps, page};
use crate::template::{self, Color, FieldKind, Fit, Template};
use serde::Serialize;
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::{GlyphId, MetadataProvider};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::fmt::Write;
use std::rc::Rc;

/// Positions that differ by less are the same.
const SLACK: f32 = 0.1;
/// Texts of an existing PDF can have room where others have their letters. This is how much the way to the letters counts
/// for a point where several texts have room.
const TO_LETTERS: f32 = 0.01;

pub struct Editor {
    /// Only for styles, inputs and the page. The text in it is the one that the document was opened with.
    template: Rc<Template>,
    /// For fonts from existing PDFs, which come up one after the other.
    substitutes: Rc<BTreeMap<String, String>>,
    show_names: bool,
    body: Vec<Shaped>,
    /// The headers and footers, in the order of [`Story`].
    furniture: [Vec<Block>; 6],
    /// The text of each page.
    pages: Vec<Page>,
    /// How many of them only exist on the screen. They come last and are empty.
    extra: usize,
    /// The pages on which each paragraph of the body appears, and the text box that it's in.
    places: Vec<(Vec<usize>, Option<usize>)>,
    rooms: Rooms,
    /// Room for the text by number of pages, because the header may need more room for larger page numbers.
    known_rooms: BTreeMap<usize, Rooms>,
    /// The headers and footers that somebody has looked at, by the first page on which they are like this.
    placed: BTreeMap<usize, Page>,
    /// The header and footer of a page from an existing PDF.
    nothing: Page,
    wraps: Wraps,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub paragraph: usize,
    pub offset: usize,
    /// Whether the cursor stands at the end of the letter before it, not at the start of the one after it. That makes a
    /// difference where a line wraps, and between Arabic and English.
    pub trailing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Caret {
    pub page: usize,
    pub x: f32,
    pub y: f32,
    pub height: f32,
    /// Whether the paragraph runs from right to left.
    pub rtl: bool,
}

/// What is at a point on a page.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// The closest place for the cursor.
    pub place: Place,
    /// Whether there is text at the point, and not only somewhere near it.
    pub on_text: bool,
    /// Where the image, barcode or field is that is at the point, if there's one in the text.
    pub picture: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Step {
    Left = 0,
    Right = 1,
    WordLeft = 2,
    WordRight = 3,
    Up = 4,
    Down = 5,
    LineStart = 6,
    LineEnd = 7,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Stepped {
    pub place: Place,
    pub page: usize,
    /// The horizontal position to aim for when moving on up or down.
    pub goal: f32,
}

/// How a paragraph is written on the page.
#[derive(Debug, PartialEq, Serialize)]
pub struct Lines {
    /// Where its lines start. Those in the middle of a long variable don't count, because the cursor can't be there.
    pub starts: Vec<usize>,
    /// The number or bullet in front of it.
    pub label: Option<String>,
}

/// The block that an object belongs to if it's put at a certain place, and the height it counts from then.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Anchor {
    pub block: usize,
    pub y: f32,
}

/// Left, top, width and height.
type Bounds = (f32, f32, f32, f32);

#[derive(Serialize)]
struct PageView<'a> {
    /// The part of the page between header and footer.
    top: f32,
    bottom: f32,
    /// Header and footer, and then the text of the page.
    layers: [LayerView<'a>; 2],
    #[serde(skip_serializing_if = "Option::is_none")]
    pdf: Option<PdfView<'a>>,
}

/// What a page takes from an existing PDF.
#[derive(Serialize)]
struct PdfView<'a> {
    source: &'a str,
    /// Counts from 0.
    page: usize,
    /// Which block of the document it is, and whether this is its first page, the second one and so on.
    block: usize,
    part: usize,
    /// Pieces that follow each other and move together: the first one, the one after the last, the height that divides
    /// them, and how far both sides have moved down. `None` if the page is used as a whole.
    pieces: Option<Vec<Pieces>>,
    /// How many of these lie below everything that the template adds behind the text.
    behind: usize,
    /// The shapes and the texts, by their numbers.
    shapes: Vec<(usize, Bounds)>,
    frames: Vec<(usize, Bounds)>,
}

type Pieces = (u32, u32, f32, f32, f32);

/// What to draw: objects behind the text, shading, lines, text, and then all other objects with the text in them.
#[derive(Serialize)]
struct LayerView<'a> {
    objects: Vec<ObjectView<'a>>,
    shading: Vec<(Bounds, Color)>,
    lines: Vec<(Bounds, Color)>,
    text: Vec<TextLine>,
    cells: Vec<CellView>,
    /// Only on request, because typing is faster without it.
    #[serde(skip_serializing_if = "Option::is_none")]
    paragraphs: Option<Vec<ParagraphView>>,
}

/// How far a paragraph reaches on a page, also if it's empty.
#[derive(Serialize)]
struct ParagraphView {
    story: u8,
    paragraph: usize,
    /// The left edge of its column, table cell or text box.
    x: f32,
    top: f32,
    bottom: f32,
    /// The text box around it, by its position in the objects of the layer.
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    container: Option<usize>,
}

#[derive(Serialize)]
struct ObjectView<'a> {
    story: u8,
    /// Counts the images, barcodes, shapes and fields of the story from the top, without those in a line of text.
    object: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    behind: bool,
    drawing: Drawing<'a>,
}

/// What the pages are drawn with.
#[derive(Clone, Copy)]
struct Assets<'a> {
    fonts: &'a Fonts,
    images: &'a Images,
}

/// What an image, barcode, shape or field looks like. Positions count from its top left corner.
#[derive(Serialize, Default)]
struct Drawing<'a> {
    /// The name of an image.
    source: Option<&'a str>,
    /// Where the whole image goes, if it doesn't fill its room exactly. What reaches out of the room is cut off.
    #[serde(skip_serializing_if = "Option::is_none")]
    place: Option<Bounds>,
    /// The input that has the image, if there is none in the sample.
    #[serde(skip_serializing_if = "Option::is_none")]
    input: Option<&'a str>,
    /// What kind of field it is. Its text ends at its edges.
    #[serde(skip_serializing_if = "Option::is_none")]
    field: Option<FieldKind>,
    paths: Vec<PathView>,
    /// The text below a barcode or in a field.
    runs: Vec<GlyphRun>,
    /// Why a barcode can't be made, which has an example in its place, or an image can't be found, or what's wrong with
    /// the text in a field.
    problem: Option<&'a str>,
}

#[derive(Serialize, Default)]
struct PathView {
    /// In the notation of SVG.
    path: String,
    fill: Option<Color>,
    stroke: Option<Color>,
    /// Of the stroke.
    width: f32,
    /// Whether the stroke has round ends and corners.
    #[serde(rename = "isRound", skip_serializing_if = "std::ops::Not::not")]
    is_round: bool,
}

/// One line of text. Its content comes from [`Engine::editor_line`] and never changes for the same `id` and `line`.
#[derive(Serialize)]
struct TextLine {
    id: u32,
    /// The number of the line in its paragraph. For a number or bullet it's the number of lines.
    line: usize,
    story: u8,
    paragraph: usize,
    x: f32,
    y: f32,
    /// The text box around it, by its position in [`LayerView::objects`].
    #[serde(rename = "box", skip_serializing_if = "Option::is_none")]
    container: Option<usize>,
}

#[derive(Serialize)]
struct CellView {
    story: u8,
    /// The first paragraph in the cell.
    paragraph: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

#[derive(Serialize)]
struct LineView<'a> {
    highlights: Vec<(Bounds, Color)>,
    /// Backgrounds of variables and page numbers.
    chips: Vec<(Bounds, PieceKind)>,
    /// Images, barcodes and fields, and where they are in the paragraph.
    pictures: Vec<(Bounds, Drawing<'a>, usize)>,
    runs: Vec<GlyphRun>,
    /// Lines under and through the text.
    strokes: Vec<(Bounds, Color)>,
}

#[derive(Serialize)]
struct GlyphRun {
    face: usize,
    size: f32,
    color: Color,
    /// Glyph number, x and y, one after the other.
    glyphs: Vec<f32>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GlyphOutline {
    units_per_em: u16,
    /// In the notation of SVG, with y pointing up. All positions are relative to the one before, so that the outlines
    /// of several glyphs can be joined into one path.
    path: String,
}

impl Engine {
    /// Starts editing a document, and returns the number of pages. Unlike for a finished template, variables that
    /// don't fit the inputs are fine: they show up as problems on the page.
    pub fn editor_open(&mut self, json: &str, show_names: bool) -> Result<usize> {
        let template = Rc::new(Template::read(json)?);
        let filler = Filler::new(&template, values(show_names));
        let (first, even) = (template.first_page.as_ref(), template.even_pages.as_ref());
        let furniture = [
            Some(&template.header),
            Some(&template.footer),
            first.map(|first| &first.header),
            first.map(|first| &first.footer),
            even.map(|even| &even.header),
            even.map(|even| &even.footer),
        ];
        let furniture = furniture.map(|blocks| blocks.map(|blocks| filler.furniture(blocks, "")).unwrap_or_default());
        let known = Known::default();
        let substitutes = Rc::new(template.font_substitutes.clone());
        let mut shaper = shaper(&mut self.fonts, &template, &substitutes, &self.next_id, Some(&known));
        let width = template.page.text_width();
        let body = filler.blocks(&template.body, "");
        let body = body.iter().map(|block| Shaped::new(&mut shaper, block, width, PageNumbers::NONE)).collect();
        let mut editor = Editor {
            substitutes: substitutes.clone(),
            show_names,
            body,
            furniture,
            pages: Vec::new(),
            extra: 0,
            places: Vec::new(),
            rooms: Rooms::default(),
            known_rooms: BTreeMap::new(),
            placed: BTreeMap::new(),
            nothing: Page::default(),
            wraps: Wraps::default(),
            template: template.clone(),
        };
        editor.paginate(&mut shaper);
        let pages = editor.pages.len();
        self.editor = Some(editor);
        Ok(pages)
    }

    /// Replaces some blocks of a story, and returns the number of pages.
    pub fn editor_splice(&mut self, story: Story, at: usize, delete: usize, blocks: &str) -> Result<usize> {
        let invalid = |message: String| Error::new(Code::InvalidTemplate, message);
        let mut blocks: Vec<template::Block> =
            json::read(blocks).map_err(|e| invalid(format!("Blocks can't be read: {e}.")))?;
        template::fill_empty_cells(&mut blocks);
        let editor = self.editor.as_mut().ok_or_else(not_open)?;
        let furniture = (story as usize).checked_sub(1).map(|number| &mut editor.furniture[number]);
        let length = furniture.as_ref().map_or(editor.body.len(), |blocks| blocks.len());
        if at.checked_add(delete).is_none_or(|end| end > length) {
            return Err(invalid(format!("There are no {delete} blocks at {at}.")));
        }
        let (template, substitutes) = (editor.template.clone(), editor.substitutes.clone());
        let filler = Filler::new(&template, values(editor.show_names));
        let known = Known::default();
        let mut shaper = shaper(&mut self.fonts, &template, &substitutes, &self.next_id, Some(&known));
        if let Some(furniture) = furniture {
            furniture.splice(at..at + delete, filler.furniture(&blocks, ""));
            editor.known_rooms.clear();
            editor.placed.clear();
        } else {
            editor.body[at..at + delete].iter().for_each(|block| block.remember(&known));
            let width = template.page.text_width();
            let filled = filler.blocks(&blocks, "");
            let shaped = filled.iter().map(|block| Shaped::new(&mut shaper, block, width, PageNumbers::NONE));
            editor.body.splice(at..at + delete, shaped);
        }
        editor.paginate(&mut shaper);
        Ok(editor.pages.len())
    }

    /// Sets how many empty pages there are after those of the document, and returns the number of all pages. They show
    /// headers and footers that no other page has as long as the text is this short.
    pub fn editor_extra_pages(&mut self, count: usize) -> Result<usize> {
        let editor = self.editor.as_mut().ok_or_else(not_open)?;
        let own = editor.pages.len() - editor.extra;
        if count != editor.extra && furniture(&editor.template, &editor.furniture).has_numbers() {
            editor.placed.clear();
        }
        editor.extra = count;
        editor.pages.resize_with(own + count, Page::default);
        Ok(editor.pages.len())
    }

    /// Says which family has the letters that a font from an existing PDF doesn't have, for all of them. This only
    /// counts for blocks that come later.
    pub fn editor_substitutes(&mut self, families: &str) -> Result<()> {
        let invalid = |e| Error::new(Code::InvalidTemplate, format!("Font families can't be read: {e}."));
        let families = json::read(families).map_err(invalid)?;
        self.editor.as_mut().ok_or_else(not_open)?.substitutes = Rc::new(families);
        Ok(())
    }

    /// The width and height of the pages, how many like this follow each other, and whether they come from a PDF.
    pub fn editor_sizes(&self) -> Result<Vec<(f32, f32, usize, bool)>> {
        let editor = self.editor.as_ref().ok_or_else(not_open)?;
        let usual = &editor.template.page;
        let mut sizes: Vec<(f32, f32, usize, bool)> = Vec::new();
        for page in &editor.pages {
            let [width, height] = page.pdf.as_ref().map_or([usual.width, usual.height], |sheet| sheet.page.size);
            let is_from_pdf = page.pdf.is_some();
            match sizes.last_mut().filter(|last| (last.0, last.1, last.3) == (width, height, is_from_pdf)) {
                Some(last) => last.2 += 1,
                None => sizes.push((width, height, 1, is_from_pdf)),
            }
        }
        Ok(sizes)
    }

    /// The editor, with the header and footer of this page.
    fn editor_at(&mut self, page: usize) -> Result<&Editor> {
        let editor = self.editor.as_mut().ok_or_else(not_open)?;
        let furniture = furniture(&editor.template, &editor.furniture);
        let count = editor.pages.len();
        if editor.pages.get(page).is_some_and(|page| page.pdf.is_none()) {
            let place = || {
                let mut shaper = shaper(&mut self.fonts, &editor.template, &editor.substitutes, &self.next_id, None);
                furniture.place(&mut shaper, PageNumbers { page: page + 1, count })
            };
            editor.placed.entry(furniture.same_as(page)).or_insert_with(place);
        }
        Ok(editor)
    }

    /// Everything on a page except the letters. `with_paragraphs` also says how far each paragraph reaches.
    pub fn editor_page(&mut self, page: usize, with_paragraphs: bool) -> Result<String> {
        self.editor_at(page)?;
        let editor = self.editor.as_ref().ok_or_else(not_open)?;
        let (Some(below), Some(text)) = (editor.layer(Story::Header, page), editor.layer(Story::Body, page)) else {
            return Ok("null".into());
        };
        let area = editor.rooms.get(page).area;
        let (top, bottom) = text.pdf.as_ref().map_or((area.top, area.bottom), |pdf| (pdf.page.top, pdf.page.bottom));
        let assets = Assets { fonts: &self.fonts, images: &self.images };
        let layers = [below, text].map(|layer| {
            let paragraphs = with_paragraphs.then(|| layer.text.iter().map(paragraph_view).collect());
            LayerView { paragraphs, ..layer_view(assets, layer) }
        });
        let pdf = text.pdf.as_ref().map(|sheet| pdf_view(text, sheet));
        Ok(json(&PageView { top, bottom, layers, pdf }))
    }

    /// What to draw for one line of text. Positions count from the top left corner of the paragraph.
    pub fn editor_line(&mut self, story: Story, page: usize, paragraph: usize, line: usize) -> Result<String> {
        self.editor_at(page)?;
        let editor = self.editor.as_ref().ok_or_else(not_open)?;
        let assets = Assets { fonts: &self.fonts, images: &self.images };
        let texts = editor.layer(story, page).into_iter().flat_map(|layer| &layer.text);
        for placed in texts.filter(|placed| placed.story == story && placed.index == paragraph) {
            if (placed.from..placed.to).contains(&line) {
                return Ok(json(&line_view(assets, &placed.block, line)));
            }
            if let Some(label) = placed.label.as_ref().filter(|_| line == placed.block.lines.len()) {
                return Ok(json(&line_view(assets, &label.block, 0)));
            }
        }
        Ok("null".into())
    }

    /// The shape of a glyph.
    pub fn editor_outline(&self, face: usize, glyph: u32) -> String {
        let font = self.fonts.face(face).font();
        let mut pen = SvgPen::default();
        if let Some(outline) = font.outline_glyphs().get(GlyphId::new(glyph)) {
            let settings = DrawSettings::unhinted(Size::unscaled(), LocationRef::default());
            outline.draw(settings, &mut pen).ok();
        }
        json(&GlyphOutline { units_per_em: font.head().map_or(1000, |head| head.units_per_em()), path: pen.path })
    }

    /// Where the cursor is. Headers and footers are on every page, so the page has to be given for them.
    pub fn editor_caret(&mut self, story: Story, page: usize, place: Place) -> Result<Option<Caret>> {
        Ok(self.editor_at(page)?.caret(story, page, place))
    }

    /// The lines of a paragraph, also of those parts that are on other pages.
    pub fn editor_lines(&mut self, story: Story, page: usize, paragraph: usize) -> Result<Option<Lines>> {
        let start = Place { paragraph, offset: 0, trailing: false };
        let Some((_, placed, _)) = self.editor_at(page)?.find(story, page, start) else { return Ok(None) };
        let block = &placed.block;
        let start_of = |line| place_of(block, block.line_edge(line, false), Some(true)).offset;
        let mut starts: Vec<usize> = (0..block.lines.len()).map(start_of).collect();
        starts.dedup();
        Ok(Some(Lines { starts, label: placed.label.as_ref().map(|label| label.block.text.clone()) }))
    }

    /// What is at a point on a page. With `beside`, only the text box counts that this paragraph is in, or only the text
    /// outside of all boxes if it isn't in one.
    pub fn editor_hit(
        &mut self,
        story: Story,
        page: usize,
        x: f32,
        y: f32,
        beside: Option<usize>,
    ) -> Result<Option<Hit>> {
        Ok(self.editor_at(page)?.hit(story, page, x, y, beside))
    }

    /// The parts of a page that are selected, as x, y, width and height. Text boxes only count if both ends are in the
    /// same one.
    pub fn editor_selection(&mut self, story: Story, page: usize, from: Place, to: Place) -> Result<Vec<[f32; 4]>> {
        Ok(self.editor_at(page)?.selection(story, page, from, to))
    }

    /// Where a key such as an arrow moves the cursor, or `None` if it stays.
    pub fn editor_step(
        &mut self,
        story: Story,
        page: usize,
        place: Place,
        step: Step,
        goal: Option<f32>,
    ) -> Result<Option<Stepped>> {
        Ok(self.editor_at(page)?.step(story, page, place, step, goal))
    }

    /// Which block an image, barcode or shape in this place belongs to. `None` if no block starts on the page. Things on
    /// pages of existing PDFs belong to the page, but move down together with what is above them. There, `None` says that
    /// it can't be here and move. For something that is already in the document, `object` is its number in the story.
    pub fn editor_anchor(
        &mut self,
        story: Story,
        page: usize,
        [x, y, width, height]: [f32; 4],
        object: Option<usize>,
    ) -> Result<Option<Anchor>> {
        self.editor_at(page)?;
        let editor = self.editor.as_ref().ok_or_else(not_open)?;
        if let Some(sheet) = editor.layer(story, page).and_then(|layer| layer.pdf.as_ref()) {
            let Shaped::PdfPage(shaped) = &editor.body[sheet.block] else { return Ok(None) };
            let before: usize = editor.body[..sheet.block].iter().map(Shaped::objects).sum();
            let own = object.and_then(|object| object.checked_sub(before)).filter(|own| *own < shaped.objects.len());
            let origin = shaped.origin_of(&self.next_id, sheet, Rect { x, y, width, height }, own);
            return Ok(origin.map(|origin| Anchor { block: sheet.block, y: y - origin }));
        }
        let starts = || {
            let starts = editor.layer(story, page).into_iter().flat_map(|layer| &layer.starts);
            starts.filter(|start| start.story == story)
        };
        let found = starts().rfind(|start| start.y <= y + SLACK).or_else(|| starts().next());
        Ok(found.map(|start| Anchor { block: start.block, y: start.y }))
    }

    /// The blocks that start on a page, each with its height there. What has a place of its own starts together with the
    /// block that it belongs to.
    pub fn editor_starts(&mut self, story: Story, page: usize) -> Result<Vec<(usize, f32)>> {
        let layer = self.editor_at(page)?.layer(story, page);
        let starts = layer.into_iter().flat_map(|layer| &layer.starts).filter(|start| start.story == story);
        Ok(starts.map(|start| (start.block, start.y)).collect())
    }
}

fn bounds(rect: Rect) -> Bounds {
    (rect.x, rect.y, rect.width, rect.height)
}

fn layer_view<'a>(assets: Assets, layer: &'a Page) -> LayerView<'a> {
    let fill = |fill: &page::Fill| (bounds(fill.rect), fill.color);
    let mut text = Vec::new();
    for placed in &layer.text {
        let &PlacedText { index: paragraph, container, x, .. } = placed;
        let (story, y) = (placed.story as u8, placed.top());
        if let Some(label) = &placed.label {
            let (id, line) = (label.block.id, placed.block.lines.len());
            text.push(TextLine { id, line, story, paragraph, x: label.x, y: label.y, container });
        }
        let lines = placed.new_lines().filter(|_| !placed.block.text.is_empty()).flatten();
        let id = placed.block.id;
        text.extend(lines.map(|line| TextLine { id, line, story, paragraph, x, y, container }));
    }
    let cells = layer.cells.iter().map(|cell| {
        let Rect { x, y, width, height } = cell.rect;
        CellView { story: cell.story as u8, paragraph: cell.index, x, y, width, height }
    });
    LayerView {
        objects: layer.objects.iter().map(|placed| object_view(assets, placed)).collect(),
        shading: layer.shading.iter().map(fill).collect(),
        lines: layer.lines.iter().map(fill).collect(),
        text,
        cells: cells.collect(),
        paragraphs: None,
    }
}

fn paragraph_view(placed: &PlacedText) -> ParagraphView {
    let &PlacedText { index: paragraph, container, from, to, .. } = placed;
    let (top, bottom) = (placed.extent(from).0, placed.extent(to - 1).1);
    ParagraphView { story: placed.story as u8, paragraph, x: placed.bounds.x, top, bottom, container }
}

fn pdf_view<'a>(page: &Page, sheet: &'a PdfSheet) -> PdfView<'a> {
    let runs = |pieces: Vec<PlacedPiece>| {
        let mut runs: Vec<Pieces> = Vec::new();
        for PlacedPiece { piece, split, above, below } in pieces {
            match runs.last_mut().filter(|(_, end, ..)| *end == piece) {
                Some((_, end, a, b, c)) if (*a, *b, *c) == (split, above, below) => *end += 1,
                _ => runs.push((piece, piece + 1, split, above, below)),
            }
        }
        runs
    };
    let pieces = page.pieces().map(|pieces| [runs(pieces.behind), runs(pieces.in_front)]);
    let behind = pieces.as_ref().map_or(0, |[behind, _]| behind.len());
    // Where the text of each frame is on this page.
    let mut frames = Vec::new();
    for ((index, frame), ends) in sheet.page.frames.iter().flatten().enumerate().zip(sheet.firsts.windows(2)) {
        let is_inside = |paragraph: usize| (sheet.first + ends[0]..sheet.first + ends[1]).contains(&paragraph);
        let texts = page.text.iter().filter(|text| is_inside(text.index));
        let texts = texts.map(|text| (text.y, text.extent(text.to - 1).1));
        let cells = page.cells.iter().filter(|cell| is_inside(cell.index));
        let places = texts.chain(cells.map(|cell| (cell.rect.y, cell.rect.bottom())));
        if let Some((top, bottom)) = places.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1))) {
            frames.push((index, (frame.rect.x, top, frame.rect.width, bottom - top)));
        }
    }
    PdfView {
        source: &sheet.page.source,
        page: sheet.page.page,
        block: sheet.block,
        part: sheet.part,
        pieces: pieces.map(|pieces| pieces.concat()),
        behind,
        shapes: sheet.shapes.iter().map(|shape| (shape.index, bounds(shape.rect))).collect(),
        frames,
    }
}

fn object_view<'a>(assets: Assets, placed: &'a PlacedObject) -> ObjectView<'a> {
    let Rect { x, y, width, height } = placed.rect;
    let drawing = match &placed.object.kind {
        ObjectKind::Picture(kind) => draw_picture(assets, kind, placed.object.caption.as_ref(), [width, height]),
        ObjectKind::Shape { fill, border, .. } => {
            let outline = placed.object.outline(Rect { x: 0.0, y: 0.0, width, height });
            let Outline { steps, head } = outline.unwrap_or_default();
            let mut paths = Vec::new();
            let color = border.map(|border| border.color);
            // Lines have no inside.
            let fill = fill.filter(|_| steps.last() == Some(&shapes::Step::Close));
            let width = border.map_or(0.0, |border| border.width);
            paths.push(PathView { path: svg_path(&steps), fill, stroke: color, width, is_round: false });
            if !head.is_empty() {
                paths.push(PathView { path: svg_path(&head), fill: color, ..PathView::default() });
            }
            Drawing { paths, ..Drawing::default() }
        }
    };
    let (story, object, behind) = (placed.story as u8, placed.index, placed.is_behind());
    ObjectView { story, object, x, y, width, height, behind, drawing }
}

fn draw_picture<'a>(
    Assets { fonts, images }: Assets,
    kind: &'a PictureKind,
    caption: Option<&Caption>,
    [width, height]: [f32; 2],
) -> Drawing<'a> {
    let room = Rect { x: 0.0, y: 0.0, width, height };
    let barcode = match kind {
        PictureKind::Image(image) => {
            let picture = image.file.as_deref().filter(|_| image.fit != Fit::Stretch).and_then(|file| images.get(file));
            return Drawing {
                source: image.file.as_deref(),
                place: picture.map(|picture| bounds(pictures::place(picture.size, room, image.fit, image.anchor))),
                input: image.input.as_deref().filter(|_| image.file.is_none()),
                problem: image.problem.as_deref(),
                ..Drawing::default()
            };
        }
        PictureKind::Barcode(barcode) => barcode,
        PictureKind::Field(field) => {
            let mut paths = Vec::new();
            if field.fill.is_some() || field.border.is_some() {
                let (stroke, width) = field.border.map_or((None, 0.0), |border| (Some(border.color), border.width));
                let path = svg_path(&edges(field, room));
                paths.push(PathView { path, fill: field.fill, stroke, width, is_round: false });
            }
            if field.is_on {
                let (steps, line) = tick(field.kind, room);
                let color = Some(field.look.color);
                let (fill, stroke) = if line.is_some() { (None, color) } else { (color, None) };
                let width = line.unwrap_or(0.0);
                paths.push(PathView { path: svg_path(&steps), fill, stroke, width, is_round: true });
            }
            let mut runs = Vec::new();
            if let Some(caption) = caption {
                for line in 0..caption.block.lines.len() {
                    runs.extend(glyph_runs(&caption.block.glyphs(fonts, line), [caption.x, caption.y]));
                }
            }
            let (field, problem) = (Some(field.kind), field.problem.as_deref());
            return Drawing { field, paths, runs, problem, ..Drawing::default() };
        }
    };
    let mut path = String::new();
    for Rect { x, y, width, height } in bars(barcode, caption, room) {
        write!(path, "M{x} {y}h{width}v{height}h-{width}z").ok();
    }
    let runs = caption.map(|caption| glyph_runs(&caption.block.glyphs(fonts, 0), [caption.x, caption.y]));
    Drawing {
        paths: vec![PathView { path, fill: Some(barcode.color), ..PathView::default() }],
        runs: runs.unwrap_or_default(),
        problem: barcode.problem.as_deref(),
        ..Drawing::default()
    }
}

fn svg_path(steps: &[shapes::Step]) -> String {
    let mut path = String::new();
    for step in steps {
        match step {
            shapes::Step::Move((x, y)) => write!(path, "M{x} {y}"),
            shapes::Step::Line((x, y)) => write!(path, "L{x} {y}"),
            shapes::Step::Curve(a, b, to) => write!(path, "C{} {} {} {} {} {}", a.0, a.1, b.0, b.1, to.0, to.1),
            shapes::Step::Close => write!(path, "Z"),
        }
        .ok();
    }
    path
}

fn line_view<'a>(assets: Assets, block: &'a TextBlock, line: usize) -> LineView<'a> {
    let glyphs = block.glyphs(assets.fonts, line);
    let (mut chips, mut pictures) = (Vec::new(), Vec::new());
    for part in glyphs.clusters.chunk_by(|a, b| a.brush.chip == b.brush.chip).filter(|part| part[0].brush.chip > 0) {
        let (first, last) = (&part[0], &part[part.len() - 1]);
        let piece = &block.pieces[usize::from(first.brush.chip) - 1];
        if let Some(picture) = &piece.picture {
            let ShapedPicture { kind, width, height, caption, .. } = &**picture;
            let drawing = draw_picture(assets, kind, caption.as_ref(), [*width, *height]);
            let top = glyphs.baseline - picture.ascent();
            pictures.push(((first.x, top, *width, *height), drawing, piece.start));
        } else if piece.kind != PieceKind::Tab {
            let (above, below) = (first.metrics.ascent, first.metrics.descent);
            let place = (first.x, glyphs.baseline - above, last.x + last.width - first.x, above + below);
            chips.push((place, piece.kind));
        }
    }
    let mark = |mark: Mark| (bounds(mark.rect), Color(mark.color));
    LineView {
        highlights: glyphs.highlights().into_iter().map(mark).collect(),
        chips,
        pictures,
        runs: glyph_runs(&glyphs, [0.0, 0.0]),
        strokes: glyphs.decorations(&glyphs.clusters).into_iter().map(mark).collect(),
    }
}

/// The letters of a line, moved by this much.
fn glyph_runs(line: &LineGlyphs, [left, top]: [f32; 2]) -> Vec<GlyphRun> {
    let look = |c: &Cluster| (c.face, c.size, c.brush.color, c.is_picture);
    let runs = line.clusters.chunk_by(|a, b| look(a) == look(b)).filter(|part| !part[0].is_picture).map(|part| {
        let (face, size, color, _) = look(&part[0]);
        let visible = part.iter().filter(|cluster| !cluster.is_line_break);
        let glyphs = visible.flat_map(|cluster| &line.glyphs[cluster.glyphs.clone()]);
        let glyphs = glyphs.flat_map(|glyph| [glyph.id as f32, left + glyph.x, top + glyph.y]).collect();
        GlyphRun { face, size, color: Color(color), glyphs }
    });
    runs.collect()
}

fn not_open() -> Error {
    Error::new(Code::InvalidTemplate, "No document is being edited.")
}

fn values(show_names: bool) -> Values<'static> {
    if show_names { Values::Names } else { Values::Sample }
}

fn shaper<'a>(
    fonts: &'a mut Fonts,
    template: &'a Template,
    substitutes: &'a BTreeMap<String, String>,
    next_id: &'a Cell<u32>,
    known: Option<&'a Known>,
) -> Shaper<'a> {
    Shaper {
        fonts,
        fallback: &template.fallback_fonts,
        substitutes,
        numbering: template.page_numbers,
        next_id,
        max_height: template.page.text_height(),
        known,
    }
}

fn furniture<'a>(template: &'a Template, blocks: &'a [Vec<Block>; 6]) -> Furniture<'a> {
    let [header, footer, first_header, first_footer, even_header, even_footer] = blocks;
    let first = Pair { header: first_header, footer: first_footer };
    let even = Pair { header: even_header, footer: even_footer };
    Furniture {
        page: &template.page,
        usual: Pair { header, footer },
        first: template.first_page.as_ref().map(|_| first),
        even: template.even_pages.as_ref().map(|_| even),
        numbering: template.page_numbers,
    }
}

fn json(value: &impl Serialize) -> String {
    serde_json::to_string(value).unwrap_or_default()
}

impl Editor {
    /// Works out anew what goes on which page.
    fn paginate(&mut self, shaper: &mut Shaper) {
        number(shaper, &mut self.body);
        let furniture = furniture(&self.template, &self.furniture);
        let has_numbers = furniture.has_numbers();
        let page = &self.template.page;
        let paper = Paper { size: [page.width, page.height], next_id: shaper.next_id, wraps: &self.wraps };
        let known = &mut self.known_rooms;
        let (mut pages, rooms) = layout::paginate(&self.body, paper, |count| {
            let key = if has_numbers { count } else { 0 };
            known.entry(key).or_insert_with(|| furniture.rooms(shaper, count)).clone()
        });
        add_page_numbers(shaper, &mut pages);
        pages.resize_with(pages.len() + self.extra, Page::default);
        if pages.len() != self.pages.len() && has_numbers {
            self.placed.clear();
        }
        self.places = vec![(Vec::new(), None); self.body.iter().map(Shaped::paragraphs).sum()];
        for (p, page) in pages.iter().enumerate() {
            for placed in page.text.iter().filter(|placed| !placed.repeated) {
                let (pages, container) = &mut self.places[placed.index];
                pages.push(p);
                *container = box_around(page, placed);
            }
        }
        (self.pages, self.rooms) = (pages, rooms);
    }

    /// The part of a page with this story: the text, or header and footer.
    fn layer(&self, story: Story, page: usize) -> Option<&Page> {
        let body = self.pages.get(page)?;
        match story {
            Story::Body => Some(body),
            _ if body.pdf.is_some() => Some(&self.nothing),
            _ => self.placed.get(&furniture(&self.template, &self.furniture).same_as(page)),
        }
    }

    /// The text box that a paragraph is in, by its number among the objects of the story.
    fn box_of(&self, story: Story, page: usize, paragraph: usize) -> Option<usize> {
        if story == Story::Body {
            return self.places.get(paragraph)?.1;
        }
        let layer = self.layer(story, page)?;
        box_around(layer, texts(layer, story).find(|placed| placed.index == paragraph)?)
    }

    fn paragraph_count(&self, story: Story, page: usize) -> usize {
        if story == Story::Body {
            return self.places.len();
        }
        self.layer(story, page).map_or(0, |layer| texts(layer, story).map(|placed| placed.index + 1).max().unwrap_or(0))
    }

    /// Finds the cursor: its page, its paragraph, and what to draw.
    fn find(&self, story: Story, page: usize, place: Place) -> Option<(usize, &PlacedText, cursor::Caret)> {
        let given = [page];
        let pages =
            if story == Story::Body { self.places.get(place.paragraph)?.0.as_slice() } else { given.as_slice() };
        for page in pages {
            for placed in texts(self.layer(story, *page)?, story).filter(|placed| placed.index == place.paragraph) {
                let caret = placed.block.caret(cursor(&placed.block, place));
                if (placed.from..placed.to).contains(&caret.line) {
                    return Some((*page, placed, caret));
                }
            }
        }
        None
    }

    fn caret(&self, story: Story, page: usize, place: Place) -> Option<Caret> {
        let (page, placed, caret) = self.find(story, page, place)?;
        let (left, right) = placed.block.ends(caret.line);
        let rtl = placed.block.is_rtl();
        let x = placed.x + if rtl { caret.x.max(left) } else { caret.x.min(right) };
        let (y, height) = (placed.top() + caret.top, caret.bottom - caret.top);
        Some(Caret { page, x, y, height, rtl })
    }

    fn hit(&self, story: Story, page: usize, x: f32, y: f32, beside: Option<usize>) -> Option<Hit> {
        let layer = self.layer(story, page)?;
        if let Some(paragraph) = beside {
            return nearest(layer, story, self.box_of(story, page, paragraph), x, y);
        }
        // The last box is on top of the others. Boxes behind the text only get what isn't on a letter.
        let box_at = |is_behind: bool| {
            let has_text = |object: &&PlacedObject| object.story == story && !object.object.text.items.is_empty();
            let mut boxes = layer.objects.iter().rev().filter(has_text);
            boxes
                .find(|object| object.is_behind() == is_behind && object.rect.contains(x, y))
                .map(|object| object.index)
        };
        if let Some(container) = box_at(false) {
            return nearest(layer, story, Some(container), x, y);
        }
        let hit = nearest(layer, story, None, x, y);
        match box_at(true) {
            Some(container) if !hit.is_some_and(|hit| hit.on_text) => nearest(layer, story, Some(container), x, y),
            _ => hit,
        }
    }

    fn selection(&self, story: Story, page: usize, from: Place, to: Place) -> Vec<[f32; 4]> {
        let mut out = Vec::new();
        let Some(layer) = self.layer(story, page) else { return out };
        let [first, last] = [from, to].map(|place| self.box_of(story, page, place.paragraph));
        let container = first.filter(|_| first == last);
        let selected = texts(layer, story).filter(|p| (from.paragraph..=to.paragraph).contains(&p.index));
        for placed in selected.filter(|placed| box_around(layer, placed) == container) {
            let block = &placed.block;
            let start = if placed.index == from.paragraph { block.byte_at(from.offset) } else { 0 };
            let end = if placed.index == to.paragraph { block.byte_at(to.offset) } else { block.text.len() };
            for line in placed.from..placed.to {
                let (top, bottom) = placed.extent(line);
                let ends = block.ends(line);
                for (left, right) in block.selected(line, &(start..end), placed.index < to.paragraph) {
                    let (left, right) = if block.is_rtl() {
                        (left.max(ends.0.min(right)), right)
                    } else {
                        (left, right.min(ends.1.max(left)))
                    };
                    out.push([placed.x + left, top, right - left, bottom - top]);
                }
            }
        }
        out
    }

    fn step(&self, story: Story, page: usize, place: Place, step: Step, goal: Option<f32>) -> Option<Stepped> {
        if matches!(step, Step::Up | Step::Down) {
            return self.step_line(story, page, place, step == Step::Down, goal);
        }
        let (page, placed, caret) = self.find(story, page, place)?;
        let block = &placed.block;
        let cursor = cursor(block, place);
        let right = matches!(step, Step::Right | Step::WordRight);
        let moved = match step {
            Step::Left | Step::Right => block.step(cursor, right),
            Step::WordLeft | Step::WordRight => block.step_word(cursor, right),
            _ => Some(block.line_edge(caret.line, step == Step::LineEnd)),
        };
        let place = match moved {
            Some(moved) => {
                let forward = match step {
                    // If a variable goes on in the next line, stay on this one.
                    Step::LineStart | Step::LineEnd => step == Step::LineStart,
                    _ => moved.byte > cursor.byte,
                };
                Place { paragraph: place.paragraph, ..place_of(block, moved, Some(forward)) }
            }
            // At the edge of the paragraph, go on in the neighbouring one.
            None if right != block.is_rtl() => {
                let paragraph = self.neighbour(story, page, place.paragraph, true)?;
                Place { paragraph, offset: 0, trailing: false }
            }
            None => {
                let paragraph = self.neighbour(story, page, place.paragraph, false)?;
                let page = if story == Story::Body { *self.places[paragraph].0.first()? } else { page };
                let previous = texts(self.layer(story, page)?, story).find(|placed| placed.index == paragraph)?;
                Place { paragraph, offset: previous.block.length(), trailing: true }
            }
        };
        self.caret(story, page, place).map(|caret| Stepped { place, page: caret.page, goal: caret.x })
    }

    /// The paragraph before or after this one, in the same text box or also outside of all.
    fn neighbour(&self, story: Story, page: usize, paragraph: usize, forward: bool) -> Option<usize> {
        let container = self.box_of(story, page, paragraph);
        let is_beside = |other: &usize| self.box_of(story, page, *other) == container;
        if forward {
            (paragraph + 1..self.paragraph_count(story, page)).find(is_beside)
        } else {
            (0..paragraph).rev().find(is_beside)
        }
    }

    /// Moves to the next line up or down that is below or above the current horizontal position. In a table that is the
    /// cell above or below, as in Word.
    fn step_line(&self, story: Story, page: usize, place: Place, down: bool, goal: Option<f32>) -> Option<Stepped> {
        let (page, placed, caret) = self.find(story, page, place)?;
        let goal = goal.unwrap_or(placed.x + caret.x);
        let current = (page, placed.extent(caret.line));
        let is_beyond = |(page, (top, bottom)): (usize, (f32, f32))| {
            let (current_page, (current_top, current_bottom)) = current;
            if down {
                page > current_page || page == current_page && top >= current_bottom - SLACK
            } else {
                page < current_page || page == current_page && bottom <= current_top + SLACK
            }
        };
        let container = self.box_of(story, page, place.paragraph);
        let pages: Vec<usize> = match (story, down) {
            (Story::Body, true) if container.is_none() => (page..self.pages.len()).collect(),
            (Story::Body, false) if container.is_none() => (0..=page).rev().collect(),
            _ => vec![page],
        };
        for page in pages {
            let layer = self.layer(story, page)?;
            let texts = texts(layer, story).filter(|placed| box_around(layer, placed) == container);
            let lines = texts.flat_map(|placed| (placed.from..placed.to).map(move |line| (placed, line)));
            let mut lines: Vec<_> = lines
                .filter(|(placed, line)| is_beyond((page, placed.extent(*line))))
                .filter(|(placed, _)| is_in_column(layer, placed, goal))
                .collect();
            let distance = |(placed, line): &(&PlacedText, usize)| {
                let direction = if down { 1.0 } else { -1.0 };
                if layer.pdf.is_none() {
                    return direction * placed.extent(*line).0;
                }
                // In an existing PDF, text can be anywhere. It should go to what's below, not to something far beside.
                let aside = outside(goal, placed.bounds.x, placed.bounds.right());
                direction * placed.baseline(*line) + 3.0 * aside + TO_LETTERS * to_letters(placed, *line, goal)
            };
            lines.sort_by(|a, b| distance(a).total_cmp(&distance(b)));
            for (placed, line) in lines {
                let place = place_at(placed, line, goal);
                // On a line in the middle of a long variable there is no place for the cursor.
                let (page, found, caret) = self.find(story, page, place)?;
                if is_beyond((page, found.extent(caret.line))) {
                    return Some(Stepped { place, page, goal });
                }
            }
        }
        None
    }
}

/// The text of a story on a page, without copies of heading rows.
fn texts(layer: &Page, story: Story) -> impl Iterator<Item = &PlacedText> {
    layer.text.iter().filter(move |placed| placed.story == story && !placed.repeated)
}

fn box_around(layer: &Page, placed: &PlacedText) -> Option<usize> {
    placed.container.map(|container| layer.objects[container].index)
}

/// The place that is closest to a point, in this text box or outside of all.
fn nearest(layer: &Page, story: Story, container: Option<usize>, x: f32, y: f32) -> Option<Hit> {
    let is_here = |cell: &&page::PlacedCell| container.is_none() && cell.story == story && cell.rect.contains(x, y);
    let cell = layer.cells.iter().find(is_here).map(|cell| cell.rect);
    let line_of = |placed: &PlacedText| {
        (placed.from..placed.to - 1).find(|line| y < placed.extent(*line).1).unwrap_or(placed.to - 1)
    };
    let distance = |placed: &PlacedText| {
        let elsewhere = if cell.is_some_and(|cell| cell != placed.bounds) { 1e9 } else { 0.0 };
        let below = outside(y, placed.y, placed.extent(placed.to - 1).1);
        let beside = outside(x, placed.bounds.x, placed.bounds.right());
        if layer.pdf.is_none() {
            return elsewhere + below * 1e3 + beside;
        }
        let aside = to_letters(placed, line_of(placed), x);
        if below == 0.0 && aside == 0.0 {
            // On letters. Where lines overlap, the one whose middle is closer counts.
            let (top, bottom) = placed.extent(line_of(placed));
            return (y - top.midpoint(bottom)).abs() - 1e9;
        }
        elsewhere + below.hypot(beside) + TO_LETTERS * aside
    };
    let texts = texts(layer, story).filter(|placed| box_around(layer, placed) == container);
    let placed = texts.min_by(|a, b| distance(a).total_cmp(&distance(b)))?;
    let line = line_of(placed);
    let (top, bottom) = placed.extent(line);
    let chip = placed.block.chip_at(line, x - placed.x).filter(|_| y >= top && y < bottom);
    let piece = chip.and_then(|chip| placed.block.pieces.get(usize::from(chip).checked_sub(1)?));
    let picture = piece.filter(|piece| {
        let baseline = placed.baseline(line);
        let picture = piece.picture.as_ref();
        picture.is_some_and(|picture| y >= baseline - picture.ascent() && y < baseline + picture.depth)
    });
    Some(Hit { place: place_at(placed, line, x), on_text: chip.is_some(), picture: picture.map(|piece| piece.start) })
}

/// Whether a horizontal position belongs to the column that this text is in. The first and last cells of a row also get
/// what's beside the table.
fn is_in_column(layer: &Page, placed: &PlacedText, x: f32) -> bool {
    let bounds = placed.bounds;
    if x >= bounds.x - SLACK && x <= bounds.right() + SLACK {
        return true;
    }
    let is_beside = |cell: &&page::PlacedCell| {
        let Rect { y, .. } = cell.rect;
        cell.story == placed.story && y < bounds.bottom() - SLACK && cell.rect.bottom() > bounds.y + SLACK
    };
    let mut beside = layer.cells.iter().filter(is_beside).map(|cell| cell.rect);
    if x < bounds.x {
        !beside.any(|other| other.right() <= bounds.x + SLACK)
    } else {
        !beside.any(|other| other.x >= bounds.right() - SLACK)
    }
}

/// How far a horizontal position is from the letters of a line.
fn to_letters(placed: &PlacedText, line: usize, x: f32) -> f32 {
    let (left, right) = placed.block.reach(line);
    outside(x, placed.x + left, placed.x + right)
}

/// How far a position is from the space between two others.
fn outside(at: f32, from: f32, to: f32) -> f32 {
    (from - at).max(at - to).max(0.0)
}

fn place_at(placed: &PlacedText, line: usize, x: f32) -> Place {
    let cursor = placed.block.nearest(line, x - placed.x);
    Place { paragraph: placed.index, ..place_of(&placed.block, cursor, None) }
}

fn cursor(block: &TextBlock, place: Place) -> Cursor {
    Cursor { byte: block.byte_at(place.offset), trailing: place.trailing }
}

/// The place for a cursor. From the middle of a variable it moves on to the end in the given direction, or to the nearer
/// end if there is none.
fn place_of(block: &TextBlock, cursor: Cursor, forward: Option<bool>) -> Place {
    let (offset, moved) = block.position_at(cursor.byte, forward);
    Place { paragraph: 0, offset, trailing: cursor.trailing && !moved }
}

#[derive(Default)]
struct SvgPen {
    path: String,
    start: (f32, f32),
    current: (f32, f32),
}

impl SvgPen {
    fn add(&mut self, command: char, points: &[(f32, f32)]) {
        self.path.push(command);
        for (i, (x, y)) in points.iter().enumerate() {
            let space = if i > 0 { " " } else { "" };
            write!(self.path, "{space}{} {}", x - self.current.0, y - self.current.1).ok();
        }
        self.current = points[points.len() - 1];
    }
}

impl OutlinePen for SvgPen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.add('m', &[(x, y)]);
        self.start = self.current;
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.add('l', &[(x, y)]);
    }

    fn quad_to(&mut self, cx: f32, cy: f32, x: f32, y: f32) {
        self.add('q', &[(cx, cy), (x, y)]);
    }

    fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
        self.add('c', &[(ax, ay), (bx, by), (x, y)]);
    }

    fn close(&mut self) {
        self.path.push('z');
        self.current = self.start;
    }
}
