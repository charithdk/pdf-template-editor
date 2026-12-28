//! Checks the data against the template's inputs and reads its values.

use crate::dates::Date;
use crate::decimal::Decimal;
use crate::error::{Code, Error, Problem, Result};
use crate::format::Format;
use crate::images::Images;
use crate::json;
use crate::svg::{Lost, Typefaces};
use crate::template::{Input, InputType};
use serde_json::Value;

/// Data that fits the template.
#[derive(Debug)]
pub struct Data {
    /// In place of images, it has their names.
    pub values: Value,
    /// The images that came with the data.
    pub images: Images,
}

/// Reads the data and makes sure it fits. The error lists everything that is wrong, not only the first mistake.
///
/// `known` are the images of the template. The data can use them by their names, as the sample data does. The text in
/// drawings needs fonts.
pub fn parse(json: &str, inputs: &[Input], known: &Images, typefaces: &Typefaces) -> Result<Data> {
    let mut values: Value =
        json::read(json).map_err(|e| Error::new(Code::InvalidData, format!("The data isn't valid JSON: {e}.")))?;
    if !values.is_object() {
        return Err(Error::new(Code::InvalidData, "The data must be an object with a value for each input."));
    }
    let mut check = Check { known, typefaces, images: Images::default(), problems: Vec::new() };
    check.values(&mut values, inputs, "");
    if check.problems.is_empty() {
        Ok(Data { values, images: check.images })
    } else {
        Err(Error::from_problems(Code::InvalidData, "The data doesn't fit this template.", check.problems))
    }
}

/// Finds a value by its name, where dots lead into groups.
pub fn lookup<'a>(data: &'a Value, name: &str) -> Option<&'a Value> {
    name.split('.').try_fold(data, |value, part| value.get(part))
}

struct Check<'a> {
    known: &'a Images,
    typefaces: &'a Typefaces,
    images: Images,
    problems: Vec<Problem>,
}

impl Check<'_> {
    fn values(&mut self, data: &mut Value, inputs: &[Input], prefix: &str) {
        for input in inputs {
            let path = format!("{prefix}{}", input.name);
            let value = input.name.split('.').try_fold(&mut *data, |value, part| value.get_mut(part));
            let Some(value) = value.filter(|value| !is_empty(value)) else {
                if input.required {
                    let message = match input.kind {
                        InputType::List => format!("{path} needs at least one entry"),
                        _ => format!("{path} is missing"),
                    };
                    self.problems.push(Problem::new(path, "missing", message));
                } else if input.kind == InputType::List && lookup(data, &input.name).is_some_and(Value::is_string) {
                    let message = format!("{path} must be a list, but it is empty text");
                    self.problems.push(Problem::new(&path, "wrong-type", message));
                }
                continue;
            };
            self.value(value, input, path);
        }
    }

    fn value(&mut self, value: &mut Value, input: &Input, path: String) {
        let wanted = match input.kind {
            InputType::Date => "a date like 2026-12-24",
            InputType::Boolean => "true or false",
            kind => kind.name(),
        };
        match (input.kind, &mut *value) {
            (InputType::List, Value::Array(entries)) => {
                for (i, entry) in entries.iter_mut().enumerate() {
                    let path = format!("{path}[{i}]");
                    if entry.is_object() {
                        self.values(entry, &input.fields, &format!("{path}."));
                    } else {
                        self.problems.push(wrong_type(path, "an object with a value for each field", entry));
                    }
                }
            }
            (InputType::Image, Value::String(content)) => match self.image(content) {
                Ok((name, lost)) => {
                    let problems = lost.problems(&path);
                    *content = name;
                    self.problems.extend(problems);
                }
                Err(None) => self.problems.push(wrong_type(path, "the content of a PNG, JPEG or SVG image", value)),
                Err(Some(reason)) => {
                    let message = format!("{path} can't be printed. {}", reason.trim_end_matches('.'));
                    self.problems.push(Problem::new(path, "bad-image", message));
                }
            },
            (kind, value) => {
                if Typed::read(value, kind).is_none() {
                    self.problems.push(wrong_type(path, wanted, value));
                }
            }
        }
    }

    /// Finds or adds an image. Returns its name, and what can't be printed of it. It can be the name of an image in the
    /// template, the text of an SVG file, or the content of any file as base64, also with `data:image/png;base64,` in
    /// front. The error says what's wrong with the image, if it is one.
    fn image(&mut self, content: &str) -> std::result::Result<(String, Lost), Option<String>> {
        if self.known.get(content).is_some() {
            return Ok((content.to_string(), Lost::default()));
        }
        let content = content.trim();
        let file = match content.strip_prefix("data:").and_then(|rest| rest.split_once(',')) {
            Some((kind, content)) if kind.to_ascii_lowercase().ends_with(";base64") => base64(content),
            Some((_, content)) => Some(from_address(content)),
            None if content.starts_with('<') => Some(content.as_bytes().to_vec()),
            None => base64(content),
        };
        let file = file.filter(|file| Images::is_image(file)).ok_or(None)?;
        let added = self.images.add_from_data(file, self.typefaces);
        added.map(|(name, lost)| (name, lost.clone())).map_err(|error| Some(error.message))
    }
}

