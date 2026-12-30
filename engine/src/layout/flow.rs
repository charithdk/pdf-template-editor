//! Puts paragraphs, tables and objects below each other, page after page.

use super::lists::Numbering;
use super::objects::ShapedObject;
use super::original::ShapedPdfPage;
use super::page::{Page, PlacedText, Rect, Start, Story};
use super::table::ShapedTable;
use super::text::{Known, Label, PageNumbers, Shaper, TextBlock};
use super::wrap::{Obstacle, Part, Wrapped, Wraps, describe, wrap};
use crate::content::{Block, Format};
use crate::template::{Origin, Wrap};
use std::cell::Cell;
use std::rc::Rc;

/// Sizes are compared with this much slack, so rounding never moves a line to another page.
pub const SLACK: f32 = 0.01;
/// This much room always remains for text, however much there is around it.
pub const MIN_TEXT: f32 = 36.0;

/// A block with all its text shaped, ready to be placed.
#[derive(Clone)]
pub enum Shaped {
    Paragraph { block: Rc<TextBlock>, label: Option<Rc<Label>> },
    Table(Rc<ShapedTable>),
    Object(Rc<ShapedObject>),
    PageBreak,
    PdfPage(Rc<ShapedPdfPage>),
}

impl Shaped {
    pub fn new(shaper: &mut Shaper, block: &Block, width: f32, numbers: PageNumbers) -> Shaped {
        match block {
            Block::Paragraph(p) => Shaped::Paragraph { block: shaper.shape(p, width, numbers), label: None },
            Block::Table(t) => Shaped::Table(Rc::new(ShapedTable::new(shaper, t, width, numbers))),
            Block::Object(o) => Shaped::Object(Rc::new(ShapedObject::new(shaper, o, width, numbers))),
            Block::PageBreak => Shaped::PageBreak,
            Block::PdfPage(page) => Shaped::PdfPage(Rc::new(ShapedPdfPage::new(shaper, page))),
        }
    }

    pub fn paragraphs(&self) -> usize {
        match self {
            Shaped::Paragraph { .. } => 1,
            Shaped::Table(table) => table.paragraphs,
            Shaped::Object(object) => object.text.items.len(),
            Shaped::PageBreak => 0,
            Shaped::PdfPage(page) => page.paragraphs,
        }
    }

    pub fn each_text(&self, f: &mut impl FnMut(&Rc<TextBlock>)) {
        self.each_paragraph(&mut |block, _| f(block));
    }

    /// Goes through all paragraphs with their numbers and bullets.
    pub fn each_paragraph(&self, f: &mut impl FnMut(&Rc<TextBlock>, Option<&Rc<Label>>)) {
        match self {
            Shaped::Paragraph { block, label } => f(block, label.as_ref()),
            Shaped::Table(table) => {
                let cells = table.rows.iter().flat_map(|row| &row.cells);
                cells.flat_map(|cell| &cell.content.items).for_each(|item| f(&item.block, item.label.as_ref()));
            }
            Shaped::Object(object) => {
                object.text.items.iter().for_each(|item| f(&item.block, item.label.as_ref()));
            }
            Shaped::PdfPage(page) => page.each_paragraph(f),
            Shaped::PageBreak => {}
        }
    }

    /// How many images, barcodes and shapes it has, without those in a line of text.
    pub fn objects(&self) -> usize {
        match self {
            Shaped::Object(_) => 1,
            Shaped::PdfPage(page) => page.objects.len(),
            _ => 0,
        }
    }

    /// Keeps all text in case the block that replaces this one has the same.
    pub fn remember(&self, known: &Known) {
        let mut add = |block: &Rc<TextBlock>, label: Option<&Rc<Label>>| {
            known.add(block);
            label.iter().for_each(|label| known.add(&label.block));
        };
        self.each_paragraph(&mut add);
        if let Shaped::PdfPage(page) = self {
            page.each_numbered(&mut add);
        }
    }

    /// Whether it's taken out of the text, which goes on as if it weren't there or flows around it.
    fn is_floating(&self) -> bool {
        matches!(self, Shaped::Object(object) if object.placement.is_some())
    }
}

/// Gives every entry of a list its number or bullet. Those that are still right stay as they are.
pub fn number(shaper: &mut Shaper, blocks: &mut [Shaped]) {
    let mut numbering = Numbering::default();
    for block in blocks.iter_mut().filter(|block| !block.is_floating()) {
        match block {
            Shaped::Paragraph { block, label } => *label = shaper.label(&mut numbering, block, label.as_ref()),
            Shaped::Table(_) | Shaped::Object(_) | Shaped::PdfPage(_) => numbering.end(),
            Shaped::PageBreak => {}
        }
    }
}

