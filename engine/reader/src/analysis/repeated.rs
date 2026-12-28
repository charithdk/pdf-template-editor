//! Finds out what is on every page: footers, and headers with page numbers.
//!
//! When a page goes on on another one, that one gets them too. Without a page number, the top of a page can just as well
//! be something that is only there once, such as the title or the address in a letter.

use super::Parts;
use super::numbers::{Place, find, is_label};
use super::text::{Segment, Text};
use hayro_interpret::kurbo::Rect;
use std::collections::HashSet;

/// Headers end above this part of the page.
const HEADER: f64 = 0.42;
/// The same if there is text next to the page number that isn't part of the header.
const SMALL_HEADER: f64 = 0.2;
/// A number that stands alone is a page number if it's this far up.
const AT_TOP: f64 = 0.14;

pub struct Repeated {
    pub size: [f64; 2],
    /// Where the content starts and ends on the pages that this one goes on on.
    pub top: f64,
    /// What's below this is the footer.
    pub bottom: f64,
    /// Where the header ends, or 0 if there's none.
    header: f64,
    /// Which page this is.
    pub number: Place,
    /// The lines with page numbers.
    pub numbered: HashSet<usize>,
}

impl Repeated {
    pub fn new(parts: &Parts, size: [f64; 2], number: Place) -> Self {
        let numbered = lines(parts).filter(|line| {
            let found = find(&parts.text.strings[line.index], number);
            found.is_some_and(|found| !line.is_in_table || found.has_word || has_label(&parts.text, line.index))
        });
        let numbered: Vec<Line> = numbered.collect();
        let (top, bottom) = body(parts, size[1], !numbered.is_empty());
        let mut repeated = Repeated { size, top, bottom, header: 0.0, number, numbered: HashSet::new() };
        repeated.find_header(parts);
        let footer = numbered.iter().filter(|line| repeated.is_in_footer(line.around)).map(|line| line.index);
        let footer: Vec<usize> = footer.collect();
        repeated.numbered.extend(footer);
        repeated
    }

    /// Whether something is part of the header or the footer.
    pub fn has(&self, place: Rect) -> bool {
        self.is_in_footer(place) || place.y1 <= self.header + 0.5
    }

    fn is_in_footer(&self, place: Rect) -> bool {
        // The last line of a box starts just before the box ends.
        place.y0 >= self.bottom - 0.5 && place.center().y >= self.bottom - 0.05
    }

    fn find_header(&mut self, parts: &Parts) {
        let Repeated { size: [width, height], number, .. } = *self;
        let text = &parts.text;
        let numbered = lines(parts).filter(|line| {
            let Some(found) = find(&text.strings[line.index], number) else { return false };
            let is_alone = !line.is_in_table && found.is_alone;
            let is_clear = found.has_word || has_label(text, line.index);
            line.around.y1 <= HEADER * height
                && (is_clear || is_alone && (found.fields.len() > 1 || self.is_running(text, line.index)))
        });
        let numbered: Vec<Line> = numbered.collect();
        let own_end = numbered.iter().map(|line| line.around.y1).fold(0.0, f64::max);
        if own_end == 0.0 {
            return;
        }
        // What stands next to the number belongs to the header too.
        let shapes = parts.shapes.shapes.iter().map(|shape| shape.place).filter(|place| place.y1 <= HEADER * height);
        let texts = parts.frames.iter().map(|frame| frame.place).chain(parts.tables.iter().map(|table| table.place));
        let places: Vec<Rect> = texts.chain(shapes).collect();
        let mut end = own_end;
        while let Some(place) = places.iter().find(|place| place.y0 < end - 2.0 && place.y1 > end) {
            end = place.y1;
        }
        let is_text = |place: &Rect| {
            let lines = text.segments.iter().filter(|line| place.contains((line.center(), line.y)));
            lines.filter(|line| line.width() > 0.55 * width).count() > 2
        };
        let has_text = places.iter().any(|place| place.y1 <= end && place.y1 > own_end && is_text(place));
        if end > HEADER * height || has_text {
            end = own_end;
            if end > SMALL_HEADER * height {
                return;
            }
        }
        // A line below the header.
        let is_line = |place: &&Rect| place.height() < 3.0 && place.width() > 0.3 * width;
        let line = places.iter().filter(is_line).find(|place| place.y0 >= end - 2.0 && place.y0 < end + 12.0);
        end = line.map_or(end, |line| line.y1.max(end));

        let below = places.iter().map(|place| place.y0).filter(|y| *y >= end - 2.0).fold(f64::MAX, f64::min);
        let top = below.clamp(end + 2.0, end + 30.0);
        if self.bottom - top > 0.25 * height {
            (self.header, self.top) = (end, top.max(self.top));
            self.numbered = numbered.into_iter().map(|line| line.index).collect();
        }
    }

