//! Text that goes around images and shapes.

use super::flow::{Area, Room, SLACK, without_lonely_lines};
use super::page::Rect;
use super::tabs::{break_line, settle};
use super::text::{Brush, Line, TextBlock, line_extent, new_id};
use crate::template::Wrap;
use parley::layout::BreakReason;
use parley::{BreakLines, Layout};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;

/// How far text stays away from the sides of an object, and from its lower edge. The upper edge needs nothing, because
/// lines have some space of their own at the bottom.
const DISTANCE_BESIDE: f32 = 9.0;
const DISTANCE_BELOW: f32 = 4.0;
/// Text only goes where at least a few words have room.
const MIN_WIDTH: f32 = 72.0;

/// A part of the page that text stays away from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Obstacle {
    rect: Rect,
    /// Whether there can be text next to it.
    beside: bool,
}

impl Obstacle {
    pub fn new(rect: Rect, wrap: Wrap) -> Option<Obstacle> {
        let beside = match wrap {
            Wrap::Square => true,
            Wrap::TopBottom => false,
            Wrap::Behind | Wrap::Front => return None,
        };
        let rect = Rect {
            x: rect.x - DISTANCE_BESIDE,
            y: rect.y,
            width: rect.width + 2.0 * DISTANCE_BESIDE,
            height: rect.height + DISTANCE_BELOW,
        };
        Some(Obstacle { rect, beside })
    }

    pub fn bottom(&self) -> f32 {
        self.rect.bottom()
    }

    pub fn meets(&self, other: Rect) -> bool {
        let Rect { x, y, .. } = self.rect;
        x < other.right()
            && self.rect.right() > other.x
            && y < other.bottom() - SLACK
            && self.bottom() > other.y + SLACK
    }
}

/// Some lines of a paragraph on one page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Part {
    /// 0 for the current page.
    pub page: usize,
    pub from: usize,
    pub to: usize,
    /// The top of line `from`.
    pub y: f32,
}

/// A paragraph whose lines go around something.
#[derive(Clone)]
pub struct Wrapped {
    pub block: Rc<TextBlock>,
    pub parts: Vec<Part>,
}

/// The paragraphs that were broken into lines anew, and for which surroundings. Nothing has to be done twice while
/// somebody types elsewhere, and lines keep their number, so the editor doesn't draw them again.
#[derive(Default)]
pub struct Wraps(RefCell<BTreeMap<u32, Entry>>);

struct Entry {
    surroundings: Vec<f32>,
    /// `None` if the paragraph can't start on that page.
    wrapped: Option<Wrapped>,
    is_used: bool,
}

impl Wraps {
    pub fn get(
        &self,
        block: &TextBlock,
        surroundings: Vec<f32>,
        wrap: impl FnOnce() -> Option<Wrapped>,
    ) -> Option<Wrapped> {
        let mut entries = self.0.borrow_mut();
        if let Some(entry) = entries.get_mut(&block.id).filter(|entry| entry.surroundings == surroundings) {
            entry.is_used = true;
            return entry.wrapped.clone();
        }
        let wrapped = wrap();
        entries.insert(block.id, Entry { surroundings, wrapped: wrapped.clone(), is_used: true });
        wrapped
    }

    /// Forgets everything that hasn't been used since the last time.
    pub fn sweep(&self) {
        self.0.borrow_mut().retain(|_, entry| std::mem::take(&mut entry.is_used));
    }
}

/// Everything about a page that decides where lines go.
pub fn describe(area: Area, obstacles: &[Obstacle]) -> Vec<f32> {
    let mut numbers = vec![area.left, area.top, area.width, area.bottom, obstacles.len() as f32];
    for Obstacle { rect, beside } in obstacles {
        numbers.extend([rect.x, rect.y, rect.width, rect.height, f32::from(u8::from(*beside))]);
    }
    numbers
}

/// Breaks a paragraph anew so that its lines stay clear of all obstacles. It starts at `y` on the current page, and goes
/// on in the rooms that `room` returns for page 1, 2 and so on. The result is `None` if it should start on the next page
/// instead, which never happens if this page is still empty.
pub fn wrap(
    block: &TextBlock,
    next_id: &Cell<u32>,
    y: f32,
    is_empty: bool,
    room: impl Fn(usize) -> Room,
) -> Option<Wrapped> {
    let mut layout = block.layout.clone();
    let (lines, parts) =
        settle(block.tabs, &mut layout, |layout, with_tabs| break_lines(block, layout, with_tabs, y, is_empty, &room))?;
    Some(Wrapped { block: Rc::new(block.broken_anew(new_id(next_id), layout, lines)), parts })
}

