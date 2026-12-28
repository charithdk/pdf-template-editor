//! Puts pages of existing PDFs into the new one: as they are, or with some of their pieces in other places.

use crate::existing::{ExistingPage, ExistingPdf, ExistingPdfs, unreadable};
use crate::layout::page::{Page, PdfSheet, PlacedPiece};
use crate::pdf::objects::{compressed, dict, name, real};
use crate::pdf::pages::{Sheet, Writer};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::rc::Rc;

/// Copies what the pages need. Everything is copied only once, and stays compressed the way it is.
#[derive(Default)]
pub struct Copies {
    /// The new numbers of objects, by the name of their file and their old numbers.
    numbers: BTreeMap<(String, u32), ObjectId>,
    waiting: Vec<(String, u32)>,
    /// The instructions of pages that are in pieces, by their file and number.
    contents: BTreeMap<(String, usize), Rc<[u8]>>,
    /// The page that each page of a file has become, which is where links to it lead.
    pub targets: BTreeMap<(String, usize), ObjectId>,
}

impl Copies {
    /// Copies a value. What it refers to follows in [`Copies::finish`].
    fn copy(&mut self, doc: &mut Document, pdf: &ExistingPdf, file: &str, value: &Object) -> Object {
        match value {
            Object::Reference((number, _)) => {
                if let Some(page) = pdf.page_of(*number) {
                    return self.targets.get(&(file.to_string(), page)).map_or(Object::Null, |id| (*id).into());
                }
                let key = (file.to_string(), *number);
                let id = self.numbers.entry(key.clone()).or_insert_with(|| {
                    self.waiting.push(key);
                    doc.new_object_id()
                });
                (*id).into()
            }
            Object::Array(list) => list.iter().map(|value| self.copy(doc, pdf, file, value)).collect::<Vec<_>>().into(),
            Object::Dictionary(entries) => self.copy_entries(doc, pdf, file, entries).into(),
            other => other.clone(),
        }
    }

    fn copy_entries(&mut self, doc: &mut Document, pdf: &ExistingPdf, file: &str, entries: &Dictionary) -> Dictionary {
        entries.iter().map(|(key, value)| (key.clone(), self.copy(doc, pdf, file, value))).collect()
    }

    /// Copies everything that the values copied so far refer to.
    pub fn finish(&mut self, doc: &mut Document, pdfs: &ExistingPdfs) {
        while let Some((file, number)) = self.waiting.pop() {
            let Some(pdf) = pdfs.get(&file) else { continue };
            let copy = match pdf.object(number) {
                Some(Object::Stream(Stream { dict, content, .. })) => {
                    let mut stream = Stream::new(self.copy_entries(doc, pdf, &file, &dict), content);
                    stream.allows_compression = false;
                    Object::Stream(stream)
                }
                Some(object) => self.copy(doc, pdf, &file, &object),
                None => Object::Null,
            };
            doc.set_object(self.numbers[&(file, number)], copy);
        }
    }

    /// Which layers there are, and which of them are visible.
    pub fn layers(&mut self, doc: &mut Document, pdfs: &ExistingPdfs) -> Option<Dictionary> {
        let files: BTreeSet<String> = self.targets.keys().map(|(file, _)| file.clone()).collect();
        let mut all: Option<Dictionary> = None;
        for file in files {
            let Some(pdf) = pdfs.get(&file) else { continue };
            let Some(Object::Dictionary(mut layers)) = pdf.layers.as_ref().and_then(|layers| pdf.resolve(layers))
            else {
                continue;
            };
            if let Some(shown) = layers.get(b"D").ok().and_then(|shown| pdf.resolve(shown)) {
                layers.set("D", shown);
            }
            let layers = self.copy_entries(doc, pdf, &file, &layers);
            match &mut all {
                Some(all) => join(all, layers),
                None => all = Some(layers),
            }
        }
        all
    }
}

