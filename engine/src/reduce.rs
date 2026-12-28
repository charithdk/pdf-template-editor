//! Writes an existing PDF without what a template doesn't use. Otherwise, text that somebody deleted from a page could
//! still be found in the file of the template.

use crate::existing::{ExistingPage, ExistingPdf};
use crate::pdf::existing::{Token, tokens};
use crate::pdf::objects::deflated;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

/// The pieces that are used of each page, or `None` for all of it.
pub type Used = BTreeMap<usize, Option<BTreeSet<u32>>>;

/// The catalog and the list of pages come before the pages.
const FIRST_PAGE: usize = 3;

/// Objects keep their order as long as the same ones are used, so reducing a PDF again gives the same file.
struct Reducer<'a> {
    pdf: &'a ExistingPdf,
    /// The new numbers of objects by their old ones.
    numbers: BTreeMap<u32, usize>,
    /// The objects after the pages.
    others: Vec<Other>,
}

enum Other {
    Old(u32),
    New(Vec<u8>),
}

/// What is left of a page.
struct Rest {
    starts: Vec<usize>,
    content: Vec<u8>,
    /// Of the resources.
    names: BTreeSet<Vec<u8>>,
}

impl ExistingPdf {
    /// Pages and pieces keep their numbers.
    pub fn reduced(&self, used: &Used) -> Vec<u8> {
        let numbers = self.page_numbers.iter().copied().zip(FIRST_PAGE..).collect();
        let mut reducer = Reducer { pdf: self, numbers, others: Vec::new() };
        let mut objects = vec![reducer.catalog(), reducer.page_tree()];
        for (index, page) in self.pages.iter().enumerate() {
            objects.push(reducer.page(index, page, used.get(&index)));
        }
        let mut done = 0;
        while let Some(other) = reducer.others.get_mut(done) {
            objects.push(match other {
                Other::New(object) => std::mem::take(object),
                Other::Old(number) => {
                    let number = *number;
                    reducer.object(number)
                }
            });
            done += 1;
        }
        write(&objects)
    }
}

impl Reducer<'_> {
    fn catalog(&mut self) -> Vec<u8> {
        let mut out = b"<</Type/Catalog/Pages 2 0 R".to_vec();
        for entry in self.pdf.entries_of(1).into_iter().filter(|entry| entry.name == b"OCProperties") {
            self.copy(&mut out, entry.all());
        }
        out.extend_from_slice(b">>");
        out
    }

    fn page_tree(&self) -> Vec<u8> {
        let count = self.pdf.pages.len();
        let pages: Vec<String> = (FIRST_PAGE..FIRST_PAGE + count).map(|number| format!("{number} 0 R")).collect();
        format!("<</Type/Pages/Count {count}/Kids[{}]>>", pages.join(" ")).into_bytes()
    }

    fn page(&mut self, index: usize, page: &ExistingPage, used: Option<&Option<BTreeSet<u32>>>) -> Vec<u8> {
        let mut out = b"<</Type/Page/Parent 2 0 R".to_vec();
        let rest = used.and_then(Option::as_ref).and_then(|pieces| self.rest(page, pieces));
        for entry in self.pdf.entries_of(self.pdf.page_numbers[index]) {
            match (&*entry.name, &rest) {
                (b"Type" | b"Parent", _) => {}
                (b"MediaBox", _) => self.copy(&mut out, entry.all()),
                _ if used.is_none() => {}
                (b"Pieces", Some(rest)) => {
                    let starts: Vec<String> = rest.starts.iter().map(usize::to_string).collect();
                    out.extend_from_slice(format!("/Pieces[{}]", starts.join(" ")).as_bytes());
                }
                (b"Contents", Some(rest)) => {
                    // Reading them expects that they are compressed.
                    let packed = deflated(&rest.content);
                    let entries = format!("<</Filter/FlateDecode/Length {}>>\nstream\n", packed.len());
                    let number = self.add(Other::New([entries.as_bytes(), &packed, b"\nendstream"].concat()));
                    out.extend_from_slice(format!("/Contents {number} 0 R").as_bytes());
                }
                (b"Resources", Some(rest)) => {
                    out.extend_from_slice(b"/Resources<<");
                    for kind in self.pdf.entries_at(entry.value.start) {
                        let mut entries = self.pdf.entries_at(kind.value.start);
                        entries.retain(|entry| rest.names.contains(&entry.name));
                        if !entries.is_empty() {
                            self.copy(&mut out, kind.start..kind.value.start);
                            out.extend_from_slice(b"<<");
                            entries.iter().for_each(|entry| self.copy(&mut out, entry.all()));
                            out.extend_from_slice(b">>");
                        }
                    }
                    out.extend_from_slice(b">>");
                }
                _ => self.copy(&mut out, entry.all()),
            }
        }
        out.extend_from_slice(b">>");
        out
    }

    /// What is left of a page, if not all of it is used.
    fn rest(&self, page: &ExistingPage, used: &BTreeSet<u32>) -> Option<Rest> {
        let old = page.pieces.as_ref()?;
        let is_empty = |piece: usize| old[piece] == old[piece + 1];
        if (0..old.len() - 1).all(|piece| used.contains(&(piece as u32)) || is_empty(piece)) {
            return None;
        }
        let all = self.pdf.content(page)?;
        let (mut starts, mut content) = (vec![0], Vec::new());
        for (piece, ends) in old.windows(2).enumerate() {
            if used.contains(&(piece as u32)) {
                content.extend_from_slice(&all[ends[0]..ends[1]]);
            }
            starts.push(content.len());
        }
        let names = tokens(&content).filter_map(|(_, token)| match token {
            Token::Name(name) => Some(name.to_vec()),
            _ => None,
        });
        Some(Rest { starts, names: names.collect(), content })
    }

    fn object(&mut self, number: u32) -> Vec<u8> {
        let Some((value, end)) = self.pdf.place_of(number) else { return b"null".to_vec() };
        let mut out = Vec::with_capacity(end - value.start);
        let data = value.end..end;
        self.copy(&mut out, value);
        out.extend_from_slice(&self.pdf.file()[data]);
        out
    }

    /// Takes the next number for an object.
    fn add(&mut self, other: Other) -> usize {
        self.others.push(other);
        FIRST_PAGE + self.pdf.pages.len() + self.others.len() - 1
    }

    /// Copies a part of the file. The objects that it refers to get their new numbers.
    fn copy(&mut self, out: &mut Vec<u8>, part: Range<usize>) {
        let part = &self.pdf.file()[part];
        let (mut done, mut numbers) = (0, Vec::new());
        for (place, token) in tokens(part) {
            match token {
                Token::Number(number) => numbers.push((place, number)),
                Token::Operator(b"R") if numbers.len() > 1 => {
                    let (place, number) = numbers.swap_remove(numbers.len() - 2);
                    let old = number as u32;
                    let new = match self.numbers.get(&old) {
                        Some(new) => *new,
                        None => {
                            let new = self.add(Other::Old(old));
                            self.numbers.insert(old, new);
                            new
                        }
                    };
                    out.extend_from_slice(&part[done..place.start]);
                    out.extend_from_slice(new.to_string().as_bytes());
                    done = place.end;
                    numbers.clear();
                }
                _ => numbers.clear(),
            }
        }
        out.extend_from_slice(&part[done..]);
    }
}

