//! Pages of existing PDFs.
//!
//! The text of such a page is in frames, and its lines, areas and pictures are shapes. Each of them keeps its distance to
//! what is above it. So if a text or a table becomes longer, everything below it moves down, and on to further pages.
//! What nobody has changed stays exactly where it is, and is taken from the PDF.
//!
//! Some of them are repeated on every page. Those above the place where further pages start are the header, which moves
//! what is below it like everything else. Those below the place where pages end are the footer. If it becomes longer, it
//! uses the room below it, and then moves up. If a header or footer becomes so long that little room is left, it's only on
//! the page itself. Repeated things in between stay where they are.

use super::flow::{Area, Flow, MIN_TEXT, Paper, Room, Rooms, SLACK, Shaped};
use super::furniture::has_page_numbers;
use super::lists::Numbering;
use super::objects::ShapedObject;
use super::page::{NumberedFrame, Page, PagePieces, PdfSheet, PlacedObject, PlacedPiece, PlacedRow, PlacedShape};
use super::page::{PlacedText, Rect, ShapedNumbers, Story};
use super::text::{Label, PageNumbers, Shaper, TextBlock};
use super::wrap::Wraps;
use crate::content::{Block, Frame, PdfPage};
use crate::template::{Origin, PdfShape, Placement};
use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

/// Differences below this come from rounding. They move nothing.
const ROUNDING: f32 = 0.1;
/// Lines of text have some room above and below the letters. That much of it can overlap with something else.
const AIR: f32 = 3.0;
/// The ends of lines and boxes that are this close to each other move together.
const TOUCHING: f32 = 2.0;
/// How far from a text something can be that belongs to it, such as a tick box or a line to write on.
const BESIDE: f32 = 40.0;
const LOW: f32 = 36.0;
/// A line this close to a text goes to the next page with it.
const NEAR: f32 = 12.0;
/// Things next to each other stay on the same page if they take up less than this part of it.
const KEPT_TOGETHER: f32 = 0.3;
/// The same for text that stands alone, such as an address.
const KEPT_WHOLE: f32 = 0.12;
/// How much lower than usual the content of the page itself can go before some of it moves to the next one.
const LEEWAY: f32 = 14.0;
/// Headers and footers that have become longer are only repeated if this part of the page or more is left between them.
const LEAST_ROOM: f32 = 0.3;
/// A footer that has become longer keeps this distance to the end of the page, if it was there before.
const LOWER_MARGIN: f32 = 24.0;
/// How often to try where an object has to be in the PDF.
const MOST_TRIALS: usize = 30;

/// A page of an existing PDF with all its text shaped, and the pages that it takes up now.
pub struct ShapedPdfPage {
    frames: Vec<Vec<Shaped>>,
    pub objects: Vec<Rc<ShapedObject>>,
    pub paragraphs: usize,
    /// Their paragraphs and objects are counted from 0.
    pub pages: Vec<Page>,
}

impl ShapedPdfPage {
    pub fn new(shaper: &mut Shaper, page: &Rc<PdfPage>) -> Self {
        let shaper = &mut Shaper { max_height: (page.bottom - page.top).max(MIN_TEXT), ..shaper.reborrow() };
        let mut numbering = Numbering::default();
        let mut frames = Vec::new();
        for frame in page.frames.iter().flatten() {
            let mut own = Numbering::default();
            let numbering = if frame.repeat { &mut own } else { &mut numbering };
            frames.push(shape_frame(shaper, frame, numbering, numbers_in(frame)));
        }
        let [width, _] = page.size;
        let objects = page.objects.iter().map(|o| Rc::new(ShapedObject::new(shaper, o, width, PageNumbers::NONE)));
        let mut shaped = ShapedPdfPage { frames, objects: objects.collect(), paragraphs: 0, pages: Vec::new() };
        let mut firsts = Vec::new();
        for frame in &shaped.frames {
            firsts.push(shaped.paragraphs);
            shaped.paragraphs += frame.iter().map(Shaped::paragraphs).sum::<usize>();
        }
        for object in &shaped.objects {
            firsts.push(shaped.paragraphs);
            shaped.paragraphs += object.text.items.len();
        }
        firsts.push(shaped.paragraphs);
        shaped.pages = Placer::new(shaper.next_id, page, &shaped, &firsts.into()).place();
        shaped
    }

    pub fn each_paragraph(&self, f: &mut impl FnMut(&Rc<TextBlock>, Option<&Rc<Label>>)) {
        self.frames.iter().flatten().for_each(|block| block.each_paragraph(f));
        let items = self.objects.iter().flat_map(|object| &object.text.items);
        items.for_each(|item| f(&item.block, item.label.as_ref()));
    }

    /// Goes through the paragraphs that show page numbers, as they are on the finished pages.
    pub fn each_numbered(&self, f: &mut impl FnMut(&Rc<TextBlock>, Option<&Rc<Label>>)) {
        for frame in self.pages.iter().filter_map(|page| page.pdf.as_ref()).flat_map(|sheet| &sheet.numbered) {
            frame.shaped.borrow().blocks.iter().for_each(|block| block.each_paragraph(f));
        }
    }

