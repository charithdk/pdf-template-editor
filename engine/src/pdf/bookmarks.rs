//! The bookmarks that PDF programs show next to the pages: one for each heading, inside each other like their levels.

use crate::layout::Pages;
use crate::layout::text::{PieceKind, TextBlock};
use crate::pdf::objects::{dict, name, real, text};
use crate::pdf::tags::Tags;
use lopdf::{Document, Object, ObjectId};
use std::collections::BTreeMap;

/// Room that stays above a heading when somebody goes there.
const ABOVE: f32 = 8.0;
/// Longer headings are cut off.
const MAX_LENGTH: usize = 200;

pub struct Bookmark {
    level: u8,
    title: String,
    page: Object,
    /// Where it is on the page, from the bottom.
    top: f32,
    tag: Option<ObjectId>,
}

/// Finds the headings in the order in which they are read. `ids` are the pages in the file.
pub fn find(pages: &Pages, ids: &[Object], usual_height: f32, tags: Option<&Tags>) -> Vec<Bookmark> {
    let mut found = BTreeMap::new();
    for (sheet, id) in pages.pages.iter().zip(ids) {
        let height = sheet.body.pdf.as_ref().map_or(usual_height, |placed| placed.page.size[1]);
        for placed in sheet.body.text.iter().filter(|placed| placed.from == 0 && !placed.repeated) {
            let level = placed.block.format.role.level();
            let label = placed.label.as_ref().map(|label| &*label.block.text);
            let title = if level > 0 { title(&placed.block, label) } else { String::new() };
            if !title.is_empty() {
                let top = (height - placed.extent(0).0 + ABOVE).min(height);
                let tag = tags.and_then(|tags| Some(tags.id(tags.paragraph(placed.index)?)));
                found.insert(placed.index, Bookmark { level, title, page: id.clone(), top, tag });
            }
        }
    }
    found.into_values().collect()
}

/// The text of a heading on one line. Images in it have their description.
fn title(block: &TextBlock, label: Option<&str>) -> String {
    let mut words: Vec<&str> = label.map_or(Vec::new(), |label| vec![label, " "]);
    for piece in &block.pieces {
        match &piece.picture {
            Some(picture) => words.extend([" ", picture.alt.as_deref().unwrap_or_default(), " "]),
            None if piece.kind == PieceKind::Tab => words.push(" "),
            None => words.push(&block.text[piece.bytes.clone()]),
        }
    }
    let title = words.concat().split_whitespace().collect::<Vec<_>>().join(" ");
    match title.char_indices().nth(MAX_LENGTH) {
        Some((end, _)) => format!("{}…", title[..end].trim_end()),
        None => title,
    }
}

/// Writes the bookmarks, all of them open.
pub fn write(doc: &mut Document, bookmarks: &[Bookmark], pdf2: bool) -> ObjectId {
    // The first entry stands for all bookmarks together.
    let ids: Vec<ObjectId> = (0..=bookmarks.len()).map(|_| doc.new_object_id()).collect();
    let mut entries = vec![dict([("Type", name("Outlines"))])];
    let mut kids: Vec<Vec<usize>> = vec![Vec::new(); ids.len()];
    // The bookmarks around the current one.
    let mut around: Vec<usize> = Vec::new();
    for (index, bookmark) in (1..).zip(bookmarks) {
        around.retain(|other| bookmarks[other - 1].level < bookmark.level);
        let parent = around.last().copied().unwrap_or(0);
        around.push(index);
        kids[parent].push(index);

        let place =
            |target: Object| Object::from(vec![target, name("XYZ"), Object::Null, real(bookmark.top), Object::Null]);
        let mut entry = dict([("Title", text(&bookmark.title)), ("Parent", ids[parent].into())]);
        let page = place(bookmark.page.clone());
        match bookmark.tag.filter(|_| pdf2) {
            // With PDF 2.0, a bookmark can lead to the heading itself, and not only to a place on the page.
            Some(tag) => {
                entry.set("A", dict([("S", name("GoTo")), ("D", page), ("SD", place(tag.into()))]));
            }
            None => entry.set("Dest", page),
        }
        entries.push(entry);
    }
    let mut inside = vec![0; ids.len()];
    for (index, kids) in kids.iter().enumerate().rev() {
        let (Some(first), Some(last)) = (kids.first(), kids.last()) else { continue };
        inside[index] = kids.iter().map(|kid| 1 + inside[*kid]).sum::<i64>();
        entries[index].set("First", ids[*first]);
        entries[index].set("Last", ids[*last]);
        entries[index].set("Count", inside[index]);
        for pair in kids.windows(2) {
            entries[pair[0]].set("Next", ids[pair[1]]);
            entries[pair[1]].set("Prev", ids[pair[0]]);
        }
    }
    for (id, entry) in ids.iter().zip(entries) {
        doc.set_object(*id, entry);
    }
    ids[0]
}
