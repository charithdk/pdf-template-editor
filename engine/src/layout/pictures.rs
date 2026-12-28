//! Images, QR codes, barcodes and fields to fill in, in a line of text or between the paragraphs.

use super::page::Rect;
use super::shapes::{Step, outline};
use super::text::{PageNumbers, Shaper, TextBlock};
use crate::barcodes::Bar;
use crate::content::{Barcode, Filled, FormField, Look, Paragraph, PictureKind, Run, RunContent, printable};
use crate::template::{Align, Anchor, Corner, FieldKind, Fit, ShapeKind};
use parley::BaseDirection;
use std::rc::Rc;

/// The text below a barcode is a little smaller than the text around it.
const CAPTION_SIZE: f32 = 0.8;
const CAPTION_GAP: f32 = 1.0;
/// How far the text in a field stays away from its edges, if its border isn't thick.
const FIELD_PADDING: f32 = 2.0;
/// How high capital letters are, as a share of the size of the text. Boxes to tick stand next to the middle of them.
const CAPITALS: f32 = 0.66;

/// The text below a barcode or in a field, and its place from the top left corner.
#[derive(Clone)]
pub struct Caption {
    pub block: Rc<TextBlock>,
    pub x: f32,
    pub y: f32,
}

/// Makes something smaller that has no room, without changing its proportions. Only fields with text in them stay as high
/// as they are, because the text doesn't get smaller.
pub fn fit(picture: &PictureKind, [width, height]: [f32; 2], room: [f32; 2]) -> [f32; 2] {
    let (across, down) = ((room[0] / width).min(1.0), (room[1] / height).min(1.0));
    match picture {
        PictureKind::Field(field) if !field.kind.has_state() => [width * across, height * down],
        _ => [width * across.min(down), height * across.min(down)],
    }
}

/// How far a picture in a line of text reaches below the line that the letters stand on. The text in a field stands on the
/// same line as the text around it.
pub fn depth(shaper: &mut Shaper, picture: &PictureKind, caption: Option<&Caption>, size: [f32; 2]) -> f32 {
    let PictureKind::Field(field) = picture else { return 0.0 };
    match field.kind {
        FieldKind::Checkbox | FieldKind::Radio => (size[1] - CAPITALS * field.look.size) / 2.0,
        FieldKind::Text | FieldKind::Dropdown => {
            let any = [Filled { text: "x".into(), path: "".into(), fits: true }];
            let example = if caption.is_none() { Some(Caption::inside(shaper, field, &any, size)) } else { None };
            let caption = caption.or(example.as_ref()).expect("there is always one of them");
            size[1] - caption.y - caption.block.lines[0].baseline
        }
        FieldKind::Signature => 0.0,
    }
}

/// Where an image of this size goes in its room. What reaches out of the room is cut off.
pub fn place([width, height]: [f32; 2], room: Rect, fit: Fit, anchor: Anchor) -> Rect {
    let (x, y) = (room.width / width, room.height / height);
    let scale = match fit {
        Fit::Contain => x.min(y),
        Fit::Cover => x.max(y),
        Fit::Stretch => return room,
    };
    let (width, height) = (width * scale, height * scale);
    let [left, above] = anchor.shares();
    let (x, y) = (room.x + (room.width - width) * left, room.y + (room.height - height) * above);
    Rect { x, y, width, height }
}

impl Caption {
    /// The text that belongs to a picture with this size, if it has any.
    pub fn new(shaper: &mut Shaper, picture: &PictureKind, size: [f32; 2]) -> Option<Caption> {
        match picture {
            PictureKind::Image(_) => None,
            PictureKind::Barcode(barcode) => Caption::below(shaper, barcode, size),
            PictureKind::Field(field) => {
                let is_empty = field.text.iter().all(|piece| piece.text.is_empty());
                (!is_empty).then(|| Caption::inside(shaper, field, &field.text, size))
            }
        }
    }

    fn below(shaper: &mut Shaper, barcode: &Barcode, [width, height]: [f32; 2]) -> Option<Caption> {
        let (look, symbol) = (barcode.caption.as_ref()?, barcode.symbol.as_ref()?);
        let mut look = Look { size: look.size * CAPTION_SIZE, ..look.clone() };
        let text = printable(&symbol.text);
        let content = match &barcode.input {
            Some(path) => RunContent::Value(Filled { text, path: path.clone(), fits: true }),
            None => RunContent::Text(text),
        };
        let mut block = shaper.shape_line(&look, content.clone(), BaseDirection::Ltr);
        let shrink = (width / block.layout.width()).min(height / 2.0 / block.height());
        if shrink < 1.0 {
            look.size *= shrink;
            block = shaper.shape_line(&look, content, BaseDirection::Ltr);
        }
        let (x, y) = ((width - block.layout.width()) / 2.0, height - block.height());
        Some(Caption { block, x, y })
    }