/// The part of the page that a story may fill.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Area {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub bottom: f32,
}

impl Area {
    pub fn height(&self) -> f32 {
        self.bottom - self.top
    }
}

/// The part of a page that a story may fill, and what's in the way there.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Room {
    pub area: Area,
    pub obstacles: Vec<Obstacle>,
}

/// The room on the first page and on all others. They differ if the headers do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Rooms {
    pub first: Room,
    pub others: Room,
    /// The room on the third page, the fifth and so on, if odd and even pages differ.
    pub third: Option<Room>,
}

impl Rooms {
    /// The same room on every page.
    pub fn same(room: Room) -> Rooms {
        Rooms { first: room.clone(), others: room, third: None }
    }

    pub fn get(&self, page: usize) -> &Room {
        match &self.third {
            _ if page == 0 => &self.first,
            Some(third) if page.is_multiple_of(2) => third,
            _ => &self.others,
        }
    }
}

/// What stays the same between the stories of a document.
#[derive(Clone, Copy)]
pub struct Paper<'a> {
    /// Width and height of the pages.
    pub size: [f32; 2],
    pub next_id: &'a Cell<u32>,
    pub wraps: &'a Wraps,
}

pub struct Flow<'a> {
    paper: Paper<'a>,
    pub(super) story: Story,
    rooms: &'a Rooms,
    pub(super) pages: Vec<Page>,
    pub(super) area: Area,
    /// What text has to stay away from on this page.
    pub(super) obstacles: Vec<Obstacle>,
    /// Where the first block on this page goes.
    top: f32,
    pub(super) y: f32,
    /// Where the objects count from that belong to the current block, if it isn't at the same height.
    origin: Option<f32>,
    /// What's above the next block.
    above: Above,
    /// The numbers of the next paragraph, object and block.
    pub(super) next: usize,
    next_object: usize,
    block: usize,
    /// Objects that belong to the next block.
    pending: Vec<Pending>,
    /// Whether nothing more can go on this page, because it's one of an existing PDF.
    is_closed: bool,
}

#[derive(Clone)]
enum Above {
    /// Nothing, because it's the start of the document or of a page that somebody asked for.
    Start,
    Paragraph(Rc<TextBlock>),
    /// Something else, with a certain space below it. It isn't used at the bottom of a page.
    Other(f32),
}

impl Above {
    fn space_to(&self, below: Option<&Format>) -> f32 {
        match (self, below) {
            (Above::Start, below) => below.map_or(0.0, |below| below.space_before),
            (Above::Paragraph(above), Some(below)) => above.format.space_to(below),
            (Above::Paragraph(above), None) => above.format.space_after,
            (Above::Other(space), below) => space.max(below.map_or(0.0, |below| below.space_before)),
        }
    }
}

/// An object with its numbers, waiting for the block that it belongs to.
#[derive(Clone)]
struct Pending {
    object: Rc<ShapedObject>,
    block: usize,
    index: usize,
    first: usize,
}

/// What was there before an object and the block after it were placed.
struct Before {
    y: f32,
    starts: usize,
    objects: usize,
    text: usize,
    obstacles: usize,
}

/// Lays blocks out below each other, starting a new page whenever the area is full.
pub fn flow<'a>(paper: Paper<'a>, story: Story, rooms: &'a Rooms, blocks: &[Shaped]) -> Flow<'a> {
    let y = rooms.get(0).area.top;
    let mut flow = Flow { above: Above::Start, story, ..Flow::on_page(paper, rooms, 0, y, 0) };
    flow.blocks(blocks);
    flow.begin(|_, _| Some(()));
    flow
}

impl<'a> Flow<'a> {
    /// Starts at a certain height of a page, with something above it. `next` is the number of the first paragraph.
    pub(super) fn on_page(paper: Paper<'a>, rooms: &'a Rooms, page: usize, y: f32, next: usize) -> Flow<'a> {
        let Room { area, obstacles } = rooms.get(page).clone();
        Flow {
            paper,
            story: Story::Body,
            rooms,
            pages: vec![Page::default(); page + 1],
            area,
            obstacles,
            top: area.top,
            y,
            origin: None,
            above: Above::Other(0.0),
            next,
            next_object: 0,
            block: 0,
            pending: Vec::new(),
            is_closed: false,
        }
    }
}

