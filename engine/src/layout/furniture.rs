//! Headers and footers, and how much room they leave for the text.

use super::flow::{Area, MIN_TEXT, Paper, Room, Rooms, Shaped, flow, number};
use super::page::{Page, Story};
use super::text::{PageNumbers, Shaper};
use super::wrap::Wraps;
use crate::content::{Block, RunContent};
use crate::template::PageSetup;

/// Header and footer keep at least this distance to the text, in points.
const GAP: f32 = 6.0;

/// The headers and footers of a document.
#[derive(Clone, Copy)]
pub struct Furniture<'a> {
    pub page: &'a PageSetup,
    pub usual: Pair<'a>,
    /// Those of the first page, if they are different there.
    pub first: Option<Pair<'a>>,
}

#[derive(Clone, Copy)]
pub struct Pair<'a> {
    pub header: &'a [Block],
    pub footer: &'a [Block],
}

impl Furniture<'_> {
    /// The header and footer of one page.
    pub fn place(&self, shaper: &mut Shaper, numbers: PageNumbers) -> Page {
        self.lay_out(shaper, numbers).page
    }

    /// The first page that has the same header and footer as this one.
    pub fn same_as(&self, page: usize) -> usize {
        match self.first {
            _ if self.usual.has_numbers() && page > 0 => page,
            Some(_) if page > 0 => 1,
            _ => 0,
        }
    }

    /// Whether anything in the headers and footers depends on the number of pages.
    pub fn has_numbers(&self) -> bool {
        self.usual.has_numbers() || self.first.is_some_and(|first| first.has_numbers())
    }

    /// Where the text goes. It moves down for a header that is taller than the margin, and up for such a footer.
    pub fn rooms(&self, shaper: &mut Shaper, count: usize) -> Rooms {
        // The last page has the widest number, so it shows whether the text wraps.
        let mut room = |pages: [usize; 2]| {
            let [first, last] = pages.map(|page| self.lay_out(shaper, PageNumbers { page, count }));
            Room { area: self.area(first.header.max(last.header), first.footer.max(last.footer)), ..first.room }
        };
        match self.first {
            Some(_) => Rooms { first: room([1, 1]), others: room([2, count.max(2)]) },
            None => {
                let room = room([1, count]);
                Rooms { first: room.clone(), others: room }
            }
        }
    }

    fn area(&self, header: f32, footer: f32) -> Area {
        let margins = &self.page.margins;
        let mut top = margins.top;
        let mut bottom = self.page.height - margins.bottom;
        if header > 0.0 {
            top = top.max(self.page.header_distance + header + GAP);
        }
        if footer > 0.0 {
            bottom = bottom.min(self.page.height - self.page.footer_distance - footer - GAP);
        }
        if bottom - top < MIN_TEXT {
            (top, bottom) = (margins.top, self.page.height - margins.bottom);
        }
        Area { left: margins.left, top, width: self.page.text_width(), bottom }
    }

    fn lay_out(&self, shaper: &mut Shaper, numbers: PageNumbers) -> Laid {
        let (Pair { header, footer }, stories) = match self.first {
            Some(first) if numbers.page == 1 => (first, [Story::FirstHeader, Story::FirstFooter]),
            _ => (self.usual, [Story::Header, Story::Footer]),
        };
        let wraps = Wraps::default();
        let paper = Paper { size: [self.page.width, self.page.height], next_id: shaper.next_id, wraps: &wraps };
        let mut stack = |story: Story, blocks: &[Block], top: &dyn Fn(f32) -> f32| {
            if blocks.is_empty() {
                return (0.0, Page::default(), Vec::new());
            }
            let width = self.page.text_width();
            let mut shaped: Vec<Shaped> = blocks.iter().map(|b| Shaped::new(shaper, b, width, numbers)).collect();
            number(shaper, &mut shaped);
            let place = |top: f32| {
                let area = Area { left: self.page.margins.left, top, width, bottom: f32::INFINITY };
                let room = Room { area, obstacles: Vec::new() };
                let rooms = Rooms { first: room.clone(), others: room };
                let mut flow = flow(paper, story, &rooms, &shaped);
                (flow.end() - top, flow.pages.swap_remove(0), flow.obstacles)
            };
            // The footer stands on the bottom, so its height has to be known first.
            let (height, ..) = place(0.0);
            let (_, page, obstacles) = place(top(height));
            (height, page, obstacles)
        };
        let (header, mut page, mut obstacles) = stack(stories[0], header, &|_| self.page.header_distance);
        let bottom = self.page.height - self.page.footer_distance;
        let (footer, below, mut others) = stack(stories[1], footer, &|height| bottom - height);
        page.append(below);
        obstacles.append(&mut others);
        Laid { header, footer, page, room: Room { area: Area::default(), obstacles } }
    }
}

impl Pair<'_> {
    fn has_numbers(&self) -> bool {
        has_page_numbers(self.header) || has_page_numbers(self.footer)
    }
}

/// Whether there is a page number or the number of pages in this text.
pub fn has_page_numbers(blocks: &[Block]) -> bool {
    let mut runs = blocks.iter().flat_map(Block::paragraphs).flat_map(|paragraph| &paragraph.runs);
    runs.any(|run| matches!(run.content, RunContent::PageNumber | RunContent::PageCount))
}

/// The header and footer of a page.
struct Laid {
    /// How high they are.
    header: f32,
    footer: f32,
    page: Page,
    /// The text on the page stays away from the obstacles in it.
    room: Room,
}
