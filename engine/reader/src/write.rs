//! Writes PDF files, and copies objects from the PDF that was opened into them.

use flate2::Compression;
use flate2::write::ZlibEncoder;
use hayro_interpret::hayro_syntax::object::{Array, Dict, MaybeRef, Object, ObjectIdentifier, Stream};
use hayro_interpret::hayro_syntax::xref::XRef;
use hayro_interpret::kurbo::Affine;
use std::collections::HashMap;
use std::io::Write;

/// How deep dictionaries and arrays can be in each other.
const MAX_DEPTH: usize = 100;

/// A PDF while it's being written. Objects have the numbers from 1 on, without gaps.
#[derive(Default)]
pub struct Output {
    objects: Vec<Vec<u8>>,
    /// Those that `add` has written, by what they are.
    known: HashMap<Vec<u8>, usize>,
}

impl Output {
    /// Takes the next number for an object that is written later.
    pub fn reserve(&mut self) -> usize {
        self.objects.push(b"null".to_vec());
        self.objects.len()
    }

    pub fn set(&mut self, number: usize, object: Vec<u8>) {
        self.objects[number - 1] = object;
    }

    /// Adds an object. The same one twice becomes one.
    pub fn add(&mut self, object: Vec<u8>) -> usize {
        if let Some(number) = self.known.get(&object) {
            return *number;
        }
        self.objects.push(object.clone());
        self.known.insert(object, self.objects.len());
        self.objects.len()
    }

    /// Adds an object that stays one of its own, even if there is an equal one.
    pub fn push_new(&mut self, object: Vec<u8>) -> usize {
        self.objects.push(object);
        self.objects.len()
    }

    /// The file. This plain form, with the offset of every object in a table, is the only one that the engine reads.
    pub fn finish(self, catalog: usize) -> Vec<u8> {
        let mut file = b"%PDF-1.7\n%\xe2\xe3\xcf\xd3\n".to_vec();
        let mut offsets = Vec::with_capacity(self.objects.len());
        for (i, object) in self.objects.iter().enumerate() {
            offsets.push(file.len());
            push(&mut file, format_args!("{} 0 obj\n", i + 1));
            file.extend_from_slice(object);
            file.extend_from_slice(b"\nendobj\n");
        }
        let start = file.len();
        push(&mut file, format_args!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1));
        for offset in &offsets {
            push(&mut file, format_args!("{offset:010} 00000 n \n"));
        }
        let size = offsets.len() + 1;
        push(&mut file, format_args!("trailer\n<</Size {size}/Root {catalog} 0 R>>\nstartxref\n{start}\n%%EOF\n"));
        file
    }
}

pub fn push(out: &mut Vec<u8>, text: std::fmt::Arguments) {
    out.write_fmt(text).expect("writing to memory works");
}

/// An object with data. The entries of its dictionary come without `Length`.
pub fn stream(entries: &[u8], data: &[u8]) -> Vec<u8> {
    let mut object = Vec::with_capacity(entries.len() + data.len() + 50);
    object.extend_from_slice(b"<<");
    object.extend_from_slice(entries);
    push(&mut object, format_args!("/Length {}>>\nstream\n", data.len()));
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream");
    object
}

/// Like `stream`, but compresses the data.
pub fn compressed(entries: &[u8], data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(data).expect("writing to memory works");
    let data = encoder.finish().expect("writing to memory works");
    stream(&[entries, b"/Filter/FlateDecode"].concat(), &data)
}

pub fn push_name(out: &mut Vec<u8>, name: &[u8]) {
    out.push(b'/');
    for &byte in name {
        if byte.is_ascii_graphic() && !b"#/%()<>[]{}".contains(&byte) {
            out.push(byte);
        } else {
            push(out, format_args!("#{byte:02X}"));
        }
    }
}

pub fn push_string(out: &mut Vec<u8>, bytes: &[u8]) {
    let is_text = bytes.iter().all(|byte| (b' '..=b'~').contains(byte));
    if is_text {
        out.push(b'(');
        for &byte in bytes {
            if b"()\\".contains(&byte) {
                out.push(b'\\');
            }
            out.push(byte);
        }
        out.push(b')');
    } else {
        out.push(b'<');
        for byte in bytes {
            push(out, format_args!("{byte:02X}"));
        }
        out.push(b'>');
    }
}

/// Writes a number with up to eight significant digits, which is more than any program uses to draw with.
pub fn push_number(out: &mut Vec<u8>, value: f64) {
    if !value.is_finite() || value.abs() < 1e-10 {
        return out.push(b'0');
    }
    let magnitude = value.abs().log10().floor() as i32;
    push_decimals(out, value, (7 - magnitude).clamp(0, 10) as usize);
}

