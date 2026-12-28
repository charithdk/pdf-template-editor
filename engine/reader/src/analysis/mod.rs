//! Works out what the parts of a page are: text in columns, tables, and what is drawn around them.
//!
//! A PDF only says where each letter and each line goes. Everything else here is a guess, made the way that people see a
//! page. If one is wrong, nothing looks different, because all parts keep their places until someone changes them.

mod colors;
mod drawn;
mod faces;
mod frames;
mod lattice;
mod lists;
mod numbers;
mod output;
mod paragraphs;
mod repeated;
mod shapes;
mod tables;
mod text;

pub use faces::{Face, plain};
pub use numbers::Place;
pub use text::Font;

use crate::content::{Content, Kind};
use crate::document::{Document, Paper};
use crate::links::Link;
use drawn::Drawn;
use frames::{Frame, Obstacles};
use hayro_interpret::kurbo::Rect;
use paragraphs::{Paragraph, join_labels, paragraphs};
use repeated::Repeated;
use shapes::Shapes;
use std::collections::HashMap;
use tables::Table;
use text::Text;

/// Pages with more lines of text than this are maps or plans. They stay one picture.
const MAX_SEGMENTS: usize = 4000;

pub struct Analysis {
    /// What's on the page, in the form that templates have.
    pub page: serde_json::Value,
    /// The atoms of each piece that can move on its own. Together, they are the whole page, in its order.
    pub pieces: Vec<Vec<usize>>,
}

/// How a font is called in the editor.
#[derive(Debug, Clone, PartialEq)]
pub struct Named {
    pub family: String,
    pub is_bold: bool,
    pub is_italic: bool,
    /// Whether the font is made from the letters in the PDF, so it has all that the text needs.
    pub is_own: bool,
}

/// What an atom belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Owner {
    Background,
    /// A line of text, which counts in `Text::segments`.
    Line(usize),
    Shape(usize),
    /// Something in a table, from one of its rows to another or the same.
    Rows(usize, usize, usize, IsRigid),
}

type IsRigid = bool;

struct Parts {
    text: Text,
    tables: Vec<Table>,
    frames: Vec<Frame>,
    shapes: Shapes,
    /// The numbers of the pieces of everything.
    pieces: HashMap<Owner, Vec<usize>>,
}