impl Flow<'_> {
    pub(super) fn blocks(&mut self, blocks: &[Shaped]) {
        (0..blocks.len()).for_each(|number| self.block(blocks, number));
    }

    /// Places one of the blocks. Those after it matter as well, because headings stay with them.
    pub(super) fn block(&mut self, blocks: &[Shaped], number: usize) {
        self.block = number;
        if self.is_closed && !matches!(blocks[number], Shaped::PdfPage(_)) {
            self.is_closed = false;
            self.new_page();
            self.above = Above::Start;
        }
        match &blocks[number] {
            Shaped::PageBreak => {
                self.begin(|_, _| Some(()));
                self.mark_start();
                self.new_page();
                self.above = Above::Start;
            }
            Shaped::Paragraph { block, label } => self.paragraph(block, label.as_ref(), &blocks[number + 1..]),
            Shaped::Table(table) => self.table(table),
            Shaped::Object(object) => self.object(object),
            Shaped::PdfPage(page) => self.pdf_page(page),
        }
    }

    /// Adds the finished pages of an existing PDF.
    fn pdf_page(&mut self, page: &ShapedPdfPage) {
        self.begin(|_, _| Some(()));
        if self.page().is_empty() {
            self.pages.pop();
        }
        let start = Start { story: self.story, block: self.block, y: 0.0 };
        for (part, placed) in page.pages.iter().enumerate() {
            let mut placed = placed.clone();
            placed.count_from(self.next, self.next_object);
            placed.pdf.iter_mut().for_each(|sheet| sheet.block = self.block);
            placed.starts.extend((part == 0).then_some(start));
            self.pages.push(placed);
        }
        self.next += page.paragraphs;
        self.next_object += page.objects.len();
        self.is_closed = true;
    }

    pub(super) fn new_page(&mut self) {
        let Room { area, obstacles } = self.rooms.get(self.pages.len());
        (self.area, self.obstacles) = (*area, obstacles.clone());
        self.pages.push(Page::default());
        self.top = self.area.top;
        self.y = self.top;
        self.origin = None;
        self.above = Above::Other(0.0);
    }

    pub(super) fn page(&mut self) -> &mut Page {
        self.pages.last_mut().expect("there is always a page")
    }

    pub(super) fn next_area(&self) -> Area {
        self.rooms.get(self.pages.len()).area
    }

    /// Where everything ends, with the space below the last block.
    pub(super) fn end(&self) -> f32 {
        self.y + self.above.space_to(None)
    }

    pub(super) fn is_at_top(&self) -> bool {
        self.y <= self.top + SLACK
    }

    pub(super) fn fits(&self, height: f32) -> bool {
        self.y + height <= self.area.bottom + SLACK
    }

    /// Moves down by the space between the last block and the next. There's none at the top of a page that the text has
    /// flowed over to.
    pub(super) fn skip_gap(&mut self, below: Option<&Format>) {
        let is_start = matches!(self.above, Above::Start);
        if is_start || !self.is_at_top() {
            self.y += self.above.space_to(below);
        }
        if is_start && self.fits(MIN_TEXT) {
            self.top = self.y;
        }
    }

    pub(super) fn leave_gap(&mut self, space: f32) {
        self.above = Above::Other(space);
    }

    /// Notes that the current block starts here.
    pub(super) fn mark_start(&mut self) {
        let y = self.origin.take().unwrap_or(self.y);
        let start = Start { story: self.story, block: self.block, y };
        self.page().starts.push(start);
    }

    /// Moves something with this height and these left and right ends below everything that's in its way.
    pub(super) fn clear(&mut self, height: f32, left: f32, right: f32) {
        loop {
            let rect = Rect { x: self.area.left + left, y: self.y, width: right - left, height };
            let bottoms = self.obstacles.iter().filter(|obstacle| obstacle.meets(rect)).map(Obstacle::bottom);
            match bottoms.reduce(f32::max) {
                Some(bottom) => self.y = bottom,
                None => return,
            }
        }
    }

    /// Places the objects that belong to the next block, and then the start of the block itself with `start`. If that
    /// returns nothing, both go to the next page. It has to return something if the page is still empty, which is its
    /// second argument.
    pub(super) fn begin<T>(&mut self, start: impl Fn(&mut Self, bool) -> Option<T>) -> T {
        loop {
            let is_empty = self.is_at_top();
            let (y, obstacles) = (self.y, self.obstacles.len());
            let page = self.page();
            let (starts, objects, text) = (page.starts.len(), page.objects.len(), page.text.len());
            let before = Before { y, starts, objects, text, obstacles };
            if self.place_pending(is_empty)
                && let Some(started) = start(self, is_empty)
            {
                self.pending.clear();
                self.origin = Some(y);
                return started;
            }
            self.undo(before);
            self.new_page();
        }
    }

    fn undo(&mut self, before: Before) {
        self.y = before.y;
        self.obstacles.truncate(before.obstacles);
        let page = self.page();
        page.starts.truncate(before.starts);
        page.objects.truncate(before.objects);
        page.text.truncate(before.text);
    }

    /// Returns whether all pending objects have room on this page.
    fn place_pending(&mut self, is_empty: bool) -> bool {
        for pending in self.pending.clone() {
            let object = &pending.object;
            let Some(placement) = object.placement else { continue };
            let (x, y) = match placement.origin {
                Origin::Text => (self.area.left + placement.x, self.y + placement.y),
                Origin::Page => (placement.x, placement.y),
            };
            let is_wrapped = matches!(placement.wrap, Wrap::Square | Wrap::TopBottom);
            if is_wrapped && placement.origin == Origin::Text && !is_empty {
                let fits_later = placement.y + object.height <= self.next_area().height() + SLACK;
                if y + object.height > self.area.bottom + SLACK && fits_later {
                    return false;
                }
            }
            let [width, height] = self.paper.size;
            let (x, y) = (keep_inside(x, object.width, width), keep_inside(y, object.height, height));
            let start = Start { story: self.story, block: pending.block, y: self.y };
            self.page().starts.push(start);
            let rect = self.place_object(&pending, x, y);
            self.obstacles.extend(Obstacle::new(rect, placement.wrap));
        }
        true
    }

    fn place_object(&mut self, pending: &Pending, x: f32, y: f32) -> Rect {
        let Pending { object, index, first, .. } = pending;
        let story = self.story;
        self.page().place_object(story, object, *index, *first, x, y)
    }

    /// Numbers an object, and places it if it has a line of its own.
    fn object(&mut self, object: &Rc<ShapedObject>) {
        let pending = Pending { object: object.clone(), block: self.block, index: self.next_object, first: self.next };
        self.next_object += 1;
        self.next += object.text.items.len();
        if object.placement.is_some() {
            self.pending.push(pending);
            return;
        }
        self.skip_gap(None);
        let x = (self.area.width - object.width) * object.align.share();
        self.begin(|flow, is_empty| {
            flow.clear(object.height, x, x + object.width);
            (is_empty || flow.fits(object.height)).then_some(())
        });
        if !self.fits(object.height) && !self.is_at_top() {
            self.new_page();
        }
        self.mark_start();
        self.place_object(&pending, self.area.left + x, self.y);
        self.y += object.height;
        self.leave_gap(object.space_after);
    }

    fn paragraph(&mut self, block: &Rc<TextBlock>, label: Option<&Rc<Label>>, following: &[Shaped]) {
        let index = self.next;
        self.next += 1;
        self.skip_gap(Some(&block.format));
        if block.format.keep_with_next && !self.is_at_top() {
            let room = self.next_area().height();
            let needed = block.height() + kept_height(block, following, room);
            if !self.fits(needed) && needed <= room {
                self.new_page();
            }
        }
        let Wrapped { block: broken, parts } = self.begin(|flow, is_empty| flow.lines(block, is_empty));
        let mut page = 0;
        for part in &parts {
            while page < part.page {
                self.new_page();
                page += 1;
            }
            let height = broken.lines[part.to - 1].bottom - broken.lines[part.from].top;
            if part.from == 0 {
                self.mark_start();
            }
            let Area { left, width, .. } = self.area;
            let placed = PlacedText {
                story: self.story,
                index,
                block: broken.clone(),
                from: part.from,
                to: part.to,
                x: left + broken.left,
                y: part.y,
                bounds: Rect { x: left, y: part.y, width, height },
                repeated: false,
                label: None,
                container: None,
            };
            self.page().text.push(placed.with_label(label));
            self.y = part.y + height;
        }
        self.above = Above::Paragraph(broken);
    }

    /// Where the lines of a paragraph go. `None` if it should start on the next page.
    fn lines(&self, block: &Rc<TextBlock>, is_empty: bool) -> Option<Wrapped> {
        let parts = self.break_pages(block, is_empty)?;
        let is_in_the_way = parts.iter().any(|part| {
            let Room { area, obstacles } = self.room(part.page);
            let height = block.lines[part.to - 1].bottom - block.lines[part.from].top;
            let rect = Rect { x: area.left, y: part.y, width: area.width, height };
            obstacles.iter().any(|obstacle| obstacle.meets(rect))
        });
        if !is_in_the_way {
            return Some(Wrapped { block: block.clone(), parts });
        }
        let mut surroundings = vec![self.y, f32::from(u8::from(is_empty))];
        // All pages after these are like one of them.
        for page in 0..3 {
            let Room { area, obstacles } = self.room(page);
            surroundings.append(&mut describe(area, &obstacles));
        }
        let Paper { next_id, wraps, .. } = self.paper;
        wraps.get(block, surroundings, || wrap(block, next_id, self.y, is_empty, |page| self.room(page)))
    }

    /// The room on this page if the argument is 0, or on one of the following.
    fn room(&self, page: usize) -> Room {
        if page == 0 {
            return Room { area: self.area, obstacles: self.obstacles.clone() };
        }
        self.rooms.get(self.pages.len() - 1 + page).clone()
    }

    /// Splits the lines of a paragraph where pages end, as if nothing were in their way.
    fn break_pages(&self, block: &TextBlock, is_empty: bool) -> Option<Vec<Part>> {
        let total = block.lines.len();
        let mut parts = Vec::with_capacity(1);
        let (mut from, mut page, mut y, mut bottom) = (0, 0, self.y, self.area.bottom);
        while from < total {
            let start = block.lines[from].top;
            let fits = |bottom_of_line: f32| y + (bottom_of_line - start) <= bottom + SLACK;
            let fitting = block.lines[from..].iter().take_while(|line| fits(line.bottom)).count();
            let mut count = without_lonely_lines(from, fitting, total);
            if count == 0 {
                if page == 0 && !is_empty {
                    return None;
                }
                count = fitting.max(1); // nothing better is possible on an empty page
            }
            parts.push(Part { page, from, to: from + count, y });
            from += count;
            page += 1;
            let area = self.rooms.get(self.pages.len() - 1 + page).area;
            (y, bottom) = (area.top, area.bottom);
        }
        Some(parts)
    }
}