    /// How high up an object has to be in the PDF to end up at a certain place on one of the pages. That isn't possible
    /// everywhere, such as in the middle of a table that has become longer. If it's already on this page, `object` is its
    /// number there.
    pub fn origin_of(&self, next_id: &Cell<u32>, sheet: &PdfSheet, wanted: Rect, object: Option<usize>) -> Option<f32> {
        let index = object.unwrap_or(self.objects.len());
        let mut placer = Placer::new(next_id, &sheet.page, self, &sheet.firsts);
        let mut try_out = |y: f32| {
            placer.trial = Some((index, Rect { y, ..wanted }));
            let Placed { settled, spots, .. } = placer.arrange();
            let spot = spots.iter().find(|(thing, _)| *thing == Thing::Object(index)).map(|(_, spot)| *spot);
            let is_there = spot.is_some_and(|spot| spot.page == sheet.part && (spot.y - wanted.y).abs() < ROUNDING);
            (is_there, settled)
        };
        let (is_there, settled) = try_out(wanted.y);
        if is_there {
            return Some(wanted.y);
        }
        // It moves as far as something else does, most likely as something close to it.
        let mut others: Vec<&Settled> = settled.iter().filter(|other| other.end.page == sheet.part).collect();
        others.sort_by_key(|other| ((other.end.y - wanted.y).abs() * 10.0) as i32);
        let mut origins: Vec<f32> = Vec::new();
        for y in others.iter().map(|other| wanted.y - other.end.y + other.bottom) {
            if origins.iter().all(|other| (other - y).abs() >= ROUNDING) {
                origins.push(y);
            }
        }
        origins.into_iter().take(MOST_TRIALS).find(|y| try_out(*y).0)
    }
}

fn shape_frame(shaper: &mut Shaper, frame: &Frame, numbering: &mut Numbering, numbers: PageNumbers) -> Vec<Shaped> {
    let shape = |block: &Block| match block {
        Block::Paragraph(paragraph) => {
            let (block, label) = shaper.shape_entry(numbering, paragraph, frame.rect.width, numbers);
            Shaped::Paragraph { block, label }
        }
        other => {
            numbering.end();
            Shaped::new(shaper, other, frame.rect.width, numbers)
        }
    };
    frame.content.iter().map(shape).collect()
}

/// The page numbers that a frame shows in the PDF. With them, it's as high as it was there.
fn numbers_in(frame: &Frame) -> PageNumbers {
    let originals =
        frame.content.iter().flat_map(Block::paragraphs).filter_map(|paragraph| paragraph.original.as_ref());
    let numbers = originals.flat_map(|original| &original.lines).find_map(|line| line.numbers);
    numbers.map_or(PageNumbers::NONE, |[page, count]| PageNumbers { page, count })
}

/// Fills in the page numbers on pages of existing PDFs. They are only known when everything has its place.
pub fn add_page_numbers(shaper: &mut Shaper, pages: &mut [Page]) {
    let count = pages.len();
    for (index, page) in pages.iter_mut().enumerate() {
        let Some(sheet) = page.pdf.as_ref().filter(|sheet| !sheet.numbered.is_empty()) else { continue };
        let (content, first, numbered) = (sheet.page.clone(), sheet.first, sheet.numbered.clone());
        for NumberedFrame { index: frame, first: before, y, is_copy, shaped } in numbered {
            let frame = &content.frames.as_ref().expect("the frame was found there")[frame];
            let numbers = PageNumbers { page: index + 1, count };
            let ShapedNumbers { numbers: known, blocks } = &mut *shaped.borrow_mut();
            if known.replace(numbers) != Some(numbers) {
                *blocks = shape_frame(shaper, frame, &mut Numbering::default(), numbers);
            }
            page.append(lay_out_still(shaper.next_id, &content, frame, blocks, y, first + before, is_copy));
        }
    }
}

/// Lays out something that is in the same place on every page.
fn lay_out_still(
    next_id: &Cell<u32>,
    page: &PdfPage,
    frame: &Frame,
    blocks: &[Shaped],
    y: f32,
    first: usize,
    is_copy: bool,
) -> Page {
    let Rect { x, width, .. } = frame.rect;
    let room = Room { area: Area { left: x, top: y, width, bottom: f32::INFINITY }, obstacles: Vec::new() };
    let rooms = Rooms { first: room.clone(), others: room };
    let wraps = Wraps::default();
    let paper = Paper { size: page.size, next_id, wraps: &wraps };
    let mut flow = Flow::on_page(paper, &rooms, 0, y, first);
    flow.blocks(blocks);
    let mut placed = flow.pages.swap_remove(0);
    placed.starts.clear();
    placed.text.iter_mut().for_each(|text| text.repeated = is_copy);
    placed
}

/// A height on the page itself, which is number 0, or on one of those that follow.
#[derive(Debug, Clone, Copy, Default, PartialEq, PartialOrd)]
struct Spot {
    page: usize,
    y: f32,
}

/// Something that has its place, and what it was like in the PDF.
#[derive(Debug, Clone, Copy)]
struct Settled {
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    /// Where it ends now.
    end: Spot,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Thing {
    Frame(usize),
    /// A shape that keeps its height.
    Shape(usize),
    Object(usize),
    /// The top or bottom of a shape that can become longer.
    Edge(usize, Side),
}

/// What part of a page something is in.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Part {
    Content,
    Header,
    Footer,
    /// It's in the same place on every page, somewhere between the header and the footer.
    Still,
}

