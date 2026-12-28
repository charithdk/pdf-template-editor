//! Short ways to write PDF objects.

use crate::data;
use lopdf::{Dictionary, Object, Stream, StringFormat};
use std::io::Write;

/// Level 6 is much faster than 9 and makes files less than 1% larger.
pub const COMPRESSION: u32 = 6;

pub fn name(name: &str) -> Object {
    Object::Name(name.as_bytes().to_vec())
}

pub fn dict<const N: usize>(entries: [(&str, Object); N]) -> Dictionary {
    let mut dict = Dictionary::new();
    for (key, value) in entries {
        dict.set(key, value);
    }
    dict
}

pub fn real(value: f32) -> Object {
    let rounded = (f64::from(value) * 1000.0).round() / 1000.0;
    if rounded.fract() == 0.0 { Object::Integer(rounded as i64) } else { Object::Real(rounded) }
}

/// A number that something large is multiplied with. Three decimals aren't enough for those.
pub fn factor(value: f32) -> f64 {
    let value = if value.is_finite() { f64::from(value) } else { 0.0 };
    let mut unit = 1000.0;
    while (value * unit).abs() < 100_000.0 && unit < 1e10 {
        unit *= 10.0;
    }
    (value * unit).round() / unit
}

/// Text for people, such as a title: ASCII as it is, everything else as UTF-16. Control characters mean something else
/// there, such as another language, so they are left out.
pub fn text(text: &str) -> Object {
    let text = data::clean(text);
    if text.is_ascii() { Object::String(text.into_bytes(), StringFormat::Literal) } else { wide_text(&text) }
}

/// A text with two bytes or more for each letter, which can have all letters.
pub fn wide_text(text: &str) -> Object {
    let units = std::iter::once(0xFEFF).chain(text.encode_utf16());
    Object::String(units.flat_map(u16::to_be_bytes).collect(), StringFormat::Hexadecimal)
}

pub fn deflated(content: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::new(COMPRESSION));
    encoder.write_all(content).and_then(|()| encoder.finish()).expect("writing to memory works")
}

/// Compresses content if that makes it smaller.
pub fn compressed(dict: Dictionary, content: Vec<u8>) -> Stream {
    let mut stream = Stream::new(dict, content);
    let packed = deflated(&stream.content);
    if packed.len() < stream.content.len() {
        stream.dict.set("Filter", name("FlateDecode"));
        stream.set_content(packed);
    }
    stream
}

/// Appends a number with up to three decimals, which is a thousandth of a point.
pub fn push_number(out: &mut String, value: f32) {
    let thousandths = (f64::from(value) * 1000.0).round() as i64;
    if thousandths < 0 {
        out.push('-');
    }
    let thousandths = thousandths.unsigned_abs();
    push_integer(out, thousandths / 1000);
    let mut fraction = thousandths % 1000;
    if fraction > 0 {
        out.push('.');
        let mut unit = 100;
        while fraction > 0 {
            out.push((b'0' + (fraction / unit) as u8) as char);
            fraction %= unit;
            unit /= 10;
        }
    }
}

fn push_integer(out: &mut String, value: u64) {
    if value >= 10 {
        push_integer(out, value / 10);
    }
    out.push((b'0' + (value % 10) as u8) as char);
}

pub fn push_numbers(out: &mut String, values: &[f32]) {
    for value in values {
        push_number(out, *value);
        out.push(' ');
    }
}

pub fn push_hex(out: &mut String, value: u16) {
    for shift in [12, 8, 4, 0] {
        out.push(char::from_digit(u32::from(value >> shift) & 15, 16).unwrap_or('0').to_ascii_uppercase());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_have_no_control_characters() {
        assert_eq!(text("a\u{1b}de\tb\r\nc"), Object::string_literal("ade b\nc"));
        assert_eq!(text("\u{1}\u{e9}\u{ffff}"), wide_text("\u{e9}"));
    }

    #[test]
    fn writes_short_numbers() {
        let written = |value| {
            let mut out = String::new();
            push_number(&mut out, value);
            out
        };
        for (value, expected) in [
            (0.0, "0"),
            (-0.0, "0"),
            (12.0, "12"),
            (0.5, "0.5"),
            (-1.25, "-1.25"),
            (0.001, "0.001"),
            (0.0004, "0"),
            (-0.0004, "0"),
            (595.28, "595.28"),
            (10.05, "10.05"),
            (99.9996, "100"),
            (1000.01, "1000.01"),
        ] {
            assert_eq!(written(value), expected);
        }
        let mut hex = String::new();
        push_hex(&mut hex, 0x1A0F);
        assert_eq!(hex, "1A0F");
    }
}