/// Writes a distance or position in points.
pub fn push_points(out: &mut Vec<u8>, value: f64) {
    push_decimals(out, if value.is_finite() { value } else { 0.0 }, 4);
}

/// A number with at most so many places after the point, and without zeros at the end.
pub fn decimals(value: f64, places: usize) -> String {
    let mut out = Vec::new();
    push_decimals(&mut out, value, places);
    String::from_utf8(out).expect("they are all digits")
}

/// Pages can have millions of numbers, so this is many times faster than what the standard library does. Only a number
/// right in the middle between two others can become the other one.
fn push_decimals(out: &mut Vec<u8>, value: f64, mut places: usize) {
    const TENS: [f64; 11] = [1.0, 1e1, 1e2, 1e3, 1e4, 1e5, 1e6, 1e7, 1e8, 1e9, 1e10];
    let scaled = (value.abs() * TENS[places]).round();
    if scaled >= 1e15 {
        // No page is that large, and the digits wouldn't be exact.
        return push(out, format_args!("{value:.0}"));
    }
    let mut rest = scaled as u64;
    while places > 0 && rest.is_multiple_of(10) {
        (rest, places) = (rest / 10, places - 1);
    }
    if value < 0.0 && rest > 0 {
        out.push(b'-');
    }
    let mut digits = [0; 20];
    let (mut start, mut count) = (digits.len(), 0);
    while rest > 0 || count <= places {
        if count == places && places > 0 {
            start -= 1;
            digits[start] = b'.';
        }
        start -= 1;
        digits[start] = b'0' + (rest % 10) as u8;
        (rest, count) = (rest / 10, count + 1);
    }
    out.extend_from_slice(&digits[start..]);
}

/// Writes the six numbers of a matrix, followed by a space.
pub fn push_matrix(out: &mut Vec<u8>, matrix: Affine) {
    let [a, b, c, d, e, f] = matrix.as_coeffs();
    let largest = [a, b, c, d].into_iter().map(f64::abs).fold(0.0, f64::max);
    for value in [a, b, c, d] {
        // Tiny values are what's left of rounding.
        push_number(out, if value.abs() < largest * 1e-7 { 0.0 } else { value });
        out.push(b' ');
    }
    for value in [e, f] {
        push_points(out, value);
        out.push(b' ');
    }
}

/// An entry of a dictionary or an array.
#[derive(Clone)]
pub enum Value<'a> {
    Ref(ObjectIdentifier),
    Direct(Object<'a>),
}

impl<'a> From<MaybeRef<Object<'a>>> for Value<'a> {
    fn from(value: MaybeRef<Object<'a>>) -> Self {
        match value {
            MaybeRef::Ref(id) => Value::Ref(id.into()),
            MaybeRef::NotRef(object) => Value::Direct(object),
        }
    }
}

/// Copies objects, together with everything that they refer to.
pub struct Copier<'a> {
    xref: &'a XRef,
    numbers: HashMap<ObjectIdentifier, usize>,
    waiting: Vec<ObjectIdentifier>,
}

impl<'a> Copier<'a> {
    pub fn new(xref: &'a XRef) -> Self {
        Copier { xref, numbers: HashMap::new(), waiting: Vec::new() }
    }

    /// Says what references to an object become. 0 stands for nothing.
    pub fn replace(&mut self, id: ObjectIdentifier, number: usize) {
        self.numbers.insert(id, number);
    }

    pub fn push(&mut self, output: &mut Output, out: &mut Vec<u8>, value: &Value<'a>) {
        self.value(output, out, value, 0);
    }

    /// Writes the entries of a dictionary, apart from some.
    pub fn push_entries(&mut self, output: &mut Output, out: &mut Vec<u8>, dict: &Dict<'a>, without: &[&[u8]]) {
        self.entries(output, out, dict, without, 0);
    }

    fn value(&mut self, output: &mut Output, out: &mut Vec<u8>, value: &Value<'a>, depth: usize) {
        match value {
            Value::Ref(id) => {
                let number = *self.numbers.entry(*id).or_insert_with(|| {
                    self.waiting.push(*id);
                    output.reserve()
                });
                match number {
                    0 => out.extend_from_slice(b" null"),
                    _ => push(out, format_args!(" {number} 0 R")),
                }
            }
            Value::Direct(object) => self.object(output, out, object, depth),
        }
    }