impl Part {
    /// Whether it moves down when something above it becomes longer.
    fn moves(self) -> bool {
        matches!(self, Part::Content | Part::Header)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Side {
    Top = 0,
    Bottom = 1,
}

/// Something that needs a place, or several edges that move together.
#[derive(Debug, Clone)]
struct Node {
    things: Vec<Thing>,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
    /// How much of its height at both ends doesn't count when something else is close.
    air: f32,
}

/// Everything between two heights without a gap in between.
struct Band {
    top: f32,
    bottom: f32,
    nodes: Vec<Node>,
    /// Low shapes next to a paragraph, whose frame and block come second.
    beside: Vec<(usize, usize, usize)>,
}

/// Where the things of a band go.
#[derive(Default)]
struct Attempt {
    settled: Vec<Settled>,
    spots: Vec<(Thing, Spot)>,
    pages: Vec<Page>,
    first_page: usize,
    last_page: usize,
    /// Whether a box had to end earlier than it should, because the page does.
    is_cut: bool,
    /// Where the part of the header ends that is in it.
    header: Spot,
}

/// Where everything has gone that doesn't stay in its place on every page.
struct Placed {
    settled: Vec<Settled>,
    spots: Vec<(Thing, Spot)>,
    pages: Vec<Page>,
    /// Where the header ends now.
    header: Spot,
}

/// The text of a frame in its place.
struct Laid {
    pages: Vec<Page>,
    /// Where each block starts and ends.
    blocks: Vec<(Spot, Spot)>,
}

struct Placer<'a> {
    page: &'a Rc<PdfPage>,
    shaped: &'a ShapedPdfPage,
    /// As in [`PdfSheet`].
    firsts: &'a Rc<[usize]>,
    next_id: &'a Cell<u32>,
    rooms: Rooms,
    wraps: Wraps,
    /// Whether the header is on further pages too.
    repeats_header: bool,
    /// Whether the footer is. Otherwise, it goes on on them, like the content of the page.
    repeats_footer: bool,
    /// Where everything in the footer is.
    footer: Vec<(Thing, Spot)>,
    /// How far the footer has moved up.
    rise: f32,
    /// Another place for one of the objects, or for one that isn't there yet.
    trial: Option<(usize, Rect)>,
}

impl<'a> Placer<'a> {
    fn new(next_id: &'a Cell<u32>, page: &'a Rc<PdfPage>, shaped: &'a ShapedPdfPage, firsts: &'a Rc<[usize]>) -> Self {
        let endless = room(page, 0.0, f32::INFINITY);
        let mut placer = Placer {
            page,
            shaped,
            firsts,
            next_id,
            rooms: Rooms { first: endless.clone(), others: endless },
            wraps: Wraps::default(),
            repeats_header: true,
            repeats_footer: true,
            footer: Vec::new(),
            rise: 0.0,
            trial: None,
        };
        placer.place_footer();
        placer.rooms = placer.rooms_for_content();
        placer
    }

    /// Works out where everything in the footer is.
    fn place_footer(&mut self) {
        let Placed { settled, mut spots, .. } = self.arrange_bands(self.bands(|part| part == Part::Footer));
        let PdfPage { size: [_, height], top, bottom, .. } = **self.page;
        let old_end = settled.iter().map(|settled| settled.bottom).fold(0.0, f32::max);
        let end = settled.iter().map(|settled| settled.end.y).fold(0.0, f32::max);
        let rise = (end - old_end.max(height - LOWER_MARGIN)).max(0.0);
        self.repeats_footer = rise == 0.0 || bottom - rise - top >= LEAST_ROOM * height;
        if self.repeats_footer {
            spots.iter_mut().for_each(|(_, spot)| spot.y -= rise);
            (self.footer, self.rise) = (spots, rise);
        }
    }

    fn rooms_for_content(&self) -> Rooms {
        // An unchanged page always has room for everything on it.
        let (mut top, mut lowest) = (self.page.top, self.page.bottom);
        let content = self.frames().filter(|(index, _)| self.part_of(Thing::Frame(*index)).moves());
        for (_, Frame { rect, .. }) in content {
            top = top.min(rect.y - 1.0);
            lowest = lowest.max(rect.bottom());
        }
        // Without a footer, it doesn't matter if a line more ends up there. But a page with only that line looks odd.
        let repeated = self.frames().filter(|(_, frame)| frame.repeat).map(|(_, frame)| frame.rect.y);
        let repeated = repeated.chain(self.page.shapes.iter().filter(|shape| shape.repeat).map(|shape| shape.y));
        if repeated.fold(0.0, f32::max) < lowest - LEEWAY {
            lowest += LEEWAY.min(((self.page.size[1] - lowest) / 2.0).max(0.0));
        }
        let PdfPage { top: next, bottom, .. } = **self.page;
        Rooms { first: room(self.page, top, lowest - self.rise), others: room(self.page, next, bottom - self.rise) }
    }