/// Does that once. `with_tabs` is as in [`settle`].
fn break_lines(
    block: &TextBlock,
    layout: &mut Layout<Brush>,
    with_tabs: &[bool],
    y: f32,
    is_empty: bool,
    room: impl Fn(usize) -> Room,
) -> Option<(Vec<Line>, Vec<Part>)> {
    let mut lines: Vec<Line> = Vec::new();
    let mut parts = Vec::new();
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(f32::INFINITY);
    let mut page = 0;
    while !breaker.is_done() {
        let Room { area, obstacles } = room(page);
        let mut sheet = Sheet {
            area,
            obstacles: &obstacles,
            block,
            with_tabs,
            // From the page to the paragraph, whose lines go on below those of the page before.
            shift: lines.last().map_or(0.0, |line| line.bottom) - if page == 0 { y } else { area.top },
            y: if page == 0 { y } else { area.top },
        };
        let from = lines.len();
        let mut states = Vec::new();
        while !breaker.is_done() {
            let state = breaker.state().clone();
            let line = sheet.line(&mut breaker, lines.len());
            if line.bottom - sheet.shift > area.bottom + SLACK {
                breaker.revert_to(state);
                break;
            }
            states.push(state);
            lines.push(line);
        }
        let fitting = states.len();
        let mut count = fitting;
        if !breaker.is_done() {
            // One more line, and whether there's another one after it, is enough to know.
            let state = breaker.state().clone();
            sheet.line(&mut breaker, lines.len());
            let rest = if breaker.is_done() { 1 } else { 2 };
            breaker.revert_to(state.clone());
            count = without_lonely_lines(from, fitting, from + fitting + rest);
            if count == 0 {
                if page == 0 && !is_empty {
                    return None;
                }
                count = fitting;
                if fitting == 0 && obstacles.is_empty() {
                    // Not even an empty page has room for this line.
                    lines.push(sheet.line(&mut breaker, lines.len()));
                    count = 1;
                }
            }
            if count < fitting {
                breaker.revert_to(states.swap_remove(count));
                lines.truncate(from + count);
            }
        }
        if count > 0 {
            parts.push(Part { page, from, to: from + count, y: lines[from].top - sheet.shift });
        } else if page > 0 {
            // The header leaves no room on any page. Then the text goes over it, rather than on endless empty pages.
            sheet.obstacles = &[];
            sheet.y = area.top;
            lines.push(sheet.line(&mut breaker, lines.len()));
            parts.push(Part { page, from, to: from + 1, y: area.top });
        }
        page += 1;
    }
    drop(breaker);
    for (line, broken) in lines.iter_mut().zip(layout.lines()) {
        *line = line_extent(&broken, line.left, line.right);
    }
    Some((lines, parts))
}

/// A page while a paragraph is being broken into lines.
struct Sheet<'a> {
    area: Area,
    obstacles: &'a [Obstacle],
    block: &'a TextBlock,
    with_tabs: &'a [bool],
    shift: f32,
    /// Where the next line starts, if nothing is in the way.
    y: f32,
}

impl Sheet<'_> {
    /// Breaks one line and returns where it is, counted from the top left corner of the paragraph's lines.
    fn line(&mut self, breaker: &mut BreakLines<'_, Brush>, number: usize) -> Line {
        let has_tabs = self.with_tabs.get(number) == Some(&true);
        let state = breaker.state().clone();
        let column = self.block.lines.first().map_or(self.area.width, |line| line.right - line.left);
        let indents = self.area.width - column;
        let mut height = self.block.lines.first().map_or(0.0, |line| line.bottom - line.top);
        let mut needed = self.area.width.min(MIN_WIDTH + indents.max(0.0));
        loop {
            let (y, left, right) = self.free(height, needed);
            // The paragraph's indents count from the edge of the object.
            let (line_left, line_right) = (left - self.area.left, (right - indents).max(left + 1.0) - self.area.left);
            breaker.revert_to(state.clone());
            let new = breaker.state_mut();
            new.set_line_x(line_left);
            new.set_line_max_advance(line_right - line_left);
            new.set_line_y(f64::from(y + self.shift));
            let Some(line) = break_line(breaker, has_tabs) else {
                return Line::new(y + self.shift, y + self.shift, line_left, line_right);
            };
            // Next to an object, an image can be too wide, and a word so long that it had to be broken. Lower down there
            // may be more room.
            let visible = line.metrics.indent + line.metrics.advance - line.metrics.hanging_advance;
            let is_cramped = visible > line_right - line_left + SLACK || line.reason == BreakReason::Emergency;
            if is_cramped && right - left < self.area.width - SLACK {
                needed = right - left + SLACK;
                continue;
            }
            let actual = (line.line_y_end - line.line_y_start) as f32;
            // A line can turn out higher than expected and then meet something else.
            if actual <= height + SLACK || self.free(actual, needed) == (y, left, right) {
                self.y = y + actual;
                let top = line.line_y_start as f32;
                return Line::new(top, top + actual, line_left, line_right);
            }
            height = actual;
        }
    }

    /// The next place with room for a line, and its left and right ends. Next to objects, it's at least `needed` wide.
    fn free(&self, height: f32, needed: f32) -> (f32, f32, f32) {
        let Area { left, width, .. } = self.area;
        let mut y = self.y;
        loop {
            let line = Rect { x: left, y, width, height };
            let mut near: Vec<&Obstacle> = self.obstacles.iter().filter(|obstacle| obstacle.meets(line)).collect();
            near.sort_by(|a, b| a.rect.x.total_cmp(&b.rect.x));
            // The widest gap between the obstacles.
            let mut best = (left, left);
            let mut start = left;
            for (from, to) in near.iter().map(|o| (o.rect.x, o.rect.right())).chain([(line.right(), line.right())]) {
                if from - start > best.1 - best.0 {
                    best = (start, from);
                }
                start = start.max(to);
            }
            if near.is_empty() || best.1 - best.0 >= needed && near.iter().all(|obstacle| obstacle.beside) {
                return (y, best.0, best.1);
            }
            y = near.iter().map(|obstacle| obstacle.bottom()).fold(f32::INFINITY, f32::min);
        }
    }
}
