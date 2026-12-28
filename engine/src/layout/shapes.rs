//! The outlines of shapes, for the editor as well as for the PDF.

use super::page::Rect;
use crate::template::{Corner, ShapeKind};

type Point = (f32, f32);

/// One step of an outline. Positions count from the top left corner of the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Step {
    Move(Point),
    Line(Point),
    /// Two control points and the end.
    Curve(Point, Point, Point),
    Close,
}

/// What to draw for a shape.
#[derive(Debug, Default, PartialEq)]
pub struct Outline {
    /// Is filled, and gets the border.
    pub steps: Vec<Step>,
    /// The head of an arrow. It has the colour of the border.
    pub head: Vec<Step>,
}

/// How far the control points of a quarter circle are from its ends, as a share of the radius.
const ROUND: f32 = 0.552_285;

/// The part of a shape that text can be in: left, top, right and bottom as shares of its size.
pub fn inside(shape: ShapeKind) -> [f32; 4] {
    match shape {
        // The largest rectangle that fits in, as in Word.
        ShapeKind::Ellipse => [0.1465, 0.1465, 0.8535, 0.8535],
        ShapeKind::Triangle => [0.25, 0.5, 0.75, 1.0],
        ShapeKind::Diamond => [0.25, 0.25, 0.75, 0.75],
        _ => [0.0, 0.0, 1.0, 1.0],
    }
}

/// Whether a point is inside of a shape. The round corners of a rectangle don't count.
pub fn contains(shape: ShapeKind, rect: Rect, x: f32, y: f32) -> bool {
    // From the middle, as shares of half the size.
    let across = (x - rect.x) / rect.width * 2.0 - 1.0;
    let down = (y - rect.y) / rect.height * 2.0 - 1.0;
    rect.contains(x, y)
        && match shape {
            ShapeKind::Ellipse => across.hypot(down) <= 1.0,
            ShapeKind::Triangle => across.abs() <= (down + 1.0) / 2.0,
            ShapeKind::Diamond => across.abs() + down.abs() <= 1.0,
            ShapeKind::Rectangle | ShapeKind::RoundedRectangle => true,
            ShapeKind::Line | ShapeKind::Arrow => false,
        }
}

pub fn outline(shape: ShapeKind, from: Corner, rect: Rect, line_width: f32) -> Outline {
    let Rect { x, y, width, height } = rect;
    let (right, bottom) = (x + width, y + height);
    let (middle, centre) = (x + width / 2.0, y + height / 2.0);
    let steps = match shape {
        ShapeKind::Rectangle => polygon(&[(x, y), (right, y), (right, bottom), (x, bottom)]),
        ShapeKind::Triangle => polygon(&[(middle, y), (right, bottom), (x, bottom)]),
        ShapeKind::Diamond => polygon(&[(middle, y), (right, centre), (middle, bottom), (x, centre)]),
        ShapeKind::Ellipse => rounded(rect, width / 2.0, height / 2.0),
        ShapeKind::RoundedRectangle => {
            let radius = width.min(height) / 6.0;
            rounded(rect, radius, radius)
        }
        ShapeKind::Line | ShapeKind::Arrow => {
            let (start, end) = match from {
                Corner::TopLeft => ((x, y), (right, bottom)),
                Corner::TopRight => ((right, y), (x, bottom)),
                Corner::BottomLeft => ((x, bottom), (right, y)),
                Corner::BottomRight => ((right, bottom), (x, y)),
            };
            if shape == ShapeKind::Arrow {
                return arrow(start, end, line_width);
            }
            vec![Step::Move(start), Step::Line(end)]
        }
    };
    Outline { steps, head: Vec::new() }
}

fn polygon(corners: &[Point]) -> Vec<Step> {
    let mut steps: Vec<Step> = corners.iter().map(|corner| Step::Line(*corner)).collect();
    steps[0] = Step::Move(corners[0]);
    steps.push(Step::Close);
    steps
}

/// A rectangle whose corners are quarters of an ellipse.
fn rounded(rect: Rect, rx: f32, ry: f32) -> Vec<Step> {
    let Rect { x, y, width, height } = rect;
    let (right, bottom) = (x + width, y + height);
    let (cx, cy) = (rx * (1.0 - ROUND), ry * (1.0 - ROUND));
    vec![
        Step::Move((x + rx, y)),
        Step::Line((right - rx, y)),
        Step::Curve((right - cx, y), (right, y + cy), (right, y + ry)),
        Step::Line((right, bottom - ry)),
        Step::Curve((right, bottom - cy), (right - cx, bottom), (right - rx, bottom)),
        Step::Line((x + rx, bottom)),
        Step::Curve((x + cx, bottom), (x, bottom - cy), (x, bottom - ry)),
        Step::Line((x, y + ry)),
        Step::Curve((x, y + cy), (x + cx, y), (x + rx, y)),
        Step::Close,
    ]
}

fn arrow(start: Point, end: Point, line_width: f32) -> Outline {
    let (dx, dy) = (end.0 - start.0, end.1 - start.1);
    let length = dx.hypot(dy);
    if length == 0.0 {
        return Outline::default();
    }
    let (dx, dy) = (dx / length, dy / length);
    let head = (3.0 * line_width + 3.0).min(length);
    // The line stops inside the head, so its square end doesn't show at the tip.
    let neck = (end.0 - dx * head, end.1 - dy * head);
    let side = |s: f32| (neck.0 - dy * head * s, neck.1 + dx * head * s);
    Outline {
        steps: vec![Step::Move(start), Step::Line((neck.0 + dx * 0.1, neck.1 + dy * 0.1))],
        head: polygon(&[end, side(0.5), side(-0.5)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECT: Rect = Rect { x: 10.0, y: 20.0, width: 60.0, height: 30.0 };

    #[test]
    fn outlines_touch_all_sides() {
        for shape in [ShapeKind::Rectangle, ShapeKind::RoundedRectangle, ShapeKind::Ellipse, ShapeKind::Diamond] {
            let points = outline(shape, Corner::TopLeft, RECT, 1.0).steps.into_iter().filter_map(|step| match step {
                Step::Move(p) | Step::Line(p) | Step::Curve(_, _, p) => Some(p),
                Step::Close => None,
            });
            let points: Vec<Point> = points.collect();
            let all = |values: Vec<f32>| {
                (values.iter().copied().fold(f32::MAX, f32::min), values.iter().copied().fold(0.0, f32::max))
            };
            assert_eq!(all(points.iter().map(|p| p.0).collect()), (10.0, 70.0), "{shape:?}");
            assert_eq!(all(points.iter().map(|p| p.1).collect()), (20.0, 50.0), "{shape:?}");
        }
    }

    #[test]
    fn lines_and_arrows_start_at_a_corner() {
        let line = outline(ShapeKind::Line, Corner::BottomLeft, RECT, 1.0);
        assert_eq!(line.steps, [Step::Move((10.0, 50.0)), Step::Line((70.0, 20.0))]);
        let flat = Rect { height: 0.0, ..RECT };
        let arrow = outline(ShapeKind::Arrow, Corner::TopRight, flat, 1.0);
        assert_eq!(arrow.steps[0], Step::Move((70.0, 20.0)));
        assert_eq!(arrow.head[0], Step::Move((10.0, 20.0)));
        assert_eq!(arrow.head[1], Step::Line((16.0, 17.0)));
        assert_eq!(outline(ShapeKind::Arrow, Corner::TopLeft, Rect { width: 0.0, ..flat }, 1.0), Outline::default());
    }
}