    fn frames(&self) -> impl Iterator<Item = (usize, &'a Frame)> + use<'a> {
        self.page.frames.iter().flatten().enumerate()
    }

    fn area(&self, page: usize) -> Area {
        self.rooms.get(page).area
    }

    fn place(&mut self) -> Vec<Page> {
        let Placed { mut pages, mut spots, .. } = self.arrange();
        spots.extend(&self.footer);
        self.add_shapes(&mut pages, &spots);
        for (index, frame) in self.frames().filter(|(_, frame)| frame.repeat && !has_page_numbers(&frame.content)) {
            let part = self.part_of(Thing::Frame(index));
            if !self.is_on_every_page(part) {
                continue;
            }
            let (blocks, first) = (&self.shaped.frames[index], self.firsts[index]);
            let y = spot_of(&spots, Thing::Frame(index)).map_or(frame.rect.y, |spot| spot.y);
            // The header is on the page itself already.
            let from = usize::from(part == Part::Header);
            for (number, page) in pages.iter_mut().enumerate().skip(from) {
                page.append(lay_out_still(self.next_id, self.page, frame, blocks, y, first, number > 0));
            }
        }
        pages
    }

    fn arrange(&mut self) -> Placed {
        let placed = self.arrange_once();
        let (start, end) = self.header();
        let is_one_page = placed.pages.len() <= 1 && placed.spots.iter().all(|(_, spot)| spot.page == 0);
        if is_one_page || end == 0.0 {
            return placed;
        }
        // A longer header takes up more room on further pages too.
        let mut top = self.page.top + placed.header.y - end;
        let lowest = self.rooms.others.area.bottom - LEAST_ROOM * self.page.size[1];
        self.repeats_header = placed.header.page == 0 && top < lowest.max(self.page.top + ROUNDING);
        if !self.repeats_header {
            top = start;
        }
        let others = &mut self.rooms.others.area;
        if (top - others.top).abs() < ROUNDING {
            return placed;
        }
        others.top = top.max(0.0);
        self.arrange_once()
    }

    /// Where the header starts and ends in the PDF.
    fn header(&self) -> (f32, f32) {
        let things =
            (0..self.shaped.frames.len()).map(Thing::Frame).chain((0..self.page.shapes.len()).map(Thing::Shape));
        let header = things.filter(|thing| self.part_of(*thing) == Part::Header).map(|thing| self.rect_of(thing));
        header.fold((self.page.top, 0.0), |all, rect| (all.0.min(rect.y), all.1.max(rect.bottom())))
    }

    fn arrange_once(&self) -> Placed {
        let mut placed = self.arrange_bands(self.bands(Part::moves));
        for (index, object) in self.shaped.objects.iter().enumerate() {
            if let Some(Placement { y, .. }) = object.placement.filter(|placement| placement.origin == Origin::Page) {
                placed.spots.push((Thing::Object(index), Spot { page: 0, y }));
            }
        }
        placed
    }

    fn arrange_bands(&self, bands: Vec<Band>) -> Placed {
        let mut pages = vec![Page::default()];
        let mut settled: Vec<Settled> = Vec::new();
        let mut spots: Vec<(Thing, Spot)> = Vec::new();
        let mut header = Spot::default();
        for band in bands {
            let mut attempt = self.place_band(&band, &settled, None);
            let height = band.bottom - band.top;
            if (attempt.last_page > attempt.first_page || attempt.is_cut)
                && height <= self.most_kept_together(&band) * self.rooms.others.area.height()
            {
                let page = attempt.first_page + 1;
                let next = self.place_band(&band, &settled, Some(Spot { page, y: self.area(page).top - band.top }));
                if next.last_page == page {
                    attempt = next;
                }
            }
            settled.append(&mut attempt.settled);
            spots.append(&mut attempt.spots);
            header = if attempt.header > header { attempt.header } else { header };
            for (number, page) in attempt.pages.into_iter().enumerate() {
                if number == pages.len() {
                    pages.push(Page::default());
                }
                pages[number].append(page);
            }
        }
        Placed { settled, spots, pages, header }
    }

    /// Up to which part of a page these things should be on the same one. Tables can always go on on the next.
    fn most_kept_together(&self, band: &Band) -> f32 {
        let is_table = |thing: &Thing| match thing {
            Thing::Frame(index) => self.shaped.frames[*index].iter().any(|block| matches!(block, Shaped::Table(_))),
            _ => false,
        };
        let things = || band.nodes.iter().flat_map(|node| &node.things);
        match things().count() {
            _ if things().any(is_table) => 0.0,
            1 => KEPT_WHOLE,
            _ => KEPT_TOGETHER,
        }
    }

    /// Sorts everything in some parts of the page from top to bottom.
    fn bands(&self, is_wanted: impl Fn(Part) -> bool) -> Vec<Band> {
        let mut nodes = Vec::new();
        let mut beside = Vec::new();
        let frames: Vec<(usize, &Frame)> =
            self.frames().filter(|(index, _)| is_wanted(self.part_of(Thing::Frame(*index)))).collect();
        for (index, frame) in &frames {
            nodes.push(Node::new(Thing::Frame(*index), frame.rect, AIR.min(0.2 * frame.rect.height)));
        }
        for (index, shape) in self.page.shapes.iter().enumerate() {
            let rect = self.rect_of(Thing::Shape(index));
            if !is_wanted(self.part_of(Thing::Shape(index))) {
                continue;
            }
            if let Some((frame, block)) = self.text_beside(rect, &frames) {
                beside.push((index, frame, block));
                continue;
            }
            if shape.rigid {
                nodes.push(Node::new(Thing::Shape(index), rect, 2f32.min(0.1 * rect.height)));
                continue;
            }
            // A line between two columns is as long as the text next to it.
            let reach = if rect.width < 3.0 && rect.height > 3.0 { BESIDE / 2.0 } else { 0.0 };
            let across = Rect { x: rect.x - reach, width: rect.width + 2.0 * reach, height: 0.0, ..rect };
            nodes.push(Node::new(Thing::Edge(index, Side::Top), across, 0.0));
            nodes.push(Node::new(Thing::Edge(index, Side::Bottom), Rect { y: rect.bottom(), ..across }, 0.0));
        }
        let objects = self.shaped.objects.iter().enumerate().filter_map(|(index, object)| {
            let Placement { x, y, .. } = object.placement.filter(|placement| placement.origin == Origin::Text)?;
            let is_tried = self.trial.is_some_and(|(trial, _)| trial == index);
            (!is_tried).then_some((index, Rect { x, y, width: object.width, height: object.height }))
        });
        let objects = objects.chain(self.trial).filter(|_| is_wanted(Part::Content));
        nodes.extend(objects.map(|(index, rect)| Node::new(Thing::Object(index), rect, 0.0)));

        // Which heights belong together: those of a box, for example, with everything in it.
        let mut spans: Vec<(f32, f32)> = nodes.iter().map(|node| self.span(node)).collect();
        spans.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut bands: Vec<Band> = Vec::new();
        for (top, bottom) in spans {
            match bands.last_mut() {
                Some(band) if top < band.bottom - SLACK => band.bottom = band.bottom.max(bottom),
                _ => bands.push(Band { top, bottom, nodes: Vec::new(), beside: Vec::new() }),
            }
        }
        let mut bands = join_lines(bands);
        for node in nodes {
            let (top, bottom) = self.span(&node);
            let band = bands.iter_mut().find(|band| top >= band.top - SLACK && bottom <= band.bottom + SLACK);
            if let Some(band) = band {
                band.nodes.push(node);
            }
        }
        for entry in beside {
            let place = |node: &Node| node.things[0] == Thing::Frame(entry.1);
            if let Some(band) = bands.iter_mut().find(|band| band.nodes.iter().any(place)) {
                band.beside.push(entry);
            }
        }
        bands.iter_mut().for_each(Band::sort);
        bands
    }

    /// The height that something takes up. For the edge of a box, that's all of the box.
    fn span(&self, node: &Node) -> (f32, f32) {
        match node.things[0] {
            Thing::Edge(index, _) => {
                let shape = &self.page.shapes[index];
                (shape.y, shape.y + shape.height)
            }
            _ => (node.start(), node.end()),
        }
    }

    /// The paragraph that a low shape stands next to, as its frame and its position there.
    fn text_beside(&self, shape: Rect, frames: &[(usize, &Frame)]) -> Option<(usize, usize)> {
        let middle = shape.y + shape.height / 2.0;
        if shape.height > LOW {
            return None;
        }
        let mut best: Option<(f32, (usize, usize))> = None;
        for (index, frame) in frames.iter().filter(|(_, frame)| (frame.rect.y..frame.rect.bottom()).contains(&middle)) {
            let Rect { x, .. } = frame.rect;
            let gap = (x - shape.right()).max(shape.x - frame.rect.right());
            // Text rarely fills the whole width of its frame.
            for (number, block) in frame.content.iter().enumerate() {
                let Block::Paragraph(paragraph) = block else { continue };
                let Some(original) = paragraph.original.as_ref().filter(|original| original.height > 0.0) else {
                    continue;
                };
                let ends = original.lines.iter().map(|line| (x + line.x, x + line.x + line.width));
                let text = ends.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
                let gap = text.map_or(gap, |(left, right)| (left - shape.right()).max(shape.x - right));
                let is_near = (-1.0..BESIDE).contains(&gap)
                    && (original.y..original.y + original.height).contains(&middle)
                    && best.is_none_or(|(least, _)| gap < least);
                if is_near {
                    best = Some((gap, (*index, number)));
                }
            }
        }
        best.map(|(_, place)| place)
    }

    /// `floor` is where the band starts at the earliest, as the difference to its place in the PDF.
    fn place_band(&self, band: &Band, above: &[Settled], floor: Option<Spot>) -> Attempt {
        let mut attempt = Attempt { first_page: usize::MAX, ..Attempt::default() };
        let mut laid_out: Vec<(usize, Laid)> = Vec::new();
        for node in &band.nodes {
            let mut spot = below(above.iter().chain(&attempt.settled), node);
            let is_object = matches!(node.things[0], Thing::Object(_));
            if is_object {
                // It doesn't stay on a page before something that was above it, even if that isn't in its way.
                let everywhere = Node { left: f32::MIN, right: f32::MAX, ..node.clone() };
                let after = below(above.iter().chain(&attempt.settled), &everywhere);
                spot = if after.page > spot.page { after } else { spot };
            }
            if let Some(floor) = floor {
                let earliest = Spot { page: floor.page, y: floor.y + node.top };
                spot = if spot < earliest { earliest } else { spot };
            }
            if spot.page > 0 {
                spot.y = spot.y.max(self.area(spot.page).top);
            }
            let height = node.bottom - node.top;
            // The footer may have moved up to where something is.
            let is_crowded =
                self.rise > 0.0 && node.bottom <= self.page.bottom + SLACK && height < self.rooms.others.area.height();
            let (mut start, mut end) = (spot, Spot { y: spot.y + height, ..spot });
            match node.things[0] {
                Thing::Frame(index) => {
                    let laid = self.lay_out(index, spot);
                    self.settle(index, &laid, &mut attempt.settled);
                    start = laid.blocks.first().map_or(spot, |(start, _)| *start);
                    end = laid.blocks.last().map_or(spot, |(_, end)| *end);
                    laid_out.push((index, laid));
                    attempt.spots.push((node.things[0], spot));
                }
                Thing::Shape(_) | Thing::Object(_) => {
                    let area = self.area(spot.page);
                    let has_moved = spot != Spot { page: 0, y: node.top } || spot.y >= self.page.size[1];
                    if (has_moved || is_crowded) && end.y > area.bottom + SLACK && spot.y > area.top + SLACK {
                        let page = spot.page + 1;
                        start = Spot { page, y: self.area(page).top };
                        end = Spot { page, y: start.y + height };
                    }
                    // What the template adds on top never moves anything.
                    attempt.settled.extend((!is_object).then(|| node.settled(end)));
                    attempt.spots.push((node.things[0], start));
                }
                Thing::Edge(..) => {
                    // A box around everything can reach further down than the text on the page.
                    let area = self.area(spot.page);
                    let can_stay = spot.page == 0 && !is_crowded;
                    let lowest = if can_stay { area.bottom.max(node.top) } else { area.bottom };
                    if spot.y > lowest + SLACK {
                        attempt.is_cut = true;
                        spot.y = lowest;
                        end.y = lowest + height;
                    }
                    attempt.settled.push(node.settled(end));
                    for thing in &node.things {
                        let Thing::Edge(index, side) = thing else { continue };
                        let shape = &self.page.shapes[*index];
                        let y = if *side == Side::Top { shape.y } else { shape.y + shape.height };
                        attempt.spots.push((*thing, Spot { y: spot.y + y - node.top, ..spot }));
                    }
                }
            }
            attempt.first_page = attempt.first_page.min(start.page);
            attempt.last_page = attempt.last_page.max(end.page);
            if end > attempt.header && node.things.iter().any(|thing| self.part_of(*thing) == Part::Header) {
                attempt.header = end;
            }
        }
        for &(shape, frame, block) in &band.beside {
            let Some((_, laid)) = laid_out.iter().find(|(index, _)| *index == frame) else { continue };
            let Block::Paragraph(paragraph) = &self.frame(frame).content[block] else { continue };
            let (start, y) = (laid.blocks[block].0, self.page.shapes[shape].y);
            let old = paragraph.original.as_ref().map_or(y, |original| original.y);
            attempt.spots.push((Thing::Shape(shape), snap(Spot { y: start.y + y - old, ..start }, y)));
        }
        let is_shown = |index: usize| {
            let frame = self.frame(index);
            !frame.repeat || !has_page_numbers(&frame.content)
        };
        for (_, laid) in laid_out.into_iter().filter(|(index, _)| is_shown(*index)) {
            for (number, page) in laid.pages.into_iter().enumerate() {
                if number == attempt.pages.len() {
                    attempt.pages.push(Page::default());
                }
                attempt.pages[number].append(page);
            }
        }
        attempt
    }

    fn frame(&self, index: usize) -> &'a Frame {
        &self.page.frames.as_ref().expect("the frame was found there")[index]
    }