pub fn analyse(
    document: &Document,
    content: &Content,
    paper: &Paper,
    links: &[Link],
    number: Place,
    name: &mut dyn FnMut(&Font) -> Named,
) -> Option<Analysis> {
    let size = paper.size;
    let colors = colors::Colors::new(document, content);
    let drawn = Drawn::new(content, &|atom| colors.of(atom), size);
    let mut text = Text::new(content, &colors, &drawn, size);
    if text.segments.len() > MAX_SEGMENTS {
        return None;
    }
    join_labels(&mut text);

    let mut tables = lattice::ruled_tables(&text, &drawn);
    for table in &mut tables {
        table.find_header(&text, &drawn);
        table.find_aligns(&text);
    }
    let mut is_free = vec![true; text.segments.len()];
    let mut taken = |tables: &[Table]| -> Vec<bool> {
        tables.iter().flat_map(Table::segments).for_each(|segment| is_free[segment] = false);
        is_free.clone()
    };
    let free = taken(&tables);
    tables.extend(tables::plain_tables(&text, &drawn, &free));
    let free = taken(&tables);

    // Everything that isn't text.
    let mut owners: Vec<Option<Owner>> = vec![None; content.atoms.len()];
    let mut borders: Vec<Border> = Vec::new();
    for (index, segment) in text.segments.iter().enumerate() {
        let atoms = segment.tokens.iter().flat_map(|token| &text.tokens[*token].atoms).chain(&segment.extras);
        atoms.for_each(|atom| owners[*atom] = Some(Owner::Line(index)));
    }
    for (index, atom) in content.atoms.iter().enumerate() {
        if owners[index].is_some() || atom.hidden {
            continue;
        }
        let bounds = atom.bounds;
        let place = Rect::new(bounds.x0, size[1] - bounds.y1, bounds.x1, size[1] - bounds.y0);
        let table = tables.iter().position(|table| {
            let around = table.place.inflate(2.5, 2.5);
            place.x0 >= around.x0 && place.x1 <= around.x1 && place.y0 >= around.y0 && place.y1 <= around.y1
        });
        if let Some(table) = table {
            let is_rigid = !matches!(&atom.kind, Kind::Path(path) if path.can_stretch());
            let (first, last) = rows_of(&tables[table], place);
            let distance = place.center().y - tables[table].rows[last].bottom;
            if place.height() < LINE && !is_rigid && distance.abs() < NEAR {
                borders.push(Border { atom: index, table, row: last, place });
            }
            owners[index] = Some(Owner::Rows(table, first, last, is_rigid));
        }
    }
    for border in borders.iter().filter(|border| border.is_single(&tables[border.table], &borders)) {
        let (table, row) = (border.table, border.row + 1);
        let count = tables[table].rows.len();
        let (first, last) = if row < count { (row, row) } else { (0, count - 1) };
        owners[border.atom] = Some(Owner::Rows(table, first, last, false));
    }
    let is_free: Vec<bool> = owners.iter().map(Option::is_none).collect();
    let shapes = shapes::shapes(content, &is_free, size);
    shapes.background.iter().for_each(|atom| owners[*atom] = Some(Owner::Background));
    for (index, shape) in shapes.shapes.iter().enumerate() {
        shape.atoms.iter().for_each(|atom| owners[*atom] = Some(Owner::Shape(index)));
    }

    let loose: Vec<usize> = (0..text.segments.len()).filter(|index| free[*index]).collect();
    let paragraphs: Vec<Paragraph> = paragraphs(&text, &drawn, &loose, None);
    let pictures: Vec<Rect> = shapes.shapes.iter().filter(|shape| shape.is_rigid).map(|shape| shape.place).collect();
    let obstacles = Obstacles { text: &text, drawn: &drawn, tables: &tables, pictures: &pictures, size, number };
    let frames = frames::frames(paragraphs, &obstacles);
    let size_of = |table: &Table| table.segments().next().map_or(10.0, |segment| text.segments[segment].size);
    let rooms: Vec<(f64, f64)> = tables.iter().map(|table| obstacles.room(table.place, size_of(table), &[])).collect();
    tables.iter_mut().zip(rooms).for_each(|(table, room)| table.widen(room));

    let mut list: Vec<Vec<usize>> = Vec::new();
    let mut pieces: HashMap<Owner, Vec<usize>> = HashMap::new();
    let mut last = None;
    for (atom, owner) in owners.into_iter().enumerate() {
        let owner = owner.unwrap_or(Owner::Background);
        if last != Some(owner) {
            pieces.entry(owner).or_default().push(list.len());
            list.push(Vec::new());
            last = Some(owner);
        }
        list.last_mut()?.push(atom);
    }
    let parts = Parts { text, tables, frames, shapes, pieces };
    let repeated = Repeated::new(&parts, size, number);
    let page = output::page(&parts, content, &drawn, &repeated, links, name);
    Some(Analysis { page, pieces: list })
}

/// Something lower than this is a line.
const LINE: f64 = 3.0;
/// Lines this close to the edge of a row are on it.
const NEAR: f64 = 1.6;

/// A line at the bottom of a row.
struct Border {
    atom: usize,
    table: usize,
    row: usize,
    place: Rect,
}

impl Border {
    /// Whether the other rows have no such line. Then it belongs to what comes after the row: the row with the sum, or the
    /// end of the table. It stays there when rows are added or taken away.
    fn is_single(&self, table: &Table, borders: &[Border]) -> bool {
        let first = table.header_rows;
        if self.row < first {
            return false;
        }
        let other = if self.row > first { self.row - 1 } else { self.row + 1 };
        let is_like = |border: &Border| {
            let starts = (border.place.x0 - self.place.x0).abs() < LINE;
            border.table == self.table
                && border.row == other
                && starts
                && (border.place.x1 - self.place.x1).abs() < LINE
        };
        !borders.iter().any(is_like)
    }
}

/// The first and the last row that something in a table is in.
fn rows_of(table: &Table, place: Rect) -> (usize, usize) {
    let end = table.rows.len() - 1;
    if place.height() < LINE {
        let y = place.center().y;
        let below = table.rows.iter().position(|row| (row.bottom - y).abs() < NEAR);
        let row = below.or_else(|| table.rows.iter().position(|row| y < row.bottom + NEAR)).unwrap_or(end);
        return (row, row);
    }
    let first = table.rows.iter().position(|row| row.bottom > place.y0 + NEAR).unwrap_or(end);
    let last = table.rows.iter().rposition(|row| row.top < place.y1 - NEAR).unwrap_or(0);
    (first.min(last), last)
}
