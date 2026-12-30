//! Turns a filled-in document into pages: which line of which paragraph goes where.
//!
//! All coordinates are points from the top left corner of the page.

pub mod cursor;
pub mod flow;
pub mod furniture;
pub mod lists;
pub mod objects;
pub mod original;
#[cfg(test)]
mod original_tests;
pub mod page;
pub mod pictures;
pub mod shapes;
pub mod stack;
pub mod table;
pub mod tabs;
#[cfg(test)]
mod tabs_tests;
#[cfg(test)]
mod tests;
pub mod text;
mod wrap;

use crate::content::Block;
use flow::{Paper, Rooms, Shaped, flow, number};
use furniture::Furniture;
use page::{Page, Story};
use std::collections::BTreeMap;
use text::{PageNumbers, Shaper};
pub use wrap::Wraps;

/// The finished document.
pub struct Pages {
    pub pages: Vec<Sheet>,
    pub body: Vec<Shaped>,
}

/// A finished page. Header and footer lie below the text.
pub struct Sheet {
    pub furniture: Page,
    pub body: Page,
}

/// Splits the body into pages. The room for it depends on the number of pages, and the other way round, so this repeats
/// until both agree.
pub fn paginate(body: &[Shaped], paper: Paper, mut rooms_for: impl FnMut(usize) -> Rooms) -> (Vec<Page>, Rooms) {
    let mut count = 1;
    let mut rooms = rooms_for(count);
    let mut pages = flow(paper, Story::Body, &rooms, body).pages;
    for _ in 0..3 {
        if pages.len() == count {
            break;
        }
        count = pages.len();
        let next = rooms_for(count);
        if next == rooms {
            break;
        }
        rooms = next;
        pages = flow(paper, Story::Body, &rooms, body).pages;
    }
    paper.wraps.sweep();
    (pages, rooms)
}

/// The headers and footers that no page has yet, as they would be on the next ones. Pages come in at most three kinds,
/// and only the first page can have those of its own.
pub fn missing_furniture(shaper: &mut Shaper, furniture: Furniture, pages: &Pages) -> Vec<Page> {
    let count = pages.pages.len();
    let own = pages.pages.iter().enumerate().filter(|(_, sheet)| sheet.body.pdf.is_none());
    let mut there: Vec<usize> = own.map(|(page, _)| page + 1).collect();
    let mut missing = Vec::new();
    for page in [count + 1, count + 2] {
        if !there.iter().any(|other| furniture.are_alike(*other, page)) {
            missing.push(furniture.place(shaper, PageNumbers { page, count: page }));
            there.push(page);
        }
    }
    missing
}

/// Lays out the whole document.
pub fn lay_out(shaper: &mut Shaper, furniture: Furniture, body: &[Block]) -> Pages {
    let page = furniture.page;
    let width = page.text_width();
    let mut body: Vec<Shaped> = body.iter().map(|b| Shaped::new(shaper, b, width, PageNumbers::NONE)).collect();
    number(shaper, &mut body);
    let wraps = Wraps::default();
    let paper = Paper { size: [page.width, page.height], next_id: shaper.next_id, wraps: &wraps };
    let (mut pages, _) = paginate(&body, paper, |count| furniture.rooms(shaper, count));
    original::add_page_numbers(shaper, &mut pages);
    let count = pages.len();
    let mut placed: BTreeMap<usize, Page> = BTreeMap::new();
    let mut sheets = Vec::with_capacity(count);
    for (page, body) in pages.into_iter().enumerate() {
        // Pages of existing PDFs have no other header and footer than their own.
        if body.pdf.is_some() {
            sheets.push(Sheet { furniture: Page::default(), body });
            continue;
        }
        let same = furniture.same_as(page);
        let numbers = PageNumbers { page: same + 1, count };
        let furniture = placed.entry(same).or_insert_with(|| furniture.place(shaper, numbers)).clone();
        sheets.push(Sheet { furniture, body });
    }
    Pages { pages: sheets, body }
}