    /// Where a frame or shape was in the PDF.
    fn rect_of(&self, thing: Thing) -> Rect {
        match thing {
            Thing::Frame(index) => self.frame(index).rect,
            Thing::Shape(index) | Thing::Edge(index, _) => {
                let PdfShape { x, y, width, height, .. } = self.page.shapes[index];
                Rect { x, y, width, height }
            }
            Thing::Object(_) => Rect::default(),
        }
    }

    fn part_of(&self, thing: Thing) -> Part {
        let is_repeated = match thing {
            Thing::Frame(index) => self.frame(index).repeat,
            Thing::Shape(index) | Thing::Edge(index, _) => self.page.shapes[index].repeat,
            Thing::Object(_) => false,
        };
        let rect = self.rect_of(thing);
        match () {
            () if !is_repeated => Part::Content,
            () if rect.bottom() <= self.page.top + ROUNDING => Part::Header,
            () if rect.y < self.page.bottom - TOUCHING => Part::Still,
            () if self.repeats_footer => Part::Footer,
            () => Part::Content,
        }
    }

    fn is_on_every_page(&self, part: Part) -> bool {
        match part {
            Part::Content => false,
            Part::Header => self.repeats_header,
            Part::Footer | Part::Still => true,
        }
    }

    fn lay_out(&self, index: usize, spot: Spot) -> Laid {
        let frame = self.frame(index);
        let mut rooms = self.rooms.clone();
        for room in [&mut rooms.first, &mut rooms.others] {
            (room.area.left, room.area.width) = (frame.rect.x, frame.rect.width);
        }
        let paper = Paper { size: self.page.size, next_id: self.next_id, wraps: &self.wraps };
        let mut flow = Flow::on_page(paper, &rooms, spot.page, spot.y, self.firsts[index]);
        let blocks = &self.shaped.frames[index];
        let mut ends = Vec::with_capacity(blocks.len());
        for number in 0..blocks.len() {
            flow.block(blocks, number);
            ends.push(Spot { page: flow.pages.len() - 1, y: flow.end() });
        }
        let mut starts = vec![spot; blocks.len()];
        for (page, placed) in flow.pages.iter_mut().enumerate() {
            for start in placed.starts.drain(..) {
                starts[start.block] = Spot { page, y: start.y };
            }
        }
        Laid { pages: flow.pages, blocks: starts.into_iter().zip(ends).collect() }
    }

