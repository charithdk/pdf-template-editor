//! Paragraphs below each other in a table cell or text box.

use super::flow::MIN_TEXT;
use super::lists::Numbering;
use super::text::{Label, PageNumbers, Shaper, TextBlock};
use crate::content::Paragraph;
use std::rc::Rc;

#[derive(Default)]
pub struct Stack {
    pub items: Vec<Item>,
    /// With the space above the first paragraph and below the last one.
    pub height: f32,
}

pub struct Item {
    /// Distance from the top of the stack.
    pub y: f32,
    pub block: Rc<TextBlock>,
    pub label: Option<Rc<Label>>,
}

/// How far a stack has been placed, if it goes on from page to page.
#[derive(Debug, Clone, Copy, Default)]
pub struct Cursor {
    paragraph: usize,
    line: usize,
}

/// Some lines of a paragraph in the stack.
pub struct Part<'a> {
    /// Which paragraph this is.
    pub index: usize,
    pub item: &'a Item,
    pub from: usize,
    pub to: usize,
    /// Distance from the top of the part of the stack that is on this page.
    pub y: f32,
}

impl Stack {
    pub fn new(shaper: &mut Shaper, paragraphs: &[Paragraph], width: f32, numbers: PageNumbers) -> Stack {
        let mut numbering = Numbering::default();
        let mut stack = Stack::default();
        for paragraph in paragraphs {
            let (block, label) = shaper.shape_entry(&mut numbering, paragraph, width, numbers);
            let gap = match stack.items.last() {
                Some(above) => above.block.format.space_to(&block.format),
                None => block.format.space_before.min((shaper.max_height - MIN_TEXT).max(0.0)),
            };
            let y = stack.height + gap;
            stack.height = y + block.height();
            stack.items.push(Item { y, block, label });
        }
        stack.height += stack.items.last().map_or(0.0, |last| last.block.format.space_after);
        stack
    }

    /// Where the rest after the cursor starts. The space above a paragraph only belongs to it if it's the first one.
    fn start(&self, cursor: Cursor) -> f32 {
        match (cursor, self.items.get(cursor.paragraph)) {
            (Cursor { paragraph: 0, line: 0 }, _) => 0.0,
            (_, Some(item)) => item.y + item.block.lines[cursor.line].top,
            (_, None) => self.height,
        }
    }

    /// The height of everything after the cursor.
    pub fn rest(&self, cursor: Cursor) -> f32 {
        self.height - self.start(cursor)
    }

    pub fn is_done(&self, cursor: Cursor) -> bool {
        cursor.paragraph >= self.items.len()
    }

    /// Takes as many lines as fit and returns them with the height they need.
    pub fn take(&self, cursor: &mut Cursor, room: f32) -> (Vec<Part<'_>>, f32) {
        self.advance(cursor, |bottom| bottom <= room)
    }

    /// Takes exactly one line, if there is one left.
    pub fn take_line(&self, cursor: &mut Cursor) -> (Vec<Part<'_>>, f32) {
        let mut taken = false;
        self.advance(cursor, |_| !std::mem::replace(&mut taken, true))
    }

    fn advance(&self, cursor: &mut Cursor, mut fits: impl FnMut(f32) -> bool) -> (Vec<Part<'_>>, f32) {
        let mut parts = Vec::new();
        let mut used = 0.0;
        let start = self.start(*cursor);
        while let Some(item) = self.items.get(cursor.paragraph) {
            let Item { y, block, .. } = item;
            let from = cursor.line;
            while cursor.line < block.lines.len() && fits(y + block.lines[cursor.line].bottom - start) {
                used = y + block.lines[cursor.line].bottom - start;
                cursor.line += 1;
            }
            if cursor.line > from {
                let y = y + block.lines[from].top - start;
                parts.push(Part { index: cursor.paragraph, item, from, to: cursor.line, y });
            }
            if cursor.line < block.lines.len() {
                break;
            }
            *cursor = Cursor { paragraph: cursor.paragraph + 1, line: 0 };
        }
        // The space below the last paragraph doesn't go on on the next page.
        if self.is_done(*cursor) && fits(self.height - start) {
            used = self.height - start;
        }
        (parts, used)
    }
}