/// Reads text that is written like a part of a web address, where `%3C` stands for `<`.
fn from_address(text: &str) -> Vec<u8> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut at = 0;
    while let Some(byte) = bytes.get(at) {
        let digits = text.get(at + 1..at + 3).filter(|digits| digits.bytes().all(|digit| digit.is_ascii_hexdigit()));
        match digits.and_then(|digits| u8::from_str_radix(digits, 16).ok()).filter(|_| *byte == b'%') {
            Some(byte) => {
                out.push(byte);
                at += 3;
            }
            None => {
                out.push(*byte);
                at += 1;
            }
        }
    }
    out
}

/// Reads bytes that are written as base64, in either of the two alphabets.
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0u32, 0);
    let mut letters = text.bytes().filter(|byte| !byte.is_ascii_whitespace());
    for byte in letters.by_ref().take_while(|byte| *byte != b'=') {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return None,
        };
        bits = bits << 6 | u32::from(value);
        count += 1;
        if count % 4 == 0 {
            out.extend_from_slice(&bits.to_be_bytes()[1..]);
            bits = 0;
        }
    }
    match count % 4 {
        1 => return None,
        2 => out.push((bits >> 4) as u8),
        3 => out.extend_from_slice(&(bits >> 2).to_be_bytes()[2..]),
        _ => {}
    }
    letters.all(|byte| byte == b'=').then_some(out)
}

fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(s) => s.trim().is_empty(),
        Value::Array(entries) => entries.is_empty(),
        _ => false,
    }
}