    /// Notes where each block of a frame was in the PDF and is now. New ones belong to the block above them.
    fn settle(&self, index: usize, laid: &Laid, settled: &mut Vec<Settled>) {
        let frame = self.frame(index);
        let (left, right) = (frame.rect.x, frame.rect.right());
        let known: Vec<(usize, f32, f32)> = frame
            .content
            .iter()
            .enumerate()
            .filter_map(|(number, block)| {
                let (y, height) = match block {
                    Block::Paragraph(paragraph) => paragraph.original.as_ref().map(|o| (o.y, o.height)),
                    Block::Table(table) => table.original.as_ref().map(|o| (o.y, o.height)),
                    _ => None,
                }?;
                (height > 0.0).then_some((number, y, height))
            })
            .collect();
        for (i, &(number, y, height)) in known.iter().enumerate() {
            let next = known.get(i + 1).map(|(next, ..)| *next);
            let start = snap(laid.blocks[number].0, y);
            let mut end = laid.blocks[next.unwrap_or(laid.blocks.len()) - 1].1;
            if end.page == start.page && (end.y - start.y - height).abs() < ROUNDING {
                end.y = start.y + height;
            }
            // Somebody may have deleted what was below the last one.
            let bottom = if next.is_none() { frame.rect.bottom().max(y + height) } else { y + height };
            settled.push(Settled { left, right, top: y, bottom, end });
        }
        if let Some((_, end)) = laid.blocks.last().filter(|_| known.is_empty()) {
            settled.push(Settled { left, right, top: frame.rect.y, bottom: frame.rect.bottom(), end: *end });
        }
    }

