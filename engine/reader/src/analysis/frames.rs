//! Columns of text: which paragraphs belong below each other, and how much room they have.

use super::drawn::Drawn;
use super::numbers::{self, find};
use super::paragraphs::{Align, Paragraph};
use super::tables::Table;
use super::text::{Segment, Text};
use hayro_interpret::kurbo::Rect;

/// Paragraphs below each other.
pub struct Frame {
    /// From the top left corner of the page. Text can fill all of it, not just the part that it takes up now.
    pub place: Rect,
    pub paragraphs: Vec<Paragraph>,
}

/// What text on a page has to stay away from.
pub struct Obstacles<'a> {
    pub text: &'a Text,
    pub drawn: &'a Drawn,
    pub tables: &'a [Table],
    pub pictures: &'a [Rect],
    pub size: [f64; 2],
    /// Which page this is.
    pub number: numbers::Place,
}

impl Obstacles<'_> {
    /// The area around some text that nothing else takes up, to the left and to the right. `lines` are its own.
    pub fn room(&self, place: Rect, size: f64, lines: &[usize]) -> (f64, f64) {
        let (top, bottom) = (place.y0 - 0.1 * size, place.y1 + 0.1 * size);
        let [width, _] = self.size;
        let edge = |of: fn(&Segment) -> f64, start: f64, pick: fn(f64, f64) -> f64| {
            self.text.segments.iter().map(of).fold(start, pick)
        };
        let text_left = edge(|segment| segment.x0, width, f64::min).max(0.0);
        let text_right = edge(|segment| segment.x1, 0.0, f64::max).min(width);
        let mut left = text_left;
        let mut right = text_right.max(width - text_left).min(width - 14.0);
        // Text keeps to the edges that the other text has, except in a small box. And there's always room for a word, and
        // for page numbers with more digits.
        if let Some((from, to)) = self.walls(place).filter(|(from, to)| to - from < 0.6 * width) {
            (left, right) = (left.min(from), right.max(to));
        }
        let is_page_number = |line: &usize| find(&self.text.strings[*line], self.number).is_some();
        if place.width() < 6.0 * size || lines.iter().any(is_page_number) {
            left = left.min((place.x0 - 4.0 * size).max(14.0));
            right = right.max((place.x1 + 4.0 * size).min(width - 14.0));
        }
        (left, right) = (left.min(place.x0), right.max(place.x1));
        let mut avoid = |x0: f64, x1: f64, around: f64| {
            if x0 >= place.x1 - 1.0 {
                right = right.min((x0 - around).max(place.x1));
            }
            if x1 <= place.x0 + 1.0 {
                left = left.max((x1 + around).min(place.x0));
            }
        };
        for (index, other) in self.text.segments.iter().enumerate() {
            if other.top() < bottom && other.bottom() > top && !lines.contains(&index) {
                avoid(other.x0, other.x1, 0.6 * size);
            }
        }
        for table in self.tables.iter().map(|table| table.place).filter(|table| table.y0 < bottom && table.y1 > top) {
            avoid(table.x0, table.x1, 0.6 * size);
        }
        for picture in self.pictures.iter().filter(|picture| picture.y0 < bottom && picture.y1 > top) {
            avoid(picture.x0, picture.x1, 0.6 * size);
        }
        for rule in self.drawn.down.iter().filter(|rule| rule.from < bottom && rule.to > top) {
            avoid(rule.at, rule.at, 0.35 * size);
        }
        for area in self.drawn.areas.iter().filter(|area| area.place.y0 < bottom && area.place.y1 > top) {
            let Rect { x0, x1, .. } = area.place;
            if x0 <= place.x0 + 0.5 && x1 >= place.x1 - 0.5 {
                // Text keeps the same distance to both sides of a box.
                let around = (place.x0 - x0).min(x1 - place.x1).clamp(0.0, size);
                avoid(x1, x1, around);
                avoid(x0, x0, around);
            } else {
                avoid(x0, x1, 0.35 * size);
            }
        }
        (left, right)
    }

    /// The left and the right side of the box that some text is in.
    fn walls(&self, place: Rect) -> Option<(f64, f64)> {
        let is_beside = |from: f64, to: f64| from < place.y0 + 3.0 && to > place.y1 - 3.0;
        let rules = || self.drawn.down.iter().filter(|rule| is_beside(rule.from, rule.to)).map(|rule| rule.at);
        let left = rules().filter(|at| *at < place.x0 + 1.0).reduce(f64::max);
        let right = rules().filter(|at| *at > place.x1 - 1.0).reduce(f64::min);
        let areas = self.drawn.areas.iter().map(|area| area.place);
        let areas = areas.filter(|area| is_beside(area.y0, area.y1) && area.x0 < place.x0 && area.x1 > place.x1);
        let boxes = areas.map(|area| (area.x0, area.x1)).chain(left.zip(right));
        boxes.min_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)))
    }

    /// Whether something is drawn between two paragraphs, such as a line or the edge of a box.
    fn separates(&self, above: Rect, below: Rect) -> bool {
        let (from, to) = (above.x0.max(below.x0), above.x1.min(below.x1));
        let (top, bottom) = (above.y1 - 0.2 * (above.y1 - above.y0).min(12.0), below.y0 + 3.0);
        let is_between = |y: f64, x0: f64, x1: f64| y > top && y < bottom && x0 < to && x1 > from;
        let mut areas = self.drawn.areas.iter().map(|area| area.place);
        let mut rules = self.drawn.across.iter();
        rules.any(|rule| is_between(rule.at, rule.from, rule.to))
            || areas.any(|area| is_between(area.y0, area.x0, area.x1) || is_between(area.y1, area.x0, area.x1))
            || self.pictures.iter().any(|picture| is_between(picture.y0.midpoint(picture.y1), picture.x0, picture.x1))
    }
}

