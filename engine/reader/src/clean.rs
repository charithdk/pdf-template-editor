//! Writes the pages of a PDF in the plain form that the engine can read.
//!
//! In it, every page starts at (0, 0), isn't turned, and has its content in one stream. Pages that were taken apart also
//! have a list of where each piece starts in that stream. Notes and form fields become part of the page.

use crate::content::{Content, take_annotations};
use crate::document::{Document, Paper};
use crate::links::{Target, links};
use crate::resources::{Change, Kind, Recipe, write_change};
use crate::write::{Copier, Output, compressed, push, push_matrix, push_points, push_string, stream};
use hayro_interpret::hayro_syntax::object::{Object, Stream};
use hayro_interpret::hayro_syntax::page::Page;
use hayro_interpret::kurbo::{Affine, Rect};
use std::rc::Rc;

pub enum Form<'c> {
    /// Just like it is. If this module has written it in pieces before, it keeps them.
    Whole,
    /// In pieces, which are instructions that work on their own.
    Pieces(&'c Content, &'c [Vec<u8>]),
    /// Only the size.
    Empty,
}

/// Writes all pages of a document, each in the form that it's needed in. Compressing the pieces takes longer than
/// everything else, and isn't worth it for a file that is only read once.
pub fn write<'c>(document: &Document, is_packed: bool, form: impl Fn(usize) -> Form<'c>) -> Vec<u8> {
    let mut output = Output::default();
    let mut copier = Copier::new(document.pdf.xref());
    let catalog = output.reserve();
    let tree = output.reserve();
    let pages = document.pdf.pages();
    let numbers: Vec<usize> = pages.iter().map(|_| output.reserve()).collect();
    for (i, page) in pages.iter().enumerate() {
        let paper = Paper::new(page);
        let mut dict = format!("<</Type/Page/Parent {tree} 0 R/MediaBox").into_bytes();
        push_rect(&mut dict, Rect::new(0.0, 0.0, paper.size[0], paper.size[1]));
        match form(i) {
            Form::Whole => {
                whole(document, page, &paper, &mut output, &mut copier, &mut dict);
                if let Some(pieces) = page.raw().get_raw::<Object>(b"Pieces") {
                    dict.extend_from_slice(b"/Pieces");
                    copier.push(&mut output, &mut dict, &pieces.into());
                }
                push_links(document, page, &paper, &numbers, &mut output, &mut copier, &mut dict);
            }
            Form::Pieces(content, pieces) => {
                let mut start = 0;
                dict.extend_from_slice(b"/Pieces[");
                for piece in pieces {
                    push(&mut dict, format_args!("{start} "));
                    start += piece.len();
                }
                push(&mut dict, format_args!("{start}]"));
                let data = pieces.concat();
                let content_number = output.add(if is_packed { compressed(b"", &data) } else { stream(b"", &data) });
                push(&mut dict, format_args!("/Contents {content_number} 0 R/Resources"));
                dict.extend_from_slice(&content.registry.write(&mut output, &mut copier));
                push_group(page, &mut output, &mut copier, &mut dict);
            }
            Form::Empty => {}
        }
        dict.extend_from_slice(b">>");
        output.set(numbers[i], dict);
    }
    let list: Vec<String> = numbers.iter().map(|number| format!("{number} 0 R")).collect();
    output.set(tree, format!("<</Type/Pages/Count {}/Kids[{}]>>", list.len(), list.join(" ")).into_bytes());
    let mut dict = format!("<</Type/Catalog/Pages {tree} 0 R").into_bytes();
    if let Some(layers) = document.catalog().get_raw::<Object>(b"OCProperties") {
        dict.extend_from_slice(b"/OCProperties");
        copier.push(&mut output, &mut dict, &layers.into());
    }
    dict.extend_from_slice(b">>");
    output.set(catalog, dict);
    copier.finish(&mut output);
    output.finish(catalog)
}

fn push_rect(out: &mut Vec<u8>, rect: Rect) {
    out.push(b'[');
    for value in [rect.x0, rect.y0, rect.x1, rect.y1] {
        push_points(out, value);
        out.push(b' ');
    }
    out.push(b']');
}