    /// Whether a number that stands alone is at the top of a page, as in books.
    fn is_running(&self, text: &Text, index: usize) -> bool {
        let line = &text.segments[index];
        let mut sizes: Vec<f64> = text.segments.iter().map(|segment| segment.size).collect();
        sizes.sort_by(f64::total_cmp);
        // The labels of charts can be tiny.
        let usual = sizes[sizes.len() / 2].max(8.0);
        self.number.count > 1
            && line.y < AT_TOP * self.size[1]
            && line.size < 1.6 * usual
            && !text.segments.iter().any(|other| other.bottom() <= line.top())
    }
}

/// A line of text and the frame or table that it's in.
struct Line {
    index: usize,
    around: Rect,
    is_in_table: bool,
}

fn lines(parts: &Parts) -> impl Iterator<Item = Line> {
    let frames = parts.frames.iter().flat_map(|frame| {
        let lines = frame.paragraphs.iter().flat_map(|paragraph| &paragraph.lines);
        lines.map(|index| Line { index: *index, around: frame.place, is_in_table: false })
    });
    let tables = parts
        .tables
        .iter()
        .flat_map(|table| table.segments().map(|index| Line { index, around: table.place, is_in_table: true }));
    frames.chain(tables)
}

/// Whether the word for a page is to the left of a line, or above it.
fn has_label(text: &Text, index: usize) -> bool {
    let line = &text.segments[index];
    let others = || text.segments.iter().enumerate().filter(|(other, _)| *other != index);
    let is_left = |other: &Segment| (other.y - line.y).abs() < 0.3 * line.size && other.x1 <= line.x0 + 1.0;
    let is_above = |other: &Segment| {
        let gap = line.top() - other.bottom();
        gap > -1.0 && gap < 2.5 * line.size && other.x0 < line.x1 && other.x1 > line.x0
    };
    let left = others().filter(|(_, other)| is_left(other)).max_by(|(_, a), (_, b)| a.x1.total_cmp(&b.x1));
    let above = others().filter(|(_, other)| is_above(other)).max_by(|(_, a), (_, b)| a.y.total_cmp(&b.y));
    [left, above].into_iter().flatten().any(|(other, _)| is_label(&text.strings[other]))
}

/// Where the content starts and ends on the pages that this one goes on on. What's below is the footer.
fn body(parts: &Parts, height: f64, is_numbered: bool) -> (f64, f64) {
    let frames = parts.frames.iter().map(|frame| frame.place);
    let shapes = parts.shapes.shapes.iter().map(|shape| shape.place);
    // Some pages have a box or a picture behind everything.
    let others = frames.chain(shapes).filter(|place| place.height() < 0.7 * height).map(|place| (place, place.y1));
    // The last row of a table can reach down to the footer, but its text doesn't.
    let tables = parts.tables.iter().map(|table| {
        let ends = table.segments().map(|index| parts.text.segments[index].bottom());
        (table.place, ends.fold(table.place.y0, f64::max))
    });
    let mut places: Vec<(Rect, f64)> = others.chain(tables).collect();
    // Some pages are only as large as a label.
    let least = 0.15 * height;
    let top = places.iter().map(|(place, _)| place.y0).fold(height, f64::min).clamp(20.0, 80.0).min(least);
    places.sort_by(|(a, _), (b, _)| b.y1.total_cmp(&a.y1));
    let mut footer = height;
    for (place, _) in &places {
        // The first gap from below is where the footer starts.
        if place.y0 < 0.87 * height || (footer < height && place.y1 < footer - 14.0) {
            break;
        }
        footer = footer.min(place.y0);
    }
    if !is_numbered && places.iter().all(|(place, _)| place.y0 >= footer - 0.5) {
        // There's nothing else on the page, so that's its content.
        footer = height;
    }
    places.retain(|(place, _)| place.y0 < footer - 0.5);
    let lowest = places.iter().map(|(place, _)| place.y1).fold(0.0, f64::max);
    let lowest_text = places.iter().map(|(_, end)| *end).fold(0.0, f64::max);
    if footer < height && lowest < footer + 0.5 && lowest_text < footer - 4.0 {
        return (top, footer);
    }
    (top, lowest.max(height - top.max(36.0).min(least)).min(height))
}
