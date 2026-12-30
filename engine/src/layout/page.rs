//! What is on a page, and where.

use super::flow::Shaped;
use super::objects::ShapedObject;
use super::text::{Cluster, Label, LineGlyphs, PageNumbers, ShapedPicture, TextBlock};
use crate::content::PdfPage;
use crate::template::{Color, OriginalRow, Wrap};
use std::cell::RefCell;
use std::rc::Rc;

/// One of the separate texts of a document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Story {
    Body = 0,
    Header = 1,
    Footer = 2,
    /// Header and footer of the first page, if they are different there.
    FirstHeader = 3,
    FirstFooter = 4,
    /// Those of all pages with an even number, if they are different there.
    EvenHeader = 5,
    EvenFooter = 6,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

/// Whether two positions are the same, except for rounding.
fn is_same(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.01
}

/// The content of a page. Header and footer are one of their own, below the text of the page.
#[derive(Default, Clone)]
pub struct Page {
    /// The blocks that start on this page.
    pub starts: Vec<Start>,
    /// Images, shapes and text boxes that aren't part of a line of text, in the order in which they are drawn.
    pub objects: Vec<PlacedObject>,
    /// The shading of table cells. It lies under the text and all lines.
    pub shading: Vec<Fill>,
    /// Table lines, between the shading and the text.
    pub lines: Vec<Fill>,
    pub text: Vec<PlacedText>,
    /// Table cells, for the editor.
    pub cells: Vec<PlacedCell>,
    /// Table rows whose lines and areas are taken from an existing PDF.
    pub rows: Vec<PlacedRow>,
    /// The page of an existing PDF that this is. It has its own size, and no header and footer.
    pub pdf: Option<PdfSheet>,
}

/// A page of an existing PDF, or one that it goes on on.
#[derive(Clone)]
pub struct PdfSheet {
    pub page: Rc<PdfPage>,
    /// Which block of the document it is.
    pub block: usize,
    /// 0 for the page itself, 1 for the next one and so on.
    pub part: usize,
    /// The number of its first paragraph.
    pub first: usize,
    /// The first paragraph in each frame and then each object, counted from that one, and the number of all.
    pub firsts: Rc<[usize]>,
    /// Frames with page numbers in them. They are only added when all pages are known.
    pub numbered: Vec<NumberedFrame>,
    /// The pieces that don't belong to text or tables.
    pub fixed: Vec<PlacedPiece>,
    pub shapes: Vec<PlacedShape>,
}

/// The pieces of the PDF that are on a page, in the order in which they're drawn. What the template adds behind the text
/// lies between the two.
#[derive(Debug, Default)]
pub struct PagePieces {
    pub behind: Vec<PlacedPiece>,
    pub in_front: Vec<PlacedPiece>,
}

#[derive(Clone)]
pub struct NumberedFrame {
    pub index: usize,
    /// The number of its first paragraph, counted from the first one of the page.
    pub first: usize,
    /// Where it starts on every page.
    pub y: f32,
    /// Whether it's on a page before this one, too.
    pub is_copy: bool,
    /// Most changes in a document don't change the page numbers, so it can stay as it was.
    pub shaped: Rc<RefCell<ShapedNumbers>>,
}

/// What a frame has in it with certain page numbers.
#[derive(Default)]
pub struct ShapedNumbers {
    pub numbers: Option<PageNumbers>,
    pub blocks: Vec<Shaped>,
}

/// A numbered piece of a page from an existing PDF. What's above a certain height moves down by one distance, and what's
/// below it by the other. That's how lines and boxes become longer. For everything else, both are the same.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedPiece {
    pub piece: u32,
    pub split: f32,
    pub above: f32,
    pub below: f32,
}

/// A shape of a page from an existing PDF, for the editor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlacedShape {
    pub index: usize,
    pub rect: Rect,
}