/// Where the text of a paragraph is.
pub fn place_of(paragraph: &Paragraph, text: &Text) -> Rect {
    let lines = paragraph.lines.iter().map(|index| &text.segments[*index]);
    let (x0, x1) = lines.fold((f64::MAX, f64::MIN), |(x0, x1), line| (x0.min(line.x0), x1.max(line.x1)));
    Rect::new(x0, paragraph.top(text), x1, paragraph.bottom(text))
}

/// Puts paragraphs that are below each other into frames.
pub fn frames(paragraphs: Vec<Paragraph>, obstacles: &Obstacles) -> Vec<Frame> {
    let text = obstacles.text;
    let places: Vec<Rect> = paragraphs.iter().map(|paragraph| place_of(paragraph, text)).collect();
    let near = |a: f64, b: f64| (a - b).abs() < 2.5;
    let overlap = |a: &Rect, b: &Rect| a.x1.min(b.x1) - a.x0.max(b.x0);
    // For each paragraph, the one below that belongs to the same frame.
    let mut next: Vec<Option<usize>> = vec![None; paragraphs.len()];
    let mut has_previous = vec![false; paragraphs.len()];
    for (i, above) in places.iter().enumerate() {
        let size = text.segments[paragraphs[i].lines[0]].size;
        let is_below = |j: &usize| {
            let below = &places[*j];
            overlap(above, below) > 0.0
                && below.y0 > above.y1 - 0.35 * size
                && below.y0 < above.y1 + 1.7 * size.max(text.segments[paragraphs[*j].lines[0]].size)
        };
        let mut candidates = (0..places.len()).filter(|j| *j != i).filter(is_below);
        let Some(j) = candidates.by_ref().min_by(|a, b| places[*a].y0.total_cmp(&places[*b].y0)) else { continue };
        let below = &places[j];
        let is_beside = |other: usize, of: &Rect| {
            other != i && other != j && places[other].y0 < of.y1 - 1.0 && places[other].y1 > of.y0 + 1.0
        };
        // Where one column becomes two or the other way round, the frames end.
        let splits = (0..places.len()).any(|k| is_beside(k, below) && overlap(&places[k], above) > 0.0)
            || (0..places.len()).any(|k| is_beside(k, above) && overlap(&places[k], below) > 0.0);
        let (a, b) = (&paragraphs[i], &paragraphs[j]);
        let start = |paragraph: &Paragraph, place: &Rect| place.x0.min(paragraph.left);
        let is_lined_up = near(start(a, above), start(b, below))
            || near(above.x1, below.x1)
            || near(above.center().x, below.center().x)
            || b.label.is_some()
            || a.label.is_some()
            || near(a.left, b.left);
        if !splits && is_lined_up && !has_previous[j] && !obstacles.separates(*above, *below) {
            next[i] = Some(j);
            has_previous[j] = true;
        }
    }
    let room = |paragraph: &Paragraph, place: Rect| {
        obstacles.room(place, text.segments[paragraph.lines[0]].size, &paragraph.lines)
    };
    let rooms: Vec<(f64, f64)> =
        paragraphs.iter().zip(&places).map(|(paragraph, place)| room(paragraph, *place)).collect();
    let mut paragraphs: Vec<Option<Paragraph>> = paragraphs.into_iter().map(Some).collect();
    let mut frames = Vec::new();
    let mut starts: Vec<usize> = (0..places.len()).filter(|i| !has_previous[*i]).rev().collect();
    while let Some(start) = starts.pop() {
        let mut members = Vec::new();
        let mut current = Some(start);
        // What has text next to it can't go on with something that is as wide as both.
        let (mut left, mut right) = (f64::MIN, f64::MAX);
        while let Some(index) = current {
            let place = &places[index];
            if place.x0 < left - 2.0 || place.x1 > right + 2.0 {
                starts.push(index);
                break;
            }
            (left, right) = (left.max(rooms[index].0), right.min(rooms[index].1));
            members.extend(paragraphs[index].take());
            current = next[index];
        }
        align(&mut members, obstacles);
        // A heading can have more room beside it than the text below, but it's still in the same column.
        let wrapped = members.iter().filter(|paragraph| paragraph.lines.len() > 1);
        let rooms = wrapped.map(|paragraph| room(paragraph, place_of(paragraph, text)));
        let column = rooms.reduce(|a, b| (a.0.max(b.0), a.1.min(b.1)));
        let mut place: Option<Rect> = None;
        for paragraph in &mut members {
            let own = place_of(paragraph, text);
            let size = text.segments[paragraph.lines[0]].size;
            let (mut left, mut right) = room(paragraph, own);
            let is_single = paragraph.lines.len() == 1;
            if is_single && let Some(column) = column {
                (left, right) = (left.max(column.0.min(own.x0)), right.min(column.1.max(own.x1)));
            }
            match paragraph.align {
                Align::Center => {
                    let center = own.center().x;
                    let half = if is_single { (center - left).min(right - center) } else { own.width() / 2.0 + 1.0 };
                    let half = half.max(own.width() / 2.0);
                    (paragraph.left, paragraph.right) = (center - half, center + half);
                }
                Align::End => {
                    paragraph.right = own.x1;
                    if is_single {
                        paragraph.left = left;
                    }
                }
                // Letters can become a little wider without another line break.
                _ if !is_single => paragraph.right = (paragraph.right + 0.25 * size).min(right.max(own.x1)),
                _ => paragraph.right = right,
            }
            let own = Rect::new(paragraph.left.min(own.x0), own.y0, paragraph.right.max(own.x1), own.y1);
            place = Some(place.map_or(own, |place| place.union(own)));
        }
        frames.extend(place.map(|place| Frame { place, paragraphs: members }));
    }
    frames
}