/// Copies the space that everything on the page is mixed in.
fn push_group(page: &Page<'static>, output: &mut Output, copier: &mut Copier<'static>, dict: &mut Vec<u8>) {
    if let Some(group) = page.raw().get_raw::<Object>(b"Group") {
        dict.extend_from_slice(b"/Group");
        copier.push(output, dict, &group.into());
    }
}

fn whole(
    document: &Document,
    page: &'static Page<'static>,
    paper: &Paper,
    output: &mut Output,
    copier: &mut Copier<'static>,
    dict: &mut Vec<u8>,
) {
    push_group(page, output, copier, dict);
    let resources = Change::Resources(Rc::new(page.resources().clone()));
    // Content in one stream stays compressed the way it is.
    let single = page.raw().get::<Stream>(b"Contents");
    let mut entries = Vec::new();
    if let Some(content) = &single {
        copier.push_entries(output, &mut entries, content.dict(), &[b"Length"]);
    }
    let write = |entries: &[u8], output: &mut Output| {
        output.add(match &single {
            Some(content) => stream(entries, &content.raw_data()),
            None => compressed(entries, page.page_stream().unwrap_or_default()),
        })
    };
    let notes = take_annotations(document, page, paper).filter(|notes| !notes.atoms.is_empty());
    if notes.is_none() && paper.matrix == Affine::IDENTITY {
        let number = write(&entries, output);
        push(dict, format_args!("/Contents {number} 0 R/Resources"));
        return write_change(&resources, output, copier, dict);
    }
    // A form can have a space of its own, which patterns follow too. And nothing in it can get in the way of the notes.
    entries.extend_from_slice(b"/Type/XObject/Subtype/Form/BBox");
    let shown = page.intersected_crop_box();
    push_rect(&mut entries, Rect::new(shown.x0, shown.y0, shown.x1, shown.y1));
    entries.extend_from_slice(b"/Matrix[");
    push_matrix(&mut entries, paper.matrix);
    entries.extend_from_slice(b"]/Resources");
    write_change(&resources, output, copier, &mut entries);
    let form = write(&entries, output);
    let mut notes = notes.unwrap_or_default();
    let name = notes.registry.name(Kind::Object, b"page".to_vec(), || Recipe::Written(form)).to_owned();
    let mut data = format!("/{name} Do\n").into_bytes();
    data.extend_from_slice(&notes.join(&(0..notes.atoms.len()).collect::<Vec<_>>()));
    let number = output.add(compressed(b"", &data));
    push(dict, format_args!("/Contents {number} 0 R/Resources"));
    dict.extend_from_slice(&notes.registry.write(output, copier));
}

fn push_links(
    document: &Document,
    page: &Page<'static>,
    paper: &Paper,
    numbers: &[usize],
    output: &mut Output,
    copier: &mut Copier<'static>,
    dict: &mut Vec<u8>,
) {
    let links = links(document, page, paper);
    if links.is_empty() {
        return;
    }
    dict.extend_from_slice(b"/Annots[");
    for link in links {
        dict.extend_from_slice(b"<</Type/Annot/Subtype/Link/Rect");
        push_rect(dict, link.place);
        // Some links have a visible frame.
        for key in [&b"Border"[..], b"BS", b"C"] {
            if let Some(value) = link.dict.get_raw::<Object>(key) {
                push(dict, format_args!("/{}", String::from_utf8_lossy(key)));
                copier.push(output, dict, &value.into());
            }
        }
        match link.target {
            Target::Address(address) => {
                dict.extend_from_slice(b"/A<</S/URI/URI");
                push_string(dict, address.as_bytes());
                dict.extend_from_slice(b">>");
            }
            Target::Page(page, position) => {
                push(dict, format_args!("/Dest[{} 0 R", numbers[page]));
                match position {
                    Some([x, y]) => {
                        dict.extend_from_slice(b"/XYZ ");
                        push_points(dict, x);
                        dict.push(b' ');
                        push_points(dict, y);
                        dict.extend_from_slice(b" 0]");
                    }
                    None => dict.extend_from_slice(b"/Fit]"),
                }
            }
        }
        dict.extend_from_slice(b">>");
    }
    dict.push(b']');
}