fn wrong_type(path: String, wanted: &str, value: &Value) -> Problem {
    let found = match value {
        Value::Null => "empty".to_string(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => format!("the number {n}"),
        Value::String(s) => {
            let short: String = s.chars().take(40).collect();
            if short.len() < s.len() { format!("\"{short}...\"") } else { format!("\"{s}\"") }
        }
        Value::Array(_) => "a list".to_string(),
        Value::Object(_) => "an object".to_string(),
    };
    let message = format!("{path} must be {wanted}, but it is {found}");
    Problem::new(path, "wrong-type", message)
}

/// A value that fits the type of its input.
#[derive(Debug, Clone, PartialEq)]
pub enum Typed {
    Text(String),
    Number(Decimal),
    Date(Date),
    Boolean(bool),
    /// The name of an image.
    Image(String),
    /// A list with entries in it.
    List,
}

impl Typed {
    /// Reads a value. `None` if there is nothing in it, or if it doesn't fit.
    pub fn read(value: &Value, kind: InputType) -> Option<Typed> {
        if is_empty(value) {
            return None;
        }
        match (kind, value) {
            (InputType::Text, Value::String(text)) => Some(Typed::Text(clean(text))),
            (InputType::Text, Value::Number(number)) => {
                Decimal::parse(&number.to_string()).map(|number| Typed::Text(number.to_string()))
            }
            (InputType::Number, Value::Number(number)) => Decimal::parse(&number.to_string()).map(Typed::Number),
            (InputType::Number, Value::String(text)) => Decimal::parse(text.trim()).map(Typed::Number),
            (InputType::Date, Value::String(text)) => Date::parse(text.trim()).map(Typed::Date),
            (InputType::Boolean, Value::Bool(value)) => Some(Typed::Boolean(*value)),
            (InputType::Boolean, Value::String(text)) => {
                text.trim().to_ascii_lowercase().parse().ok().map(Typed::Boolean)
            }
            (InputType::Image, Value::String(name)) => Some(Typed::Image(name.clone())),
            (InputType::List, Value::Array(_)) => Some(Typed::List),
            _ => None,
        }
    }

    /// The value as it's printed. `language` is that of the document. Without a format for this type, it's printed as it
    /// is in the data.
    pub fn print(&self, format: Option<&Format>, language: &str) -> String {
        let printed = match (self, format) {
            (Typed::Text(text), _) => return text.clone(),
            (Typed::Number(number), Some(Format::Number(format))) => format.print(number),
            (Typed::Number(number), _) => return number.to_string(),
            (Typed::Date(date), Some(Format::Date(format))) => format.print(*date, language),
            (Typed::Date(date), _) => return date.to_string(),
            (Typed::Boolean(value), Some(Format::Boolean(format))) => format.print(*value).to_string(),
            (Typed::Boolean(value), _) => return if *value { "Yes" } else { "No" }.to_string(),
            (Typed::Image(_) | Typed::List, _) => return String::new(),
        };
        clean(&printed)
    }
}

/// Removes characters that can't be drawn, and gives line breaks one spelling.
pub fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                chars.next_if_eq(&'\n');
                out.push('\n');
            }
            '\n' | '\u{b}' | '\u{c}' | '\u{85}' | '\u{2028}' | '\u{2029}' => out.push('\n'),
            '\t' => out.push(' '),
            '\u{feff}' | '\u{fffc}'..='\u{ffff}' => {}
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// The same for text that can only have one line.
pub fn one_line(text: &str) -> String {
    clean(text).replace('\n', " ")
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::fonts::tests::carlito;
    use crate::images::tests::png;
    use png::ColorType;

    fn inputs() -> Vec<Input> {
        serde_json::from_str(
            r#"[{"name":"customer.name","type":"text","required":true},{"name":"note","type":"text"},{"name":"total","type":"number","required":true},
               {"name":"items","type":"list","required":true,"fields":[{"name":"name","type":"text","required":true},{"name":"price","type":"number"}]}]"#,
        )
        .unwrap()
    }

    fn read(json: &str, inputs: &[Input]) -> Result<Data> {
        let mut known = Images::default();
        let typefaces = Typefaces::all(&carlito());
        known.add(Some("images/logo.png".into()), png(ColorType::Rgb), &typefaces).unwrap();
        parse(json, inputs, &known, &typefaces)
    }

    fn problems_with(json: &str, inputs: &[Input]) -> Vec<String> {
        read(json, inputs)
            .err()
            .map(|e| e.problems.into_iter().map(|p| format!("{} | {} | {}", p.path, p.code, p.message)).collect())
            .unwrap_or_default()
    }

    fn problems(json: &str) -> Vec<String> {
        problems_with(json, &inputs())
    }

    #[test]
    fn accepts_data_that_fits() {
        assert!(
            problems(r#"{"customer":{"name":"Zoë"},"total":"12.50","items":[{"name":7,"price":1}],"extra":true}"#)
                .is_empty()
        );
    }

    #[test]
    fn lists_everything_that_is_wrong() {
        assert_eq!(
            problems(
                r#"{"customer":{"name":" "},"note":true,"total":"1,250.00","items":[{"name":"A","price":{}},{"price":2},5]}"#
            ),
            [
                "customer.name | missing | customer.name is missing",
                "note | wrong-type | note must be text, but it is true",
                "total | wrong-type | total must be a number, but it is \"1,250.00\"",
                "items[0].price | wrong-type | items[0].price must be a number, but it is an object",
                "items[1].name | missing | items[1].name is missing",
                "items[2] | wrong-type | items[2] must be an object with a value for each field, but it is the number 5",
            ]
        );
        assert_eq!(
            problems(r#"{"customer":"Zoë","total":1,"items":[]}"#),
            ["customer.name | missing | customer.name is missing", "items | missing | items needs at least one entry"]
        );
        assert_eq!(
            read("[1]", &inputs()).unwrap_err().message,
            "The data must be an object with a value for each input."
        );
        assert!(read("{", &inputs()).unwrap_err().message.starts_with("The data isn't valid JSON: "));
    }

    #[test]
    fn checks_dates_images_and_nested_lists() {
        let inputs: Vec<Input> = serde_json::from_str(
            r#"[{"name":"due","type":"date","required":true},{"name":"paid","type":"boolean"},{"name":"photo","type":"image"},
               {"name":"orders","type":"list","fields":[{"name":"at","type":"date"},{"name":"items","type":"list","required":true,"fields":[
                 {"name":"price","type":"number","required":true},{"name":"picture","type":"image"}]}]}]"#,
        )
        .unwrap();
        let fine = r#"{"due":" 2026-12-24T10:00Z","paid":"false","photo":"images/logo.png","orders":[
            {"at":"2026-01-01","items":[{"price":1}]},{"items":[{"price":"2"}]}]}"#;
        assert_eq!(problems_with(fine, &inputs), [""; 0]);
        assert_eq!(problems_with(r#"{"due":"2026-12-24","paid":null,"photo":"","orders":[]}"#, &inputs), [""; 0]);
        assert_eq!(
            problems_with(
                r#"{"due":"24.12.2026","paid":"yes","photo":"https://a.example/photo.png",
                    "orders":[{"at":1766534400,"items":[]},{"items":[{"price":true,"picture":7},{}]},{"items":""},{"items":{}}]}"#,
                &inputs
            ),
            [
                "due | wrong-type | due must be a date like 2026-12-24, but it is \"24.12.2026\"",
                "paid | wrong-type | paid must be true or false, but it is \"yes\"",
                "photo | wrong-type | photo must be the content of a PNG, JPEG or SVG image, but it is \"https://a.example/photo.png\"",
                "orders[0].at | wrong-type | orders[0].at must be a date like 2026-12-24, but it is the number 1766534400",
                "orders[0].items | missing | orders[0].items needs at least one entry",
                "orders[1].items[0].price | wrong-type | orders[1].items[0].price must be a number, but it is true",
                "orders[1].items[0].picture | wrong-type | orders[1].items[0].picture must be an image, but it is the number 7",
                "orders[1].items[1].price | missing | orders[1].items[1].price is missing",
                "orders[2].items | missing | orders[2].items needs at least one entry",
                "orders[3].items | wrong-type | orders[3].items must be a list, but it is an object",
            ]
        );
    }

    /// As browsers and most languages write it.
    pub fn as_base64(bytes: &[u8]) -> String {
        const LETTERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for part in bytes.chunks(3) {
            let bits = part.iter().fold(0u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - part.len()));
            for i in 0..4 {
                let letter = char::from(LETTERS[(bits >> (18 - 6 * i) & 63) as usize]);
                out.push(if i <= part.len() { letter } else { '=' });
            }
        }
        out
    }

    #[test]
    fn reads_images_in_the_data() {
        assert_eq!(base64("TWFu\nTWE=\r\n").as_deref(), Some(&b"ManMa"[..]));
        assert_eq!((base64("TQ==").as_deref(), base64("TQ").as_deref()), (Some(&b"M"[..]), Some(&b"M"[..])));
        assert_eq!((base64("-_+/"), base64("")), (Some(vec![0xfb, 0xff, 0xbf]), Some(vec![])));
        assert_eq!(["T", "TWF%", "TQ==TQ==", "TWFué"].map(base64), [const { None }; 4]);

        let inputs: Vec<Input> = serde_json::from_str(
            r#"[{"name":"photo","type":"image"},{"name":"items","type":"list","fields":[{"name":"picture","type":"image"}]}]"#,
        )
        .unwrap();
        let (one, other) = (as_base64(&png(ColorType::Rgb)), as_base64(&png(ColorType::Rgba)));
        let json = serde_json::json!({
            "photo": format!("data:image/png;base64,{one}"),
            "items": [{ "picture": one }, { "picture": other }, { "picture": "images/logo.png" }]
        });
        let Data { values, images } = read(&json.to_string(), &inputs).unwrap();
        let names: Vec<&str> = ["/photo", "/items/0/picture", "/items/1/picture", "/items/2/picture"]
            .map(|path| values.pointer(path).and_then(Value::as_str).unwrap())
            .into();
        assert!(names[0].starts_with("data/") && names[0] == names[1] && names[1] != names[2], "{names:?}");
        assert_eq!(names[3], "images/logo.png");
        assert_eq!(images.get(names[2]).unwrap().data, png(ColorType::Rgba));

        let broken = png(ColorType::Rgb);
        let wrong = |photo: String| problems_with(&serde_json::json!({ "photo": photo }).to_string(), &inputs);
        for (photo, message) in [
            (as_base64(&broken[..broken.len() - 20]), "bad-image | photo can't be printed. This PNG image is damaged"),
            (as_base64(&broken[..20]), "bad-image | photo can't be printed. This PNG image is damaged"),
            (
                "data:image/webp;base64,UklGRiQAAABXRUJQVlA4IBgAAAAwAQCdASo".into(),
                "wrong-type | photo must be the content of a PNG, JPEG or SVG image, but it is \"data:image/webp;base64,UklGRiQAAABXRUJQV...\"",
            ),
            (
                "images/other.png".into(),
                "wrong-type | photo must be the content of a PNG, JPEG or SVG image, but it is \"images/other.png\"",
            ),
            (
                "data/1234567890abcdef.png".into(),
                "wrong-type | photo must be the content of a PNG, JPEG or SVG image, but it is \"data/1234567890abcdef.png\"",
            ),
        ] {
            assert_eq!(wrong(photo), [format!("photo | {message}")]);
        }
    }

    #[test]
    fn reads_drawings_in_the_data() {
        let inputs: Vec<Input> = serde_json::from_str(r#"[{"name":"chart","type":"image"}]"#).unwrap();
        let svg = "<svg viewBox=\"0 0 20 10\"><text y=\"9\">Ä%41</text></svg>";
        let read = |content: &str| {
            let data = read(&serde_json::json!({ "chart": content }).to_string(), &inputs).unwrap();
            let name = data.values["chart"].as_str().unwrap().to_string();
            assert_eq!(data.images.get(&name).unwrap().size, [20.0, 10.0]);
            name
        };
        let name = read(svg);
        assert!(name.starts_with("data/") && name.ends_with(".svg"), "{name}");
        // The text itself, the file, and all addresses that browsers know.
        let address = svg.replace('%', "%25").replace('<', "%3C").replace('Ä', "%c3%84");
        for content in [
            format!("\n {svg}"),
            as_base64(svg.as_bytes()),
            format!("data:image/svg+xml;base64,{}", as_base64(svg.as_bytes())),
            format!("data:image/svg+xml,{address}"),
            format!("data:image/svg+xml;charset=utf-8,{address}"),
        ] {
            assert_eq!(read(&content), name, "{content}");
        }

        let wrong = |svg: &str| problems_with(&serde_json::json!({ "chart": svg }).to_string(), &inputs);
        let svg = |content: &str| format!("<svg viewBox=\"0 0 20 10\">{content}</svg>");
        assert_eq!(wrong(&svg("<g filter=\"blur(2px)\"><rect width=\"9\" height=\"9\"/></g>")), [""; 0]);
        assert_eq!(
            wrong(&svg("<text>a漢b字</text><foreignObject width=\"9\" height=\"9\"><p>Hi</p></foreignObject>")),
            [
                "chart | bad-image | chart can't be printed completely. It has a part in HTML, which PDFs can't have",
                "chart | missing-letter | chart contains \"字\" (U+5B57), which none of the template's fonts has",
                "chart | missing-letter | chart contains \"漢\" (U+6F22), which none of the template's fonts has",
            ]
        );
        assert_eq!(
            wrong("<html></html>"),
            ["chart | bad-image | chart can't be printed. Images have to be PNG, JPEG or SVG files"]
        );
        assert!(
            wrong("<svg")[0].starts_with("chart | bad-image | chart can't be printed. This SVG image can't be read: ")
        );
    }

    #[test]
    fn prints_values() {
        let print = |json: &str, kind: InputType, format: Option<&str>| {
            let format: Option<Format> = format.map(|format| serde_json::from_str(format).unwrap());
            Typed::read(&serde_json::from_str(json).unwrap(), kind).map(|value| value.print(format.as_ref(), "de"))
        };
        let some = |text: &str| Some(text.to_string());
        let euros = r#"{"type":"number","decimals":2,"decimalMark":",","suffix":"\t€"}"#;
        let long = r#"{"type":"date","pattern":"EEEE, d. MMMM"}"#;
        for (json, kind, format, printed) in [
            ("\"a\\r\\nb\"", InputType::Text, None, some("a\nb")),
            ("12.50", InputType::Text, None, some("12.50")),
            ("12.50", InputType::Number, None, some("12.50")),
            ("\" 012.5 \"", InputType::Number, Some(euros), some("12,50 €")),
            ("\"2026-12-24T10:00\"", InputType::Date, None, some("2026-12-24")),
            ("\"2026-12-24\"", InputType::Date, Some(long), some("Donnerstag, 24. Dezember")),
            ("true", InputType::Boolean, None, some("Yes")),
            ("\" False \"", InputType::Boolean, None, some("No")),
            ("\"false\"", InputType::Boolean, Some(r#"{"type":"boolean","yes":"ja","no":"nein"}"#), some("nein")),
            ("\" \"", InputType::Text, None, None),
            ("null", InputType::Number, Some(euros), None),
        ] {
            assert_eq!(print(json, kind, format), printed, "{json}");
        }
    }

    #[test]
    fn cleans_text() {
        assert_eq!(clean("a\r\nb\rc\u{2028}d\te\u{0}\u{7}\u{feff}"), "a\nb\nc\nd e");
    }
}