/// One or more rows of a table, and what belongs to them in an existing PDF.
#[derive(Clone)]
pub struct PlacedRow {
    pub original: Rc<OriginalRow>,
    pub top: f32,
    pub bottom: f32,
    /// The height in the PDF above which things move with the top, and below which with the bottom.
    pub split: f32,
    /// Whether they don't go on from an earlier page. Pictures are only on the first one.
    pub is_start: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Start {
    pub story: Story,
    /// Counts the blocks of the story from the top.
    pub block: usize,
    /// The height from which the images and shapes that belong to the block count.
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Fill {
    pub story: Story,
    pub rect: Rect,
    pub color: Color,
}

/// Some lines of one paragraph.
#[derive(Clone)]
pub struct PlacedText {
    pub story: Story,
    /// Counts the paragraphs of the story from the top, including those in table cells and text boxes.
    pub index: usize,
    pub block: Rc<TextBlock>,
    pub from: usize,
    pub to: usize,
    /// The left edge of the lines.
    pub x: f32,
    /// The top of line `from`.
    pub y: f32,
    /// The space that belongs to this paragraph: its column, its table cell or its text box.
    pub bounds: Rect,
    /// A copy of a heading row at the top of a further page.
    pub repeated: bool,
    pub label: Option<PlacedLabel>,
    /// The position of the text box in [`Page::objects`], if the text is in one.
    pub container: Option<usize>,
}

/// The number or bullet in front of a paragraph, and its top left corner.
#[derive(Clone)]
pub struct PlacedLabel {
    pub block: Rc<TextBlock>,
    pub x: f32,
    pub y: f32,
}

impl PlacedText {
    /// Where the first line of the paragraph is or would be, if this is only the rest of it.
    pub fn top(&self) -> f32 {
        self.y - self.block.lines[self.from].top
    }

    /// Top and bottom of a line on the page.
    pub fn extent(&self, line: usize) -> (f32, f32) {
        let line = self.block.lines[line];
        (self.top() + line.top, self.top() + line.bottom)
    }

    /// Where the letters of a line stand on the page.
    pub fn baseline(&self, line: usize) -> f32 {
        self.top() + self.block.baseline(line)
    }

    /// Where a picture in a line is. Pictures stand on the line, like letters. Fields can reach below it.
    pub fn picture_place(&self, line: &LineGlyphs, cluster: &Cluster, picture: &ShapedPicture) -> Rect {
        let y = self.top() + line.baseline - picture.ascent();
        Rect { x: self.x + cluster.x, y, width: cluster.width, height: picture.height }
    }

    /// Puts a number or bullet in front of the first line. Lines from an existing PDF have it already.
    pub fn with_label(mut self, label: Option<&Rc<Label>>) -> Self {
        self.label = label.filter(|_| self.from == 0).map(|label| {
            let (x, y) = self.block.label_place(label);
            PlacedLabel { block: label.block.clone(), x: self.x + x, y: self.top() + y }
        });
        self
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PlacedCell {
    pub story: Story,
    /// The index of the first paragraph in the cell.
    pub index: usize,
    pub rect: Rect,
}

#[derive(Clone)]
pub struct PlacedObject {
    pub story: Story,
    /// Counts the images and shapes of the story from the top, without those in a line of text.
    pub index: usize,
    pub object: Rc<ShapedObject>,
    pub rect: Rect,
}

impl PlacedObject {
    /// Whether it lies under the text.
    pub fn is_behind(&self) -> bool {
        self.object.placement.is_some_and(|placement| placement.wrap == Wrap::Behind)
    }
}

impl Page {
    /// Adds the background of a table cell. Neighbours with the same colour become one area. Otherwise, thin lines would
    /// shine through between them on many screens.
    pub fn shade(&mut self, fill: Fill) {
        if let Some(Fill { rect, .. }) = self.shading.last_mut().filter(|last| last.is_like(&fill))
            && rect.y == fill.rect.y
            && rect.height == fill.rect.height
            && is_same(rect.right(), fill.rect.x)
        {
            rect.width = fill.rect.right() - rect.x;
        } else {
            self.shading.push(fill);
        }
    }

    /// Does the same for the backgrounds since `from` that lie directly below another one.
    pub fn join_shaded_rows(&mut self, from: usize) {
        let rows = self.shading.split_off(from);
        for fill in rows {
            let above = self.shading[from..].iter_mut().find(|above| {
                above.is_like(&fill)
                    && is_same(above.rect.x, fill.rect.x)
                    && is_same(above.rect.width, fill.rect.width)
                    && is_same(above.rect.bottom(), fill.rect.y)
            });
            match above {
                Some(above) => above.rect.height = fill.rect.bottom() - above.rect.y,
                None => self.shading.push(fill),
            }
        }
    }

    /// Puts an object with its text here. `first` is the number of the first paragraph in it.
    pub fn place_object(
        &mut self,
        story: Story,
        object: &Rc<ShapedObject>,
        index: usize,
        first: usize,
        x: f32,
        y: f32,
    ) -> Rect {
        let rect = Rect { x, y, width: object.width, height: object.height };
        self.objects.push(PlacedObject { story, index, object: object.clone(), rect });
        let container = Some(self.objects.len() - 1);
        for (i, item) in object.text.items.iter().enumerate() {
            let placed = PlacedText {
                story,
                index: first + i,
                block: item.block.clone(),
                from: 0,
                to: item.block.lines.len(),
                x: x + object.text_left + item.block.left,
                y: y + object.text_top + item.y,
                bounds: rect,
                repeated: false,
                label: None,
                container,
            };
            self.text.push(placed.with_label(item.label.as_ref()));
        }
        rect
    }

    pub fn is_empty(&self) -> bool {
        let has_text = !self.text.is_empty() || !self.cells.is_empty() || !self.starts.is_empty();
        !has_text && self.objects.is_empty() && self.lines.is_empty() && self.shading.is_empty() && self.pdf.is_none()
    }

    /// Counts the paragraphs and objects from other numbers than 0.
    pub fn count_from(&mut self, paragraph: usize, object: usize) {
        self.text.iter_mut().for_each(|text| text.index += paragraph);
        self.cells.iter_mut().for_each(|cell| cell.index += paragraph);
        self.objects.iter_mut().for_each(|placed| placed.index += object);
        self.pdf.iter_mut().for_each(|sheet| sheet.first += paragraph);
    }

    pub fn append(&mut self, mut other: Page) {
        let before = self.objects.len();
        other.text.iter_mut().filter_map(|text| text.container.as_mut()).for_each(|container| *container += before);
        self.starts.append(&mut other.starts);
        self.objects.append(&mut other.objects);
        self.shading.append(&mut other.shading);
        self.lines.append(&mut other.lines);
        self.text.append(&mut other.text);
        self.cells.append(&mut other.cells);
        self.rows.append(&mut other.rows);
    }
}

impl Fill {
    fn is_like(&self, other: &Fill) -> bool {
        self.story == other.story && self.color == other.color
    }

    /// Whether another area would make no difference.
    pub fn covers(&self, other: &Fill) -> bool {
        let is_within = |low: f32, high: f32| low <= high + 0.01;
        self.is_like(other)
            && is_within(self.rect.x, other.rect.x)
            && is_within(self.rect.y, other.rect.y)
            && is_within(other.rect.right(), self.rect.right())
            && is_within(other.rect.bottom(), self.rect.bottom())
    }
}
