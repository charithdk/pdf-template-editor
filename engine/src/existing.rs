//! The PDFs that a template brings along, for its pages that come from them.
//!
//! The reader has already written them in one plain form: a table with the place of every object, and pages that say where
//! each of their pieces starts. So this is far smaller than what it takes to read any PDF.

use crate::error::{Code, Error, Result};
use lopdf::{Dictionary, Object, Stream, StringFormat};
use std::collections::BTreeMap;
use std::io::Read;
use std::ops::Range;

/// Arrays and dictionaries in each other.
const MAX_DEPTH: usize = 100;
/// Guards against a small page that unpacks to something enormous.
const MAX_CONTENT: u64 = 64 << 20;

/// The PDFs by the names of their files.
#[derive(Default)]
pub struct ExistingPdfs(BTreeMap<String, ExistingPdf>);

pub struct ExistingPdf {
    file: Vec<u8>,
    /// Where each object starts. The first one has the number 1.
    objects: Vec<usize>,
    pub pages: Vec<ExistingPage>,
    /// The numbers of the pages among the objects.
    pub page_numbers: Vec<u32>,
    /// Which layers there are, and which are visible.
    pub layers: Option<Object>,
}

pub struct ExistingPage {
    pub size: [f32; 2],
    /// Where each piece starts in the content, and where the last one ends. `None` if the page is only there as a whole.
    pub pieces: Option<Vec<usize>>,
    /// Its resources, content and so on.
    pub entries: Dictionary,
}

/// An entry of a dictionary, by its place in the file.
pub struct Entry {
    pub name: Vec<u8>,
    pub start: usize,
    pub value: Range<usize>,
}

impl Entry {
    pub fn all(&self) -> Range<usize> {
        self.start..self.value.end
    }
}

/// What's wrong if this file is damaged.
pub fn unreadable(name: &str) -> String {
    format!("The file {name} in the template can't be read.")
}

impl ExistingPdfs {
    pub fn add(&mut self, name: String, file: Vec<u8>) -> Result<()> {
        let pdf = ExistingPdf::read(file).ok_or_else(|| Error::new(Code::InvalidTemplate, unreadable(&name)))?;
        self.0.insert(name, pdf);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&ExistingPdf> {
        self.0.get(name)
    }
}

impl ExistingPdf {
    fn read(file: Vec<u8>) -> Option<ExistingPdf> {
        let end = file.len().checked_sub(40)?;
        let at = end + find(&file[end..], b"startxref\n")? + 10;
        let start = Parser { data: &file, at }.number()? as usize;
        let mut parser = Parser { data: &file, at: start };
        parser.expect(b"xref\n0 ")?;
        let count = parser.number()? as usize;
        parser.expect(b"\n")?;
        let table = file.get(parser.at..parser.at.checked_add(count.checked_mul(20)?)?)?;
        let offset = |entry: &[u8]| std::str::from_utf8(&entry[..10]).ok()?.parse::<usize>().ok();
        let objects = table.chunks_exact(20).skip(1).map(offset).collect::<Option<Vec<usize>>>()?;
        let mut pdf =
            ExistingPdf { objects, pages: Vec::new(), page_numbers: Vec::new(), layers: None, file: Vec::new() };
        pdf.file = file;
        let catalog = pdf.object(1)?.as_dict().ok()?.clone();
        let tree = pdf.resolve(catalog.get(b"Pages").ok()?)?;
        for page in tree.as_dict().ok()?.get(b"Kids").ok()?.as_array().ok()? {
            let (number, _) = page.as_reference().ok()?;
            let entries = pdf.object(number)?.as_dict().ok()?.clone();
            let numbers = |key: &[u8]| -> Option<Vec<f32>> {
                entries.get(key).ok()?.as_array().ok()?.iter().map(|number| number.as_float().ok()).collect()
            };
            let [x, y, width, height] = numbers(b"MediaBox")?.try_into().ok()?;
            if x != 0.0 || y != 0.0 || !(width > 0.0 && height > 0.0) {
                return None;
            }
            let pieces: Option<Vec<usize>> = match entries.get(b"Pieces") {
                Ok(pieces) => {
                    let number = |number: &Object| number.as_i64().ok().and_then(|number| usize::try_from(number).ok());
                    Some(pieces.as_array().ok()?.iter().map(number).collect::<Option<_>>()?)
                }
                Err(_) => None,
            };
            if pieces.as_ref().is_some_and(|pieces| pieces.is_empty() || !pieces.is_sorted()) {
                return None;
            }
            pdf.page_numbers.push(number);
            pdf.pages.push(ExistingPage { size: [width, height], pieces, entries });
        }
        pdf.layers = catalog.get(b"OCProperties").ok().cloned();
        Some(pdf)
    }