/// The file with these objects, in the form that [`ExistingPdf`] reads.
fn write(objects: &[Vec<u8>]) -> Vec<u8> {
    let mut file = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
    let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
    for (i, object) in objects.iter().enumerate() {
        table.push_str(&format!("{:010} 00000 n \n", file.len()));
        file.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
        file.extend_from_slice(object);
        file.extend_from_slice(b"\nendobj\n");
    }
    let (start, size) = (file.len(), objects.len() + 1);
    let end = format!("{table}trailer\n<</Size {size}/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n");
    file.extend_from_slice(end.as_bytes());
    file
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::existing::ExistingPdfs;
    use crate::existing::tests::{file, packed, stream};

    fn text(file: &[u8]) -> String {
        file.iter().map(|byte| char::from(*byte)).collect()
    }

    fn reduced(file: Vec<u8>, used: Used) -> Vec<u8> {
        let mut pdfs = ExistingPdfs::default();
        pdfs.add("pdf/a.pdf".into(), file).unwrap();
        pdfs.get("pdf/a.pdf").unwrap().reduced(&used)
    }

    #[test]
    fn leaves_out_what_is_not_used() {
        let page = |rest: &str| format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200 ]{rest}>>").into_bytes();
        let file = file(&[
            b"<</Type/Catalog/Pages 2 0 R/OCProperties 12 0 R>>",
            b"<</Type/Pages/Count 3/Kids[3 0 R 4 0 R 5 0 R]>>",
            &page("/Pieces[0 12 24 36]/Contents 6 0 R/Resources<</Font<</F1 8 0 R/F2 9 0 R>>/XObject<</X 10 0 R>>>>"),
            &page("/Contents 7 0 R/Resources<</Font<</F1 11 0 R>>>>"),
            &page("/Contents 7 0 R/Resources<<>>/Annots[<</Dest[4 0 R/XYZ 1 2 0]>>]"),
            &packed(b"/F1 1 Tf(a) /F2 1 Tf(b) /X Do(c)    "),
            &packed(b"(second page)"),
            b"<</Name(First 9 0 R)/Same 9 0 R>>",
            b"<</Name(Second)>>",
            &stream("/Name(Picture)", b"8 0 R isn't a reference here"),
            b"<</Name(Third)>>",
            b"<</OCGs[]>>",
        ]);
        let first = reduced(file.clone(), Used::from([(0, Some(BTreeSet::from([1]))), (2, None)]));
        let all = text(&first);
        let mut pdfs = ExistingPdfs::default();
        pdfs.add("pdf/a.pdf".into(), first.clone()).unwrap();
        let pdf = pdfs.get("pdf/a.pdf").unwrap();
        assert_eq!(pdf.content(&pdf.pages[0]).unwrap(), b"/F2 1 Tf(b) ");
        assert!(all.contains("/Pieces[0 0 12 12]") && all.contains("(Second)") && all.contains("OCGs"), "{all}");
        assert!(!all.contains("(First") && !all.contains("Picture") && !all.contains("Third"), "{all}");
        assert!(all.contains("4 0 obj\n<</Type/Page/Parent 2 0 R/MediaBox[0 0 100 200 ]>>"), "{all}");
        assert!(all.contains("/Dest[4 0 R/XYZ 1 2 0]"), "{all}");
        let same = Used::from([(0, Some(BTreeSet::from([1]))), (2, None)]);
        assert_eq!(text(&reduced(first, same)), all);

        let second = text(&reduced(file, Used::from([(0, Some(BTreeSet::from([0, 2]))), (1, None)])));
        assert!(second.contains("/Pieces[0 12 12 24]") && second.contains("8 0 R isn't a reference here"), "{second}");
        // The first font refers to the second one.
        assert!(second.contains("(First 9 0 R)/Same") && second.contains("(Second)") && second.contains("Third"));
    }
}
