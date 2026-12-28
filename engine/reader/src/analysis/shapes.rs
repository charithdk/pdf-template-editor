//! Everything on a page that isn't text: lines, boxes, images and drawings.

use crate::content::{Content, Kind, rects};
use hayro_interpret::kurbo::{PathEl, Rect};
use std::collections::HashMap;

pub struct Shape {
    pub atoms: Vec<usize>,
    /// From the top left corner of the page.
    pub place: Rect,
    /// Images and drawings can't be stretched like lines and boxes.
    pub is_rigid: bool,
}

/// What isn't text, sorted by how it behaves.
pub struct Shapes {
    /// What covers the whole page, or can't be seen.
    pub background: Vec<usize>,
    pub shapes: Vec<Shape>,
}

/// Parts of drawings are this close to each other.
const NEAR: f64 = 2.0;
/// Pages with more lines and boxes than this contain drawings made of them.
const MAX_PLAIN: usize = 1500;

/// Sorts all atoms that aren't part of the text. `is_free` says which these are.
pub fn shapes(content: &Content, is_free: &[bool], [width, height]: [f64; 2]) -> Shapes {
    let mut found = Shapes { background: Vec::new(), shapes: Vec::new() };
    let mut plain: Vec<Shape> = Vec::new();
    let mut parts: Vec<(usize, Rect)> = Vec::new();
    for (index, atom) in content.atoms.iter().enumerate().filter(|(index, _)| is_free[*index]) {
        let bounds = atom.bounds;
        let place = Rect::new(bounds.x0, height - bounds.y1, bounds.x1, height - bounds.y0);
        let is_huge = place.width() * place.height() > 0.8 * width * height || place.height() > 0.93 * height;
        let is_empty = matches!(atom.kind, Kind::Word(_)) && place.width() * place.height() <= 0.0;
        if atom.hidden || is_huge || is_empty {
            found.background.push(index);
        } else if is_plain(content, index) {
            plain.push(Shape { atoms: vec![index], place, is_rigid: false });
        } else {
            parts.push((index, place));
        }
    }
    let mut rigid = clusters(&parts);
    if plain.len() > MAX_PLAIN {
        let all: Vec<(usize, Rect)> = plain.iter().map(|shape| (shape.atoms[0], shape.place)).chain(parts).collect();
        rigid = clusters(&all);
        plain.clear();
    }
    // Lines inside a drawing are part of it.
    for shape in plain {
        let own = shape.place.inflate(0.1, 0.1);
        let is_in = |other: &&mut Shape| {
            let shared = own.intersect(other.place.inflate(NEAR, NEAR));
            shared.width() > 0.0 && shared.height() > 0.0 && shared.area() > 0.8 * own.area()
        };
        match rigid.iter_mut().filter(|other| other.atoms.len() > 1).find(is_in) {
            Some(other) => {
                other.atoms.push(shape.atoms[0]);
                other.place = other.place.union(shape.place);
            }
            // Many lines are drawn twice, once for each of the cells next to them.
            None => match found.shapes.iter_mut().rev().find(|other| is_same(other.place, shape.place)) {
                Some(other) => other.atoms.push(shape.atoms[0]),
                None => found.shapes.push(shape),
            },
        }
    }
    rigid.iter_mut().for_each(|shape| shape.atoms.sort_unstable());
    found.shapes.extend(rigid);
    found.shapes.sort_by(|a, b| a.place.y0.total_cmp(&b.place.y0).then(a.place.x0.total_cmp(&b.place.x0)));
    found
}

/// Whether two lines or boxes are in the same place, as far as people can see.
fn is_same(a: Rect, b: Rect) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 0.6;
    near(a.x0, b.x0) && near(a.y0, b.y0) && near(a.x1, b.x1) && near(a.y1, b.y1)
}

/// Whether an atom is only lines and boxes along the edges of the page.
fn is_plain(content: &Content, index: usize) -> bool {
    let Kind::Path(path) = &content.atoms[index].kind else { return false };
    if !path.can_stretch() {
        return false;
    }
    if rects(&path.path).is_some() {
        return true;
    }
    // Boxes can have round corners.
    let mut last = None;
    let (mut straight, mut curved) = (0, 0);
    for element in path.path.elements() {
        let end = match *element {
            PathEl::MoveTo(point) => {
                last = Some(point);
                continue;
            }
            PathEl::LineTo(point) => {
                let from = last.unwrap_or(point);
                if (from.x - point.x).abs() > 0.5 && (from.y - point.y).abs() > 0.5 {
                    return false;
                }
                straight += 1;
                point
            }
            PathEl::QuadTo(_, point) | PathEl::CurveTo(_, _, point) => {
                curved += 1;
                point
            }
            PathEl::ClosePath => continue,
        };
        last = Some(end);
    }
    straight > 0 && curved <= 4
}

/// Puts everything together that touches each other, or almost.
fn clusters(parts: &[(usize, Rect)]) -> Vec<Shape> {
    let mut group: Vec<usize> = (0..parts.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    // Only neighbours on a grid have to be compared.
    const CELL: f64 = 24.0;
    let mut grid: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (i, (_, place)) in parts.iter().enumerate() {
        let around = place.inflate(NEAR, NEAR);
        let cell = |value: f64| (value / CELL).floor() as i32;
        for x in cell(around.x0)..=cell(around.x1) {
            for y in cell(around.y0)..=cell(around.y1) {
                let others = grid.entry((x, y)).or_default();
                // Everything in a cell that touches the same part is connected already.
                for other in others.iter().rev().take(60) {
                    let shared = parts[*other].1.intersect(around);
                    if shared.width() >= 0.0 && shared.height() >= 0.0 {
                        let (a, b) = (root(&mut group, i), root(&mut group, *other));
                        group[a] = b;
                    }
                }
                others.push(i);
            }
        }
    }
    let mut shapes: Vec<(usize, Shape)> = Vec::new();
    let mut known: HashMap<usize, usize> = HashMap::new();
    for (i, (atom, place)) in parts.iter().enumerate() {
        let own = root(&mut group, i);
        let index = *known.entry(own).or_insert_with(|| {
            shapes.push((own, Shape { atoms: Vec::new(), place: *place, is_rigid: true }));
            shapes.len() - 1
        });
        let shape = &mut shapes[index].1;
        shape.atoms.push(*atom);
        shape.place = shape.place.union(*place);
    }
    shapes.into_iter().map(|(_, shape)| shape).collect()
}