    /// Puts the shapes and objects in their places.
    fn add_shapes(&self, pages: &mut Vec<Page>, spots: &[(Thing, Spot)]) {
        let last = spots.iter().map(|(_, spot)| spot.page).max().unwrap_or(0);
        pages.resize_with(pages.len().max(last + 1), Page::default);
        let numbered = self.frames().filter(|(_, frame)| frame.repeat && has_page_numbers(&frame.content));
        let numbered = numbered.map(|(index, frame)| {
            let spot = spot_of(spots, Thing::Frame(index));
            let y = spot.map_or(frame.rect.y, |spot| spot.y);
            // If it isn't repeated, it's only on this page.
            let is_everywhere = self.is_on_every_page(self.part_of(Thing::Frame(index)));
            let only = spot.filter(|_| !is_everywhere).map(|spot| spot.page);
            (only, NumberedFrame { index, first: self.firsts[index], y, is_copy: false, shaped: Rc::default() })
        });
        let numbered: Vec<(Option<usize>, NumberedFrame)> = numbered.collect();
        for (part, page) in pages.iter_mut().enumerate() {
            let is_there = |only: &Option<usize>| only.is_none_or(|page| page == part);
            let numbered = numbered.iter().filter(|(only, _)| is_there(only));
            // Each page has its own numbers.
            let numbered = numbered.map(|(only, frame)| {
                let is_copy = only.is_none() && part > 0;
                NumberedFrame { is_copy, shaped: Rc::default(), ..frame.clone() }
            });
            page.pdf = Some(PdfSheet {
                page: self.page.clone(),
                block: 0,
                part,
                first: 0,
                firsts: self.firsts.clone(),
                numbered: numbered.collect(),
                fixed: self.page.background.iter().map(|&piece| PlacedPiece::still(piece)).collect(),
                shapes: Vec::new(),
            });
        }
        let count = pages.len();
        // Where each shape starts and ends.
        let mut shapes: Vec<[Option<Spot>; 2]> = vec![[None; 2]; self.page.shapes.len()];
        let mut objects: Vec<Option<Spot>> = vec![None; self.shaped.objects.len()];
        for (thing, spot) in spots {
            match *thing {
                Thing::Frame(_) => {}
                Thing::Shape(index) => {
                    let end = spot.y + self.page.shapes[index].height;
                    shapes[index] = [Some(*spot), Some(Spot { y: end, ..*spot })];
                }
                Thing::Object(index) => objects[index] = Some(*spot),
                Thing::Edge(index, side) => shapes[index][side as usize] = Some(*spot),
            }
        }
        for (index, shape) in self.page.shapes.iter().enumerate() {
            let old = self.rect_of(Thing::Shape(index));
            let mut add = |page: usize, top: f32, bottom: f32| {
                let Some(sheet) = &mut pages[page].pdf else { return };
                sheet.shapes.push(PlacedShape { index, rect: Rect { y: top, height: bottom - top, ..old } });
                let (above, below) = (top - old.y, bottom - old.bottom());
                let new = |&piece: &u32| PlacedPiece::new(piece, old.y + old.height / 2.0, above, below);
                sheet.fixed.extend(shape.pieces.iter().map(new));
            };
            let (start, end) = match shapes[index] {
                [Some(start), Some(end)] => (start, end),
                _ if shape.repeat => (Spot { page: 0, y: old.y }, Spot { page: 0, y: old.bottom() }),
                _ => continue,
            };
            if self.is_on_every_page(self.part_of(Thing::Shape(index))) {
                (0..count).for_each(|page| add(page, start.y, end.y));
            } else {
                for page in start.page..=end.page {
                    let area = self.area(page);
                    let top = if page == start.page { start.y } else { area.top };
                    let bottom = if page == end.page { end.y } else { area.bottom };
                    add(page, top, bottom.max(top));
                }
            }
        }
        for (index, object) in self.shaped.objects.iter().enumerate() {
            let Some(spot) = objects[index] else { continue };
            let x = object.placement.map_or(0.0, |placement| placement.x);
            let first = self.firsts[self.shaped.frames.len() + index];
            pages[spot.page].place_object(Story::Body, object, index, first, x, spot.y);
        }
    }
}

impl Node {
    fn new(thing: Thing, rect: Rect, air: f32) -> Node {
        let (left, right) = (rect.x, rect.right());
        Node { things: vec![thing], left, right, top: rect.y, bottom: rect.bottom(), air }
    }

    fn start(&self) -> f32 {
        self.top + self.air
    }

    fn end(&self) -> f32 {
        self.bottom - self.air
    }