/// Adds the lists of one dictionary to those of another, also in the dictionaries in them.
fn join(all: &mut Dictionary, more: Dictionary) {
    for (key, value) in more {
        match (all.get_mut(&key), value) {
            (Ok(Object::Array(list)), Object::Array(mut more)) => list.append(&mut more),
            (Ok(Object::Dictionary(all)), Object::Dictionary(more)) => join(all, more),
            (Ok(_), _) => {}
            (Err(_), value) => all.set(key, value),
        }
    }
}

/// Something between the instructions of a page.
#[derive(Debug, PartialEq)]
pub enum Token<'a> {
    Number(f64),
    Name(&'a [u8]),
    Operator(&'a [u8]),
    /// Text, or the start or end of a list.
    Other,
}

/// Goes through instructions, and gives each part with its place.
pub fn tokens(content: &[u8]) -> impl Iterator<Item = (Range<usize>, Token<'_>)> {
    let is_usual = |byte: &u8| byte.is_ascii_graphic() && !b"/()<>[]{}%".contains(byte);
    let mut at = 0;
    std::iter::from_fn(move || {
        while content.get(at)?.is_ascii_whitespace() {
            at += 1;
        }
        let start = at;
        let rest = &content[start..];
        let word = |from: usize| rest[from..].iter().take_while(|byte| is_usual(byte)).count();
        let (length, token) = match rest[0] {
            b'/' => {
                let length = 1 + word(1);
                (length, Token::Name(&rest[1..length]))
            }
            b'(' => {
                let mut length = 1;
                while rest.get(length).is_some_and(|byte| *byte != b')') {
                    length += if rest[length] == b'\\' { 2 } else { 1 };
                }
                ((length + 1).min(rest.len()), Token::Other)
            }
            b'<' if rest.get(1) == Some(&b'<') => (2, Token::Other),
            b'<' => {
                let length = rest.iter().position(|byte| *byte == b'>').map_or(rest.len(), |end| end + 1);
                (length, Token::Other)
            }
            _ => match word(0) {
                0 => (1, Token::Other),
                length => {
                    let text = &rest[..length];
                    let number = std::str::from_utf8(text).ok().and_then(|text| text.parse::<f64>().ok());
                    let number = number.filter(|_| !text[0].is_ascii_alphabetic());
                    (length, number.map_or(Token::Operator(text), Token::Number))
                }
            },
        };
        at = start + length;
        Some((start..at, token))
    })
}

/// Moves the heights in the paths of a piece. What's above `split` moves up by the first distance, and everything else by
/// the second.
fn stretch(out: &mut Vec<u8>, piece: &[u8], split: f64, [above, below]: [f64; 2]) {
    let new = |y: f64| if y > split { y + above } else { y + below };
    let mut written = 0;
    let mut operands: Vec<(Range<usize>, f64)> = Vec::new();
    for (place, token) in tokens(piece) {
        let operator = match token {
            Token::Number(number) => {
                operands.push((place, number));
                continue;
            }
            Token::Operator(operator) => operator,
            _ => {
                operands.clear();
                continue;
            }
        };
        let count = match operator {
            b"m" | b"l" => 2,
            b"v" | b"y" | b"re" => 4,
            b"c" => 6,
            _ => 0,
        };
        let mut change = |place: &Range<usize>, value: f64| {
            out.extend_from_slice(&piece[written..place.start]);
            push_place(out, value);
            written = place.end;
        };
        if let Some(from) = operands.len().checked_sub(count).filter(|_| count > 0) {
            let operands = &operands[from..];
            if operator == b"re" {
                let ((y_place, y), (height_place, height)) = (&operands[1], &operands[3]);
                let start = new(*y);
                change(y_place, start);
                change(height_place, new(y + height) - start);
            } else {
                operands.iter().skip(1).step_by(2).for_each(|(place, y)| change(place, new(*y)));
            }
        }
        operands.clear();
    }
    out.extend_from_slice(&piece[written..]);
}

/// Writes a position with up to four decimals, as the reader does.
fn push_place(out: &mut Vec<u8>, value: f64) {
    let rounded = (value * 1e4).round() / 1e4;
    out.extend_from_slice(if rounded == 0.0 { "0".to_string() } else { rounded.to_string() }.as_bytes());
}

/// The part of the resources that some instructions use.
fn used_resources(resources: &Dictionary, names: &BTreeSet<Vec<u8>>) -> Dictionary {
    let mut used = Dictionary::new();
    for (kind, entries) in resources {
        let Object::Dictionary(entries) = entries else { continue };
        let entries = entries.iter().filter(|(name, _)| names.contains(*name));
        let entries: Dictionary = entries.map(|(name, value)| (name.clone(), value.clone())).collect();
        if !entries.is_empty() {
            used.set(kind.clone(), entries);
        }
    }
    used
}

/// The page that a new one comes from.
struct Origin<'a> {
    file: String,
    pdf: &'a ExistingPdf,
    page: &'a ExistingPage,
    number: usize,
    resources: Dictionary,
}