    pub fn file(&self) -> &[u8] {
        &self.file
    }

    /// Which page an object is, if it's one.
    pub fn page_of(&self, number: u32) -> Option<usize> {
        self.page_numbers.iter().position(|page| *page == number)
    }

    pub fn object(&self, number: u32) -> Option<Object> {
        let mut parser = self.parser(number)?;
        let object = parser.object(0)?;
        let Object::Dictionary(mut dict) = object else { return Some(object) };
        let Some(data) = parser.data(&dict) else { return Some(Object::Dictionary(dict)) };
        dict.remove(b"Length");
        let mut stream = Stream::new(dict, self.file.get(data)?.to_vec());
        stream.allows_compression = false;
        Some(Object::Stream(stream))
    }

    fn parser(&self, number: u32) -> Option<Parser<'_>> {
        let start = *self.objects.get((number as usize).checked_sub(1)?)?;
        let mut parser = Parser { data: &self.file, at: start };
        let is_it = parser.number()? == u64::from(number);
        parser.expect(b" 0 obj\n").filter(|()| is_it)?;
        Some(parser)
    }

    /// Where the value of an object is in the file, and the end of the data that can follow it.
    pub fn place_of(&self, number: u32) -> Option<(Range<usize>, usize)> {
        let mut parser = self.parser(number)?;
        let start = parser.at;
        let object = parser.object(0)?;
        let value = start..parser.at;
        let data = object.as_dict().ok().and_then(|dict| parser.data(dict));
        let end = data.map_or(value.end, |data| data.end + b"\nendstream".len());
        (end <= self.file.len()).then_some((value, end))
    }

    /// The entries of the dictionary at this place in the file.
    pub fn entries_at(&self, at: usize) -> Vec<Entry> {
        Parser { data: &self.file, at }.entries().unwrap_or_default()
    }

    pub fn entries_of(&self, number: u32) -> Vec<Entry> {
        self.parser(number).map_or(Vec::new(), |parser| self.entries_at(parser.at))
    }

    /// What a value stands for, if it's a reference.
    pub fn resolve(&self, value: &Object) -> Option<Object> {
        match value {
            Object::Reference((number, _)) => self.object(*number),
            other => Some(other.clone()),
        }
    }

    /// The instructions of a page that is in pieces.
    pub fn content(&self, page: &ExistingPage) -> Option<Vec<u8>> {
        let Object::Stream(stream) = self.resolve(page.entries.get(b"Contents").ok()?)? else { return None };
        let mut content = Vec::new();
        flate2::read::ZlibDecoder::new(&*stream.content).take(MAX_CONTENT).read_to_end(&mut content).ok()?;
        let is_complete = page.pieces.as_ref()?.last()? <= &content.len();
        is_complete.then_some(content)
    }
}

fn find(data: &[u8], text: &[u8]) -> Option<usize> {
    data.windows(text.len()).position(|window| window == text)
}