    fn settled(&self, end: Spot) -> Settled {
        Settled { left: self.left, right: self.right, top: self.top, bottom: self.bottom, end }
    }
}

impl Band {
    /// Puts edges together that touch each other, and everything in the order from top to bottom.
    fn sort(&mut self) {
        let mut nodes: Vec<Node> = Vec::with_capacity(self.nodes.len());
        let (edges, others): (Vec<Node>, Vec<Node>) =
            std::mem::take(&mut self.nodes).into_iter().partition(|node| matches!(node.things[0], Thing::Edge(..)));
        for mut edge in edges {
            // One edge can connect others that didn't touch before.
            let touches = |other: &Node| {
                (other.top - edge.top).abs() <= TOUCHING
                    && other.left <= edge.right + TOUCHING
                    && edge.left <= other.right + TOUCHING
            };
            let (same, rest): (Vec<Node>, Vec<Node>) = std::mem::take(&mut nodes).into_iter().partition(touches);
            nodes = rest;
            for mut other in same {
                edge.things.append(&mut other.things);
                (edge.left, edge.right) = (edge.left.min(other.left), edge.right.max(other.right));
                (edge.top, edge.bottom) = (edge.top.min(other.top), edge.bottom.max(other.bottom));
            }
            nodes.push(edge);
        }
        nodes.extend(others);
        nodes.sort_by(|a, b| a.start().total_cmp(&b.start()).then(a.end().total_cmp(&b.end())));
        self.nodes = nodes;
    }
}

/// All of the width of a page between two heights.
fn room(page: &PdfPage, top: f32, bottom: f32) -> Room {
    Room { area: Area { left: 0.0, top, width: page.size[0], bottom }, obstacles: Vec::new() }
}

fn spot_of(spots: &[(Thing, Spot)], thing: Thing) -> Option<Spot> {
    spots.iter().find(|(other, _)| *other == thing).map(|(_, spot)| *spot)
}

/// A line above or below something goes to the next page together with it.
fn join_lines(bands: Vec<Band>) -> Vec<Band> {
    let mut joined: Vec<Band> = Vec::with_capacity(bands.len());
    let mut bands = bands.into_iter().peekable();
    while let Some(band) = bands.next() {
        if band.bottom - band.top < AIR {
            let before = joined.last().map_or(f32::INFINITY, |above| band.top - above.bottom);
            let after = bands.peek().map_or(f32::INFINITY, |below| below.top - band.bottom);
            if before <= after && before < NEAR {
                joined.last_mut().expect("there is something above").bottom = band.bottom;
                continue;
            } else if after < NEAR {
                bands.peek_mut().expect("there is something below").top = band.top;
                continue;
            }
        }
        joined.push(band);
    }
    joined
}

/// Something in its old place stays there exactly.
fn snap(spot: Spot, y: f32) -> Spot {
    if spot.page == 0 && (spot.y - y).abs() < ROUNDING { Spot { page: 0, y } } else { spot }
}

/// Where something goes that keeps its distance to what's above it.
fn below<'s>(above: impl Iterator<Item = &'s Settled>, node: &Node) -> Spot {
    let mut old = f32::MIN;
    let mut new: Option<Spot> = None;
    for other in above {
        let air = AIR.min(0.2 * (other.bottom - other.top));
        let is_above = other.bottom - air <= node.start() + SLACK;
        if is_above && other.right - 1.0 > node.left && other.left + 1.0 < node.right {
            old = old.max(other.bottom);
            new = Some(new.map_or(other.end, |new| if other.end > new { other.end } else { new }));
        }
    }
    match new {
        Some(new) => snap(Spot { y: new.y + node.top - old, ..new }, node.top),
        None => Spot { page: 0, y: node.top },
    }
}

impl Page {
    /// Works out which pieces of the PDF are on this page, and where. They're drawn in the order in which they are in the
    /// PDF. `None` if this isn't a page of a PDF, or if the PDF's page is used as a whole.
    pub fn pieces(&self) -> Option<PagePieces> {
        let sheet = self.pdf.as_ref().filter(|sheet| sheet.page.frames.is_some())?;
        let mut behind = sheet.fixed.clone();
        for PlacedRow { original, top, bottom, split, is_start } in &self.rows {
            let (above, below) = (top - original.y, bottom - original.y - original.height);
            behind.extend(original.shapes.iter().map(|&piece| PlacedPiece::new(piece, *split, above, below)));
            let pictures = original.pictures.iter().filter(|_| *is_start);
            behind.extend(pictures.map(|&piece| PlacedPiece::new(piece, *split, above, above)));
        }
        let mut in_front = Vec::new();
        self.text.iter().for_each(|text| text.add_original_pieces(&mut in_front));
        // Usually, nothing lies between the two.
        if self.shading.is_empty() && self.lines.is_empty() && !self.objects.iter().any(PlacedObject::is_behind) {
            behind.append(&mut in_front);
        }
        [&mut behind, &mut in_front].into_iter().for_each(|pieces| pieces.sort_by_key(|piece| piece.piece));
        Some(PagePieces { behind, in_front })
    }
}

impl PlacedText {
    /// Adds the lines that are taken from the PDF.
    fn add_original_pieces(&self, pieces: &mut Vec<PlacedPiece>) {
        let Some(original) = &self.block.original else { return };
        for line in &self.block.lines[self.from..self.to] {
            let Some(old) = line.original.map(|index| &original.lines[index]) else { continue };
            let distance = self.top() + line.baseline - old.y;
            pieces.extend(old.pieces.iter().map(|&piece| PlacedPiece::new(piece, 0.0, distance, distance)));
        }
    }

    /// The lines that have to be drawn, because they aren't taken from a PDF.
    pub fn new_lines(&self) -> impl Iterator<Item = Range<usize>> {
        let lines = &self.block.lines;
        let mut at = self.from;
        std::iter::from_fn(move || {
            let start = (at..self.to).find(|line| lines[*line].original.is_none())?;
            at = (start..self.to).find(|line| lines[*line].original.is_some()).unwrap_or(self.to);
            Some(start..at)
        })
    }
}

impl PlacedPiece {
    fn still(piece: u32) -> PlacedPiece {
        PlacedPiece { piece, split: 0.0, above: 0.0, below: 0.0 }
    }

    fn new(piece: u32, split: f32, above: f32, below: f32) -> PlacedPiece {
        let round = |distance: f32| if distance.abs() < ROUNDING { 0.0 } else { (distance * 100.0).round() / 100.0 };
        let (above, below) = (round(above), round(below));
        PlacedPiece { piece, split: if above == below { 0.0 } else { split }, above, below }
    }
}