/// The instructions of a new page, and what they use.
#[derive(Default)]
struct Content {
    out: Vec<u8>,
    /// The names of resources, as in the page that this one comes from.
    names: BTreeSet<Vec<u8>>,
    /// What isn't from there, under names that aren't used there.
    objects: Dictionary,
}

impl Content {
    fn draw(&mut self, origin: &Origin, object: ObjectId) {
        let known = origin.resources.get(b"XObject").and_then(Object::as_dict).ok();
        let is_free = |name: &String| {
            !self.objects.has(name.as_bytes()) && !known.is_some_and(|known| known.has(name.as_bytes()))
        };
        let name = (1..).map(|number| format!("Tl{number}")).find(is_free).expect("numbers don't end");
        self.out.extend_from_slice(format!("/{name} Do\n").as_bytes());
        self.objects.set(name, object);
    }
}

impl Writer<'_> {
    /// Writes a page of an existing PDF, or one that it goes on on.
    pub fn existing_page(&mut self, id: ObjectId, page: &Page, placed: &PdfSheet, tree: ObjectId) {
        let (file, number) = (placed.page.source.to_string(), placed.page.page);
        let pdf = self.pdfs.get(&file).expect("the files were checked when the template was opened");
        let page_entries = &pdf.pages[number].entries;
        let resources = page_entries.get(b"Resources").and_then(Object::as_dict).cloned().unwrap_or_default();
        let origin = Origin { file, pdf, page: &pdf.pages[number], number, resources };
        let [width, height] = origin.page.size;
        // The size stays exactly as it was.
        let area = || Object::from([0.0, 0.0, width, height].map(Object::from).to_vec());
        let shared = self.resources;

        // What the template adds is in objects of its own, because its fonts and images could have the same names.
        let mut sheet = Sheet::new(id, height, None);
        sheet.file = Some(origin.file.clone());
        self.behind(&mut sheet, page);
        let behind = std::mem::take(&mut sheet.content);
        self.in_front(&mut sheet, page);
        let [behind, in_front] = [behind, std::mem::take(&mut sheet.content)].map(|layer| {
            let kind =
                [("Type", name("XObject")), ("Subtype", name("Form")), ("BBox", area()), ("Resources", shared.into())];
            (!layer.is_empty()).then(|| self.doc.add_object(compressed(dict(kind), layer.into_bytes())))
        });

        let mut content = Content::default();
        let mut entries = dict([("Type", name("Page")), ("Parent", tree.into()), ("MediaBox", area())]);
        let mut resources;
        let pieces = page.pieces();
        let is_whole = pieces.is_none();
        if let Some(pieces) = pieces {
            self.push_pieces(&mut content, &origin, &pieces.behind);
            behind.into_iter().for_each(|layer| content.draw(&origin, layer));
            self.push_pieces(&mut content, &origin, &pieces.in_front);
            in_front.into_iter().for_each(|layer| content.draw(&origin, layer));
            resources = self.copy_entries(&origin, &used_resources(&origin.resources, &content.names));
            entries.set("Contents", self.doc.add_object(compressed(Dictionary::new(), content.out)));
        } else {
            resources = self.copy_entries(&origin, &origin.resources);
            let original = page_entries.get(b"Contents").ok().map(|original| self.copy(&origin, original));
            if behind.is_none() && in_front.is_none() {
                entries.extend(&original.map(|original| dict([("Contents", original)])).unwrap_or_default());
            } else {
                // What the page changes must not change what the template adds.
                behind.into_iter().for_each(|layer| content.draw(&origin, layer));
                content.out.extend_from_slice(b"q\n");
                let before = std::mem::replace(&mut content.out, b"\nQ\n".to_vec());
                in_front.into_iter().for_each(|layer| content.draw(&origin, layer));
                let [before, after] =
                    [before, content.out].map(|part| self.doc.add_object(Stream::new(Dictionary::new(), part)));
                let parts = [Some(before.into()), original, Some(after.into())];
                entries.set("Contents", parts.into_iter().flatten().collect::<Vec<Object>>());
            }
        }
        if !content.objects.is_empty() {
            let mut objects = resources.get(b"XObject").and_then(Object::as_dict).cloned().unwrap_or_default();
            objects.extend(&content.objects);
            resources.set("XObject", objects);
        }
        entries.set("Resources", resources);
        if let Ok(group) = page_entries.get(b"Group") {
            entries.set("Group", self.copy(&origin, group));
        }

        let mut annotations = Vec::new();
        if let (true, Ok(Object::Array(links))) = (is_whole, page_entries.get(b"Annots")) {
            for link in links {
                let link = self.copy(&origin, link);
                // The page that it leads to may not be in the document any more.
                let target = link.as_dict().and_then(|link| link.get(b"Dest")).and_then(Object::as_array);
                if !target.is_ok_and(|target| target.first() == Some(&Object::Null)) {
                    annotations.push(link);
                }
            }
        }
        for shape in &placed.shapes {
            if let Some(link) = &placed.page.shapes[shape.index].link {
                self.add_link(&mut sheet, link, "", None, shape.rect);
            }
        }
        annotations.append(&mut sheet.annotations);
        if !annotations.is_empty() {
            entries.set("Annots", annotations);
        }
        self.doc.set_object(id, entries);
    }

    fn copy(&mut self, origin: &Origin, value: &Object) -> Object {
        self.copies.copy(&mut self.doc, origin.pdf, &origin.file, value)
    }

    fn copy_entries(&mut self, origin: &Origin, entries: &Dictionary) -> Dictionary {
        self.copies.copy_entries(&mut self.doc, origin.pdf, &origin.file, entries)
    }

    /// Takes pieces from the original page and puts them where they belong now.
    fn push_pieces(&mut self, content: &mut Content, origin: &Origin, pieces: &[PlacedPiece]) {
        let Origin { file, pdf, page, number, resources } = origin;
        let source = self.copies.contents.entry((file.clone(), *number));
        let read = || {
            let content = pdf.content(page);
            if content.is_none() {
                self.damaged.push(unreadable(file));
            }
            content.unwrap_or_default().into()
        };
        let source = source.or_insert_with(read).clone();
        let starts = page.pieces.as_deref().unwrap_or_default();
        let bytes = |piece: &PlacedPiece| {
            let ends = starts.get(piece.piece as usize..).and_then(|starts| starts.get(..2));
            ends.and_then(|ends| source.get(ends[0]..ends[1])).unwrap_or_default()
        };
        let patterns = resources.get(b"Pattern").and_then(Object::as_dict).ok();
        let is_together = |a: &PlacedPiece, b: &PlacedPiece| a.above == a.below && [a.above; 2] == [b.above, b.below];
        for group in pieces.chunk_by(is_together) {
            let mut names = BTreeSet::new();
            for (_, token) in group.iter().flat_map(|piece| tokens(bytes(piece))) {
                if let Token::Name(name) = token
                    && !names.contains(name)
                {
                    names.insert(name.to_vec());
                }
            }
            // Patterns count from the edge of the page, and only move together with a whole form.
            let has_pattern = patterns.is_some_and(|patterns| names.iter().any(|name| patterns.has(name)));
            // Distances count down, and heights in a PDF up.
            let [above, below] = [group[0].above, group[0].below].map(|distance| -f64::from(distance));
            if above == below && (above == 0.0 || !has_pattern) {
                if above != 0.0 {
                    content.out.extend_from_slice(b"q 1 0 0 1 0 ");
                    push_place(&mut content.out, above);
                    content.out.extend_from_slice(b" cm\n");
                }
                group.iter().for_each(|piece| content.out.extend_from_slice(bytes(piece)));
                if above != 0.0 {
                    content.out.extend_from_slice(b"Q\n");
                }
                content.names.append(&mut names);
                continue;
            }
            let start = if has_pattern { above } else { 0.0 };
            let mut out = Vec::new();
            for piece in group {
                let split = f64::from(page.size[1]) - f64::from(piece.split);
                stretch(&mut out, bytes(piece), split, [above - start, below - start]);
            }
            if start == 0.0 {
                content.out.append(&mut out);
                content.names.append(&mut names);
                continue;
            }
            let [width, height] = page.size;
            let resources = self.copy_entries(origin, &used_resources(resources, &names));
            let entries = dict([
                ("Type", name("XObject")),
                ("Subtype", name("Form")),
                ("BBox", [-width, -height, 2.0 * width, 2.0 * height].map(real).to_vec().into()),
                ("Matrix", [1.0, 0.0, 0.0, 1.0, 0.0, start as f32].map(real).to_vec().into()),
                ("Resources", resources.into()),
            ]);
            let form = self.doc.add_object(compressed(entries, out));
            content.draw(origin, form);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_names_and_numbers() {
        let content = b"/OC <</D[/L0]>>BDC q 1 -0.5 m /F1 9 Tf [<0A/B>-20(a\\)/C)] TJ f* EMC";
        let found: Vec<Token> = tokens(content).map(|(_, token)| token).collect();
        let names = |found: &[Token]| {
            let name = |token: &Token| if let Token::Name(name) = token { Some(name.to_vec()) } else { None };
            found.iter().filter_map(name).collect::<Vec<_>>()
        };
        assert_eq!(names(&found), [&b"OC"[..], b"D", b"L0", b"F1"]);
        assert!(found.contains(&Token::Number(-0.5)) && found.contains(&Token::Operator(b"f*")));
        // Damaged content never causes a crash.
        for i in 0..content.len() {
            for byte in [b'(', b'<', b'/', b'\\', 0xFF] {
                let mut damaged = content.to_vec();
                damaged[i] = byte;
                tokens(&damaged).for_each(drop);
                tokens(&damaged[..i]).for_each(drop);
            }
        }
    }

    #[test]
    fn makes_shapes_longer() {
        let stretched = |piece: &str| {
            let mut out = Vec::new();
            // Everything above 100 stays, and the rest goes down by 20.5.
            stretch(&mut out, piece.as_bytes(), 100.0, [0.0, -20.5]);
            String::from_utf8(out).unwrap()
        };
        assert_eq!(stretched("q 10 50 30.5 100 re W n\n"), "q 10 29.5 30.5 120.5 re W n\n");
        assert_eq!(stretched("0 1 0 rg\n1 150 m 1 50 l h f\n"), "0 1 0 rg\n1 150 m 1 29.5 l h f\n");
        assert_eq!(stretched("1 90 2 120 3 80.25 c S Q"), "1 69.5 2 120 3 59.75 c S Q");
        // A line that is on one side only moves.
        assert_eq!(stretched("10 50 30 0.5 re f"), "10 29.5 30 0.5 re f");
    }

    #[test]
    fn joins_layers() {
        let layers = |number: u32, hidden: u32| {
            let list = |number: u32| Object::from(vec![Object::Reference((number, 0))]);
            dict([("OCGs", list(number)), ("D", dict([("OFF", list(hidden)), ("BaseState", name("ON"))]).into())])
        };
        let mut all = layers(1, 2);
        join(&mut all, layers(3, 4));
        let list = |a: u32, b: u32| Object::from(vec![Object::Reference((a, 0)), Object::Reference((b, 0))]);
        assert_eq!(all.get(b"OCGs").unwrap(), &list(1, 3));
        assert_eq!(all.get(b"D").unwrap().as_dict().unwrap().get(b"OFF").unwrap(), &list(2, 4));
    }
}
