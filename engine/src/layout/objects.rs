//! Images, barcodes, shapes and text boxes that aren't part of a line of text.

use super::page::Rect;
use super::pictures::{Caption, fit};
use super::shapes::{self, Outline};
use super::stack::Stack;
use super::text::{PageNumbers, Shaper};
use crate::content::{self, ObjectKind};
use crate::template::{Align, Placement, VerticalAlign};
use std::rc::Rc;

/// An object with its text shaped, ready to be placed.
pub struct ShapedObject {
    pub kind: ObjectKind,
    pub width: f32,
    /// As high as asked for, or higher if the text needs it.
    pub height: f32,
    pub align: Align,
    pub space_after: f32,
    pub placement: Option<Placement>,
    pub alt: Option<Rc<str>>,
    pub decorative: bool,
    /// Where it is in the template, if there is text in it.
    pub path: Rc<str>,
    /// The text below a barcode or in a field.
    pub caption: Option<Caption>,
    pub text: Stack,
    /// Where the text is, from the top left corner.
    pub text_left: f32,
    pub text_top: f32,
}

impl ShapedObject {
    /// `width` is the width of the text. An object with a line of its own is never wider.
    pub fn new(shaper: &mut Shaper, object: &content::Object, width: f32, numbers: PageNumbers) -> ShapedObject {
        let mut shaped = ShapedObject {
            kind: object.kind.clone(),
            width: object.width,
            height: object.height,
            align: object.align,
            space_after: object.space_after,
            placement: object.placement,
            alt: object.alt.clone(),
            decorative: object.decorative,
            path: object.path.clone(),
            caption: None,
            text: Stack::default(),
            text_left: 0.0,
            text_top: 0.0,
        };
        let is_in_line = object.placement.is_none();
        match &object.kind {
            ObjectKind::Picture(kind) => {
                let mut size = [object.width, object.height];
                if is_in_line {
                    size = fit(kind, size, [width, shaper.max_height]);
                }
                [shaped.width, shaped.height] = size;
                shaped.caption = Caption::new(shaper, kind, size);
            }
            ObjectKind::Shape { .. } if is_in_line => {
                shaped.width = object.width.min(width);
                shaped.height = object.height.min(shaper.max_height);
            }
            _ => {}
        }
        if let ObjectKind::Shape { shape, padding, vertical_align, .. } = object.kind
            && !object.content.is_empty()
        {
            let [left, top, right, bottom] = shapes::inside(shape);
            let inner = ((right - left) * shaped.width - 2.0 * padding.x).max(1.0);
            shaped.text = Stack::new(shaper, &object.content, inner, numbers);
            let needed = shaped.text.height + 2.0 * padding.y;
            shaped.height = shaped.height.max(needed / (bottom - top));
            let left_over = (bottom - top) * shaped.height - needed;
            shaped.text_left = left * shaped.width + padding.x;
            shaped.text_top = top * shaped.height + padding.y + left_over * vertical_align.share();
        }
        shaped
    }

    /// What to draw for a shape at this place, or nothing for an image, barcode or field.
    pub fn outline(&self, rect: Rect) -> Option<Outline> {
        match self.kind {
            ObjectKind::Shape { shape, from, border, .. } => {
                Some(shapes::outline(shape, from, rect, border.map_or(0.0, |border| border.width)))
            }
            ObjectKind::Picture(_) => None,
        }
    }
}

impl VerticalAlign {
    /// How much of the room that is left over goes above the text.
    pub fn share(self) -> f32 {
        match self {
            VerticalAlign::Top => 0.0,
            VerticalAlign::Middle => 0.5,
            VerticalAlign::Bottom => 1.0,
        }
    }
}

impl Align {
    /// How much of the room that is left over goes to the left of something.
    pub fn share(self) -> f32 {
        match self {
            Align::Start | Align::Justify => 0.0,
            Align::Center => 0.5,
            Align::End => 1.0,
        }
    }
}