/// Finds out how lines that stand alone are aligned, which only shows next to others.
fn align(paragraphs: &mut [Paragraph], obstacles: &Obstacles) {
    let text = obstacles.text;
    let places: Vec<Rect> = paragraphs.iter().map(|paragraph| place_of(paragraph, text)).collect();
    let near = |a: f64, b: f64| (a - b).abs() < 1.5;
    for i in 0..paragraphs.len() {
        if paragraphs[i].lines.len() > 1 || paragraphs[i].label.is_some() {
            continue;
        }
        let own = places[i];
        let others = || places.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, place)| place);
        let count = |is: &dyn Fn(&Rect) -> bool| others().filter(|place| is(place)).count();
        let starts = count(&|place| near(place.x0, own.x0));
        let ends = count(&|place| near(place.x1, own.x1) && !near(place.x0, own.x0));
        let centers = count(&|place| near(place.center().x, own.center().x) && !near(place.x0, own.x0));
        paragraphs[i].align = if starts == 0 && centers > 0 && centers >= ends {
            Align::Center
        } else if starts == 0 && ends > 0 {
            Align::End
        } else if starts == 0 && is_in_middle(own, obstacles) {
            Align::Center
        } else if starts == 0 && is_at_right(own, obstacles) {
            Align::End
        } else {
            Align::Start
        };
    }
}

/// Whether a line is in the middle of the page, or of the box around it.
fn is_in_middle(place: Rect, obstacles: &Obstacles) -> bool {
    let [width, _] = obstacles.size;
    let left = obstacles.text.segments.iter().map(|segment| segment.x0).fold(width, f64::min);
    let around = obstacles.walls(place);
    let (from, to) = around.unwrap_or((0.0, width));
    let is_narrow = place.width() < 0.8 * (to - from) && place.x0 - from > 6.0;
    let is_at_edge = around.is_none() && place.x0 < left + 2.0;
    is_narrow && !is_at_edge && (place.center().x - from.midpoint(to)).abs() < 1.5
}

/// Whether a line on the right half of the page ends at the margin, or where others that start elsewhere do.
fn is_at_right(place: Rect, obstacles: &Obstacles) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1.0;
    let [width, _] = obstacles.size;
    let segments = || obstacles.text.segments.iter();
    let left = segments().map(|segment| segment.x0).fold(width, f64::min);
    let same = segments().filter(|segment| near(segment.x1, place.x1) && !near(segment.x0, place.x0)).count();
    place.x0 > 0.5 * width && (near(place.x1, width - left) || same > 1)
}