/// Reads the objects of a file one after the other.
struct Parser<'a> {
    data: &'a [u8],
    at: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Option<u8> {
        self.data.get(self.at).copied()
    }

    /// Goes on after this text, if it comes next.
    fn expect(&mut self, text: &[u8]) -> Option<()> {
        self.data.get(self.at..)?.starts_with(text).then(|| self.at += text.len())
    }

    fn skip_space(&mut self) {
        while self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
            self.at += 1;
        }
    }

    fn word(&mut self, belongs: impl Fn(u8) -> bool) -> &str {
        let start = self.at;
        while self.peek().is_some_and(&belongs) {
            self.at += 1;
        }
        self.data.get(start..self.at).and_then(|word| std::str::from_utf8(word).ok()).unwrap_or_default()
    }

    /// A whole number that isn't negative.
    fn number(&mut self) -> Option<u64> {
        self.word(|byte| byte.is_ascii_digit()).parse().ok()
    }

    /// Where the data is that follows the dictionary of a stream.
    fn data(&mut self, dict: &Dictionary) -> Option<Range<usize>> {
        self.expect(b"\nstream\n")?;
        let length = usize::try_from(dict.get(b"Length").ok()?.as_i64().ok()?).ok()?;
        Some(self.at..self.at.checked_add(length)?)
    }

    fn entries(&mut self) -> Option<Vec<Entry>> {
        self.expect(b"<<")?;
        let mut entries = Vec::new();
        loop {
            self.skip_space();
            if self.expect(b">>").is_some() {
                return Some(entries);
            }
            let start = self.at;
            let name = self.name()?;
            self.skip_space();
            let from = self.at;
            self.object(0)?;
            entries.push(Entry { name, start, value: from..self.at });
        }
    }

    fn object(&mut self, depth: usize) -> Option<Object> {
        self.skip_space();
        if depth > MAX_DEPTH {
            return None;
        }
        match self.peek()? {
            b'/' => Some(Object::Name(self.name()?)),
            b'(' => {
                let mut text = Vec::new();
                loop {
                    self.at += 1;
                    match self.peek()? {
                        b')' => break,
                        b'\\' => {
                            self.at += 1;
                            text.push(self.peek()?);
                        }
                        byte => text.push(byte),
                    }
                }
                self.at += 1;
                Some(Object::String(text, StringFormat::Literal))
            }
            b'<' if self.data.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut dict = Dictionary::new();
                loop {
                    self.skip_space();
                    if self.expect(b">>").is_some() {
                        return Some(Object::Dictionary(dict));
                    }
                    let key = self.name()?;
                    dict.set(key, self.object(depth + 1)?);
                }
            }
            b'<' => {
                self.at += 1;
                let digits = self.word(|byte| byte.is_ascii_hexdigit()).as_bytes();
                let digit = |digit: u8| (digit as char).to_digit(16).unwrap_or(0) as u8;
                let bytes = digits.chunks_exact(2).map(|pair| digit(pair[0]) << 4 | digit(pair[1])).collect();
                self.expect(b">")?;
                Some(Object::String(bytes, StringFormat::Hexadecimal))
            }
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                loop {
                    self.skip_space();
                    if self.expect(b"]").is_some() {
                        return Some(Object::Array(list));
                    }
                    list.push(self.object(depth + 1)?);
                }
            }
            b'0'..=b'9' | b'-' | b'.' => {
                let text = self.word(|byte| byte.is_ascii_digit() || byte == b'-' || byte == b'.');
                let Ok(number) = text.parse::<i64>() else { return Some(Object::Real(text.parse().ok()?)) };
                let end = self.at;
                if let Ok(id) = u32::try_from(number)
                    && self.expect(b" 0 R").is_some()
                {
                    return Some(Object::Reference((id, 0)));
                }
                self.at = end;
                Some(Object::Integer(number))
            }
            _ => match self.word(|byte| byte.is_ascii_alphabetic()) {
                "true" => Some(Object::Boolean(true)),
                "false" => Some(Object::Boolean(false)),
                "null" => Some(Object::Null),
                _ => None,
            },
        }
    }

    fn name(&mut self) -> Option<Vec<u8>> {
        self.expect(b"/")?;
        let is_usual = |byte: u8| byte.is_ascii_graphic() && !b"/%()<>[]{}".contains(&byte);
        let mut rest = self.word(is_usual).as_bytes().iter().copied();
        let mut name = Vec::with_capacity(rest.len());
        while let Some(byte) = rest.next() {
            if byte != b'#' {
                name.push(byte);
                continue;
            }
            let (Some(high), Some(low)) = (rest.next(), rest.next()) else { return None };
            let digit = |digit: u8| (digit as char).to_digit(16).map(|digit| digit as u8);
            name.push(digit(high)? << 4 | digit(low)?);
        }
        Some(name)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// Writes a file as the reader does. Object 1 is the catalog and object 2 the list of pages.
    pub fn file(objects: &[&[u8]]) -> Vec<u8> {
        let mut file = b"%PDF-1.7\n".to_vec();
        let mut table = format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1);
        for (i, object) in objects.iter().enumerate() {
            table.push_str(&format!("{:010} 00000 n \n", file.len()));
            file.extend_from_slice(format!("{} 0 obj\n", i + 1).as_bytes());
            file.extend_from_slice(object);
            file.extend_from_slice(b"\nendobj\n");
        }
        let start = file.len();
        file.extend_from_slice(table.as_bytes());
        file.extend_from_slice(format!("trailer\n<</Size 9/Root 1 0 R>>\nstartxref\n{start}\n%%EOF\n").as_bytes());
        file
    }

    pub fn stream(entries: &str, content: &[u8]) -> Vec<u8> {
        let mut out = format!("<<{entries}/Length {}>>\nstream\n", content.len()).into_bytes();
        out.extend_from_slice(content);
        out.extend_from_slice(b"\nendstream");
        out
    }

    pub fn packed(content: &[u8]) -> Vec<u8> {
        let stream = crate::pdf::objects::compressed(Dictionary::new(), content.to_vec());
        match stream.dict.has(b"Filter") {
            true => self::stream("/Filter/FlateDecode", &stream.content),
            false => {
                // Even if it doesn't become smaller.
                let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::none());
                std::io::Write::write_all(&mut encoder, content).unwrap();
                self::stream("/Filter/FlateDecode", &encoder.finish().unwrap())
            }
        }
    }

    #[test]
    fn reads_all_kinds_of_objects() {
        let values = b"[/A#20B(a\\(b\\)\\\\)<00FF> 1 -2 0.5 -.25 12 0 R null true<</K[1 2]/N<<>>>>]";
        let file = file(&[
            b"<</Type/Catalog/Pages 2 0 R/OCProperties 3 0 R>>",
            b"<</Type/Pages/Count 1/Kids[4 0 R]>>",
            values,
            b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 595.28 841.89 ]/Pieces[0 4 9]/Contents 5 0 R>>",
            &packed(b"q Q\nq f Q"),
        ]);
        let pdf = ExistingPdf::read(file.clone()).unwrap();
        let name = |name: &[u8]| Object::Name(name.to_vec());
        let expected = vec![
            name(b"A B"),
            Object::String(b"a(b)\\".to_vec(), StringFormat::Literal),
            Object::String(vec![0, 255], StringFormat::Hexadecimal),
            1.into(),
            (-2).into(),
            Object::Real(0.5),
            Object::Real(-0.25),
            Object::Reference((12, 0)),
            Object::Null,
            true.into(),
        ];
        let found = pdf.resolve(pdf.layers.as_ref().unwrap()).unwrap();
        let found = found.as_array().unwrap();
        assert_eq!(found[..10], expected);
        assert_eq!(found[10].as_dict().unwrap().get(b"K").unwrap(), &Object::Array(vec![1.into(), 2.into()]));
        let page = &pdf.pages[0];
        assert_eq!((page.size, page.pieces.as_deref()), ([595.28, 841.89], Some(&[0, 4, 9][..])));
        assert_eq!(pdf.content(page).unwrap(), b"q Q\nq f Q");
        assert_eq!((pdf.page_of(4), pdf.page_of(5)), (Some(0), None));

        // Damaged files never cause a crash.
        for i in 0..file.len() {
            for change in [0x01, 0x10, 0xFF] {
                let mut damaged = file.clone();
                damaged[i] ^= change;
                if let Some(pdf) = ExistingPdf::read(damaged) {
                    pdf.pages.iter().for_each(|page| drop(pdf.content(page)));
                    (0..9).for_each(|number| drop(pdf.object(number)));
                }
            }
            assert!(i > file.len() - 10 || ExistingPdf::read(file[..i].to_vec()).is_none());
        }
        assert!(ExistingPdf::read(Vec::new()).is_none());
    }
}
