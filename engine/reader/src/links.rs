//! Finds the links on a page.

use crate::document::{Document, Paper};
use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Number, Object, String as Text};
use hayro_interpret::hayro_syntax::page::Page;
use hayro_interpret::kurbo::{Point, Rect};

pub struct Link {
    pub dict: Dict<'static>,
    /// Where it is on the page, in points from the bottom left corner.
    pub place: Rect,
    pub target: Target,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Address(String),
    /// A place in the same document: the page, counted from 0, and the position on it.
    Page(usize, Option<[f64; 2]>),
}

/// How many levels a tree of names can have.
const MAX_DEPTH: usize = 20;

/// The links of a page that lead to an address or to a place in the document. Others, such as those that start a
/// program, aren't kept.
pub fn links(document: &Document, page: &Page<'static>, paper: &Paper) -> Vec<Link> {
    let annotations = page.raw().get::<Array>(b"Annots").unwrap_or_default();
    let is_link = |dict: &Dict| dict.get::<Name>(b"Subtype").as_deref() == Some(b"Link");
    annotations.iter::<Dict>().filter(is_link).filter_map(|link| find(document, &link, paper)).collect()
}

fn find(document: &Document, link: &Dict<'static>, paper: &Paper) -> Option<Link> {
    const HIDDEN: u32 = 1 << 1;
    if link.get::<u32>(b"F").unwrap_or(0) & HIDDEN != 0 {
        return None;
    }
    let [x0, y0, x1, y1] = link.get::<[f64; 4]>(b"Rect")?;
    let place = paper.matrix.transform_rect_bbox(Rect::from_points((x0, y0), (x1, y1)));
    let target = match link.get::<Object>(b"Dest") {
        Some(target) => place_of(document, target)?,
        None => {
            let action = link.get::<Dict>(b"A")?;
            match &*action.get::<Name>(b"S")? {
                b"URI" => {
                    let address = action.get::<Text>(b"URI")?;
                    Target::Address(String::from_utf8_lossy(address.as_bytes()).trim().to_owned())
                }
                b"GoTo" => place_of(document, action.get::<Object>(b"D")?)?,
                _ => return None,
            }
        }
    };
    Some(Link { dict: link.clone(), place, target })
}

/// Finds the page that a link leads to.
fn place_of(document: &Document, target: Object<'static>) -> Option<Target> {
    let target = match target {
        Object::Name(name) => document.catalog().get::<Dict>(b"Dests")?.get::<Object>(&*name)?,
        Object::String(name) => {
            let names = document.catalog().get::<Dict>(b"Names")?.get::<Dict>(b"Dests")?;
            named(&names, name.as_bytes(), 0)?
        }
        other => other,
    };
    let list = match target {
        Object::Array(list) => list,
        Object::Dict(dict) => dict.get::<Array>(b"D")?,
        _ => return None,
    };
    let page = list.raw_iter().next()?.as_obj_ref()?;
    let index = *document.page_numbers().get(&page.into())?;
    let paper = Paper::new(document.page(index)?);
    let parts: Vec<Object> = list.iter::<Object>().skip(1).collect();
    let number = |i: usize| match parts.get(i) {
        Some(Object::Number(number)) => Some(Number::as_f64(number)),
        _ => None,
    };
    let position = match parts.first() {
        Some(Object::Name(kind)) => match &**kind {
            b"XYZ" => number(2).map(|top| [number(1).unwrap_or(0.0), top]),
            b"FitH" | b"FitBH" => number(1).map(|top| [0.0, top]),
            b"FitR" => number(4).map(|top| [number(1).unwrap_or(0.0), top]),
            _ => None,
        },
        _ => None,
    };
    Some(Target::Page(
        index,
        position.map(|[x, y]| {
            let place = paper.matrix * Point::new(x, y);
            [place.x, place.y]
        }),
    ))
}

/// Looks a name up in a tree of them.
fn named(tree: &Dict<'static>, name: &[u8], depth: usize) -> Option<Object<'static>> {
    if depth > MAX_DEPTH {
        return None;
    }
    if let Some(names) = tree.get::<Array>(b"Names") {
        let entries: Vec<Object> = names.iter::<Object>().collect();
        let is_it = |entry: &[Object]| matches!(&entry[0], Object::String(text) if text.as_bytes() == name);
        return entries.chunks_exact(2).find(|entry| is_it(entry)).map(|entry| entry[1].clone());
    }
    tree.get::<Array>(b"Kids")?.iter::<Dict>().find_map(|kid| {
        let limits: Vec<Text> = kid.get::<Array>(b"Limits").unwrap_or_default().iter::<Text>().collect();
        let is_outside = matches!(&limits[..], [first, last] if name < first.as_bytes() || name > last.as_bytes());
        if is_outside { None } else { named(&kid, name, depth + 1) }
    })
}