    fn inside(shaper: &mut Shaper, field: &FormField, text: &[Filled], [width, height]: [f32; 2]) -> Caption {
        // Most PDF programs put it there, too. So it doesn't move when somebody has changed it.
        let edge = FIELD_PADDING * whole_border(field).max(1.0);
        let inner = (width - 2.0 * edge).max(1.0);
        let look = &field.look;
        // A piece without a place in the data is from the template itself.
        let content = |piece: &Filled| match piece.path.is_empty() {
            true => RunContent::Text(piece.text.clone()),
            false => RunContent::Value(piece.clone()),
        };
        let runs = text.iter().map(|piece| Run { look: look.clone(), content: content(piece) });
        let paragraph = |align: Align| Paragraph {
            look: look.clone(),
            line_spacing: 1.0,
            align,
            runs: runs.collect(),
            ..Paragraph::default()
        };
        let direction = if field.is_rtl { BaseDirection::Rtl } else { BaseDirection::Ltr };
        if field.multiline {
            let block = shaper.shape_as(&paragraph(field.align), inner, PageNumbers::NONE, direction);
            return Caption { block, x: edge, y: edge };
        }
        let block = shaper.shape_as(&paragraph(Align::Start), f32::MAX, PageNumbers::NONE, direction);
        let left_over = inner - block.layout.width();
        // Of a text that is too long, the start can be seen.
        let share = if left_over < 0.0 { 0.0 } else { field.align.share() };
        let share = if field.is_rtl { 1.0 - share } else { share };
        Caption { x: edge + left_over * share, y: (height - block.height()) / 2.0, block }
    }
}

/// The dark parts of a barcode that fills this area, above its text.
pub fn bars(barcode: &Barcode, caption: Option<&Caption>, area: Rect) -> Vec<Rect> {
    let Some(symbol) = &barcode.symbol else { return Vec::new() };
    let height = caption.map_or(area.height, |caption| (caption.y - CAPTION_GAP).max(0.0));
    let (columns, rows) = (symbol.columns as f32, symbol.rows as f32);
    let (mut column, mut row) = (area.width / columns, height / rows);
    if symbol.rows > 1 {
        // The fields of a QR code are squares.
        column = column.min(row);
        row = column;
    }
    let left = area.x + (area.width - columns * column) / 2.0;
    let top = area.y + (height - rows * row) / 2.0;
    let place = |bar: &Bar| {
        let (x, y) = (left + bar.column as f32 * column, top + bar.row as f32 * row);
        Rect { x, y, width: bar.width as f32 * column, height: row }
    };
    symbol.bars.iter().map(place).collect()
}

/// How thick the border of a field is for PDF programs. Chrome only knows whole numbers. So a thin border would be gone as
/// soon as somebody has changed the field.
pub fn whole_border(field: &FormField) -> f32 {
    field.border.map_or(0.0, |border| border.width.round().max(1.0))
}

/// The edge of a field in this area. Its border is all inside.
pub fn edges(field: &FormField, area: Rect) -> Vec<Step> {
    let border = field.border.map_or(0.0, |border| border.width);
    let rect = Rect {
        x: area.x + border / 2.0,
        y: area.y + border / 2.0,
        width: (area.width - border).max(0.0),
        height: (area.height - border).max(0.0),
    };
    let shape = if field.kind == FieldKind::Radio { ShapeKind::Ellipse } else { ShapeKind::Rectangle };
    outline(shape, Corner::TopLeft, rect, 0.0).steps
}

/// What shows that something is on: a tick, drawn as a line with this width, or a dot.
pub fn tick(kind: FieldKind, area: Rect) -> (Vec<Step>, Option<f32>) {
    let size = area.width.min(area.height);
    let at = |across: f32, down: f32| {
        let (left, top) = (area.x + (area.width - size) / 2.0, area.y + (area.height - size) / 2.0);
        (left + across * size, top + down * size)
    };
    if kind == FieldKind::Radio {
        let (x, y) = at(0.25, 0.25);
        let dot = Rect { x, y, width: size / 2.0, height: size / 2.0 };
        return (outline(ShapeKind::Ellipse, Corner::TopLeft, dot, 0.0).steps, None);
    }
    (vec![Step::Move(at(0.22, 0.53)), Step::Line(at(0.42, 0.73)), Step::Line(at(0.78, 0.28))], Some(0.11 * size))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn images_keep_their_proportions_in_their_room() {
        let room = Rect { x: 10.0, y: 20.0, width: 100.0, height: 50.0 };
        let placed = |size: [f32; 2], fit: Fit, anchor: Anchor| {
            let Rect { x, y, width, height } = place(size, room, fit, anchor);
            [x, y, width, height]
        };
        assert_eq!(placed([4.0, 1.0], Fit::Contain, Anchor::Center), [10.0, 32.5, 100.0, 25.0]);
        assert_eq!(placed([4.0, 1.0], Fit::Contain, Anchor::BottomLeft), [10.0, 45.0, 100.0, 25.0]);
        assert_eq!(placed([1.0, 1.0], Fit::Contain, Anchor::TopRight), [60.0, 20.0, 50.0, 50.0]);
        assert_eq!(placed([1.0, 1.0], Fit::Cover, Anchor::Center), [10.0, -5.0, 100.0, 100.0]);
        assert_eq!(placed([4.0, 1.0], Fit::Cover, Anchor::Left), [10.0, 20.0, 200.0, 50.0]);
        assert_eq!(placed([4.0, 1.0], Fit::Stretch, Anchor::Left), [10.0, 20.0, 100.0, 50.0]);
    }
}