    fn object(&mut self, output: &mut Output, out: &mut Vec<u8>, object: &Object<'a>, depth: usize) {
        if depth > MAX_DEPTH {
            return out.extend_from_slice(b" null");
        }
        match object {
            Object::Null(_) => out.extend_from_slice(b" null"),
            Object::Boolean(value) => push(out, format_args!(" {value}")),
            Object::Number(number) => {
                let value = number.as_f64();
                out.push(b' ');
                // Numbers that aren't whole are written without an exponent, and with as many digits as they need.
                if value.abs() < 1e18 { push(out, format_args!("{value}")) } else { out.push(b'0') }
            }
            Object::String(text) => push_string(out, text.as_bytes()),
            Object::Name(name) => push_name(out, name),
            Object::Array(array) => self.array(output, out, array, depth),
            Object::Dict(dict) => {
                out.extend_from_slice(b"<<");
                self.entries(output, out, dict, &[], depth);
                out.extend_from_slice(b">>");
            }
            Object::Stream(stream) => {
                // A stream is always an object of its own.
                let object = self.stream(output, stream);
                let number = output.add(object);
                push(out, format_args!(" {number} 0 R"));
            }
        }
    }

    fn array(&mut self, output: &mut Output, out: &mut Vec<u8>, array: &Array<'a>, depth: usize) {
        out.push(b'[');
        for entry in array.raw_iter() {
            self.value(output, out, &entry.into(), depth + 1);
        }
        out.push(b']');
    }

    fn entries(&mut self, output: &mut Output, out: &mut Vec<u8>, dict: &Dict<'a>, without: &[&[u8]], depth: usize) {
        for (name, value) in dict.entries() {
            if !without.contains(&&*name) {
                push_name(out, &name);
                self.value(output, out, &value.into(), depth + 1);
            }
        }
    }

    /// Copies a stream, still compressed.
    fn stream(&mut self, output: &mut Output, from: &Stream<'a>) -> Vec<u8> {
        let mut entries = Vec::new();
        self.entries(output, &mut entries, from.dict(), &[b"Length"], 0);
        stream(&entries, &from.raw_data())
    }

    /// Writes everything that the objects copied so far refer to. Has to be called at the end.
    pub fn finish(&mut self, output: &mut Output) {
        while let Some(id) = self.waiting.pop() {
            let object = match self.xref.get::<Object>(id) {
                Some(Object::Stream(stream)) => self.stream(output, &stream),
                Some(object) => {
                    let mut out = Vec::new();
                    self.push(output, &mut out, &Value::Direct(object));
                    out
                }
                None => continue,
            };
            let number = self.numbers[&id];
            output.set(number, object);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_numbers() {
        let number = |value| {
            let mut out = Vec::new();
            push_number(&mut out, value);
            String::from_utf8(out).unwrap()
        };
        assert_eq!(number(0.5), "0.5");
        assert_eq!(number(-12.0), "-12");
        assert_eq!(number(1234.56789), "1234.5679");
        assert_eq!(number(0.000123456789), "0.0001234568");
        assert_eq!(number(-0.00000000001), "0");
        assert_eq!(number(f64::NAN), "0");
        assert_eq!(number(100.0), "100");
        assert_eq!(number(-1e18), "-1000000000000000000");
    }

    #[test]
    fn writes_the_same_numbers_as_the_standard_library() {
        let expected = |value: f64, places: usize| {
            let mut text = format!("{value:.places$}");
            if text.contains('.') {
                text.truncate(text.trim_end_matches('0').trim_end_matches('.').len());
            }
            if text == "-0" { "0".into() } else { text }
        };
        // Numbers of all sizes that look random but are always the same.
        let mut seed = 7u64;
        for i in 0..200_000 {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            let (size, most) = [(1e-3, 10), (2.0, 8), (1200.0, 5), (1e6, 4)][i % 4];
            let value = ((seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5) * size;
            for places in [0, 3, most] {
                assert_eq!(decimals(value, places), expected(value, places));
            }
        }
        for value in [0.0, -0.0, 1.0, 10.0, -0.00001, 0.00005001, 99.99996, 123456.7891, 0.1, 1e14, 5e17] {
            assert_eq!(decimals(value, 4), expected(value, 4));
        }
    }

    #[test]
    fn writes_names_and_strings() {
        let mut out = Vec::new();
        push_name(&mut out, b"A B#\xfc");
        push_string(&mut out, b"a(b)\\");
        push_string(&mut out, b"\x00\xff");
        assert_eq!(out, b"/A#20B#23#FC(a\\(b\\)\\\\)<00FF>");
    }
}