/// Moves something that would stick out of the page. If it's larger than the page, it covers all of it.
fn keep_inside(at: f32, size: f32, page: f32) -> f32 {
    let end = page - size;
    at.clamp(end.min(0.0), end.max(0.0))
}

/// How much must fit below a heading: the start of what follows it.
fn kept_height(block: &Rc<TextBlock>, following: &[Shaped], limit: f32) -> f32 {
    let mut height = 0.0;
    let mut above = Above::Paragraph(block.clone());
    // Objects between the heading and the text: those that text goes around, and those that it goes below.
    let (mut beside, mut between) = (0f32, 0f32);
    for next in following {
        match next {
            Shaped::PageBreak | Shaped::PdfPage(_) => break,
            Shaped::Table(table) => {
                height += above.space_to(None) + table.opening();
                break;
            }
            Shaped::Object(object) => match object.placement {
                None => {
                    height += above.space_to(None) + object.height;
                    break;
                }
                Some(placement) if placement.origin == Origin::Text => match placement.wrap {
                    Wrap::Square => beside = beside.max(placement.y + object.height),
                    Wrap::TopBottom => between += placement.y.max(0.0) + object.height,
                    Wrap::Behind | Wrap::Front => {}
                },
                Some(_) => {}
            },
            Shaped::Paragraph { block: next, .. } => {
                height += above.space_to(Some(&next.format)) + std::mem::take(&mut between);
                let reach = height + std::mem::take(&mut beside);
                if next.format.keep_with_next && height <= limit {
                    height = reach.max(height + next.height());
                    above = Above::Paragraph(next.clone());
                    continue;
                }
                let start = without_lonely_lines(0, 2.min(next.lines.len()), next.lines.len());
                height += if start == 0 { next.height() } else { next.lines[start - 1].bottom };
                height = height.max(reach);
                break;
            }
        }
    }
    height
}

/// Reduces the lines that go on this page so that neither the first nor the last line of a paragraph is ever alone.
pub fn without_lonely_lines(from: usize, fitting: usize, total: usize) -> usize {
    let remaining = total - from;
    if fitting >= remaining {
        return remaining;
    }
    let mut count = fitting;
    if remaining - count < 2 {
        count = remaining.saturating_sub(2);
    }
    if from == 0 && count < 2 { 0 } else { count }
}
