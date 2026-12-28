//! The path that instructions draw, on pages and in letters that are small drawings.

use hayro_interpret::hayro_syntax::object::{Name, Object};
use hayro_interpret::kurbo::{BezPath, Point};

#[derive(Default)]
pub struct Pen {
    pub path: BezPath,
    start: Point,
    last: Point,
}

impl Pen {
    /// Follows an instruction that adds to the path. Returns whether it was one.
    pub fn follow(&mut self, operator: &[u8], operands: &[&Object<'_>]) -> bool {
        match operator {
            b"m" => {
                if let Some([x, y]) = numbers(operands) {
                    self.start = Point::new(x, y);
                    self.last = self.start;
                    self.path.move_to(self.start);
                }
            }
            b"l" => {
                if let Some([x, y]) = numbers(operands).filter(|_| self.has_path()) {
                    self.last = Point::new(x, y);
                    self.path.line_to(self.last);
                }
            }
            b"c" => {
                if let Some([x1, y1, x2, y2, x, y]) = numbers(operands).filter(|_| self.has_path()) {
                    self.last = Point::new(x, y);
                    self.path.curve_to((x1, y1), (x2, y2), (x, y));
                }
            }
            b"v" => {
                if let Some([x2, y2, x, y]) = numbers(operands).filter(|_| self.has_path()) {
                    let first = self.last;
                    self.last = Point::new(x, y);
                    self.path.curve_to(first, Point::new(x2, y2), self.last);
                }
            }
            b"y" => {
                if let Some([x1, y1, x, y]) = numbers(operands).filter(|_| self.has_path()) {
                    self.last = Point::new(x, y);
                    self.path.curve_to((x1, y1), (x, y), (x, y));
                }
            }
            b"h" => self.close(),
            b"re" => {
                if let Some([x, y, width, height]) = numbers(operands) {
                    self.path.move_to((x, y));
                    self.path.line_to((x + width, y));
                    self.path.line_to((x + width, y + height));
                    self.path.line_to((x, y + height));
                    self.path.close_path();
                    self.start = Point::new(x, y);
                    self.last = self.start;
                }
            }
            _ => return false,
        }
        true
    }

    pub fn close(&mut self) {
        if self.has_path() {
            self.path.close_path();
            self.last = self.start;
        }
    }

    fn has_path(&self) -> bool {
        !self.path.elements().is_empty()
    }
}

pub fn as_name<'o>(object: &'o Object<'static>) -> Option<&'o Name<'static>> {
    match object {
        Object::Name(name) => Some(name),
        _ => None,
    }
}

pub fn as_number(object: &Object<'_>) -> Option<f64> {
    match object {
        Object::Number(number) => Some(number.as_f64()).filter(|number| number.is_finite()),
        _ => None,
    }
}

/// The numbers right before an operator.
pub fn numbers<const N: usize>(operands: &[&Object<'_>]) -> Option<[f64; N]> {
    let from = operands.len().checked_sub(N)?;
    let mut numbers = [0.0; N];
    for (number, operand) in numbers.iter_mut().zip(&operands[from..]) {
        *number = as_number(operand)?;
    }
    Some(numbers)
}
