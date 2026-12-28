//! Shows what is in form fields that have no picture of it in the file. Many programs that fill in forms leave drawing
//! the values to the program that opens them.

use crate::document::Document;
use crate::pen::{as_name, as_number};
use crate::resources::Value;
use crate::strings::text_of;
use crate::write::{push, push_number, push_points, push_string};
use hayro_font::CharCode;
use hayro_interpret::hayro_syntax::content::UntypedIter;
use hayro_interpret::hayro_syntax::object::{Array, Dict, Object};
use hayro_interpret::kurbo::{Affine, Rect};

/// Fields can belong to others. In damaged files, that can go round in circles.
const MOST_GROUPS: usize = 32;
/// How high letters go and how low, for fonts that don't say it. Together that's the height of a line.
const USUAL_HEIGHT: [f64; 2] = [0.945, -0.224];
/// The sizes that text can get if it should fit its field.
const SIZES: [f64; 2] = [4.0, 144.0];
/// The size of text that should fit a field with several lines.
const SIZE_IN_LINES: f64 = 12.0;

/// What a field looks like.
pub struct Look {
    /// From the space that it's drawn in to the page.
    pub matrix: Affine,
    /// Instructions for its background and the lines around it.
    pub frame: Vec<u8>,
    /// Instructions for the colour of the text.
    pub color: Vec<u8>,
    /// Its font in the list of the form, if it's there.
    pub font: Option<Value>,
    /// 0 if the text should fit the field.
    size: f64,
    /// Where the text can be.
    room: Rect,
    /// 0 is left, 1 is in the middle and 2 is right.
    align: i64,
    pub text: Text,
}

pub enum Text {
    Line(String),
    Lines(String),
    /// One letter in each of so many boxes.
    Boxes(String, usize),
    /// What someone can choose, and whether it's chosen.
    List(Vec<(String, bool)>),
}

/// How a font writes a letter: its code and its width in thousandths of an em.
pub type Written = (CharCode, f64);

/// The look of a field, unless the file has a picture of it that shows what is in it.
pub fn look(document: &Document, field: &Dict<'static>, has_picture: bool) -> Option<Look> {
    let form = document.catalog().get::<Dict>(b"AcroForm")?;
    // Forms say that the pictures don't show the values yet.
    if has_picture && !form.get::<bool>(b"NeedAppearances").unwrap_or(false) {
        return None;
    }
    let text = text_in(field)?;
    if has_picture && text.is_empty() {
        return None;
    }
    let [x0, y0, x1, y1] = field.get::<[f64; 4]>(b"Rect")?;
    let place = Rect::from_points((x0, y0), (x1, y1));
    let settings = field.get::<Dict>(b"MK").unwrap_or_default();
    let (width, height) = (place.width(), place.height());
    let (matrix, [width, height]) = match settings.get::<i64>(b"R").unwrap_or(0).rem_euclid(360) {
        90 => (Affine::new([0.0, 1.0, -1.0, 0.0, width, 0.0]), [height, width]),
        180 => (Affine::new([-1.0, 0.0, 0.0, -1.0, width, height]), [width, height]),
        270 => (Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, height]), [height, width]),
        _ => (Affine::IDENTITY, [width, height]),
    };
    let whole = Rect::new(0.0, 0.0, width, height);
    let (frame, border) = frame(field, &settings, whole);

    let style = setting(field, b"DA").or_else(|| form.get::<Object>(b"DA"));
    let style = match &style {
        Some(Object::String(style)) => style.as_bytes().to_vec(),
        _ => Vec::new(),
    };
    let mut look = Look {
        matrix: Affine::translate((place.x0, place.y0)) * matrix,
        frame,
        color: Vec::new(),
        font: None,
        size: 0.0,
        room: whole.inset(-border),
        align: setting(field, b"Q").and_then(|align| as_number(&align)).unwrap_or(0.0) as i64,
        text,
    };
    let fonts = form.get::<Dict>(b"DR").and_then(|resources| resources.get::<Dict>(b"Font")).unwrap_or_default();
    let mut instructions = UntypedIter::new(Vec::leak(style));
    while let Some(instruction) = instructions.next() {
        let operands: Vec<&Object<'static>> = instruction.operands().collect();
        match (&instruction.operator[..], &operands[..]) {
            (b"Tf", [.., font, size]) => {
                look.font = as_name(font).and_then(|name| fonts.get_raw::<Object>(name)).map(Into::into);
                look.size = as_number(size).unwrap_or(0.0).abs();
            }
            (b"g" | b"rg" | b"k", numbers) => {
                look.color.clear();
                push_color(
                    &mut look.color,
                    &numbers.iter().filter_map(|one| as_number(one)).collect::<Vec<_>>(),
                    false,
                );
            }
            _ => {}
        }
    }
    Some(look)
}

/// A setting of a field, or of one that it belongs to.
fn setting(field: &Dict<'static>, key: &[u8]) -> Option<Object<'static>> {
    let mut field = Some(field.clone());
    for _ in 0..MOST_GROUPS {
        let dict = field?;
        if let Some(value) = dict.get::<Object>(key) {
            return Some(value);
        }
        field = dict.get::<Dict>(b"Parent");
    }
    None
}

/// The text in a field, or nothing for signatures.
fn text_in(field: &Dict<'static>) -> Option<Text> {
    let kind = setting(field, b"FT")?;
    let flags = setting(field, b"Ff").and_then(|flags| as_number(&flags)).unwrap_or(0.0) as u32;
    let has = |bit: u32| flags & (1 << (bit - 1)) != 0;
    let values: Vec<String> = match setting(field, b"V") {
        Some(Object::Array(values)) => values.iter::<Object>().filter_map(|value| text(&value)).collect(),
        Some(value) => text(&value).into_iter().collect(),
        None => Vec::new(),
    };
    let first = || values.first().cloned().unwrap_or_default();
    match &as_name(&kind)?[..] {
        b"Tx" => {
            let value = if has(14) { "*".repeat(first().chars().count()) } else { first() };
            let boxes = setting(field, b"MaxLen").and_then(|count| as_number(&count)).unwrap_or(0.0) as usize;
            Some(match () {
                () if has(13) => Text::Lines(value),
                () if has(25) && boxes > 0 => Text::Boxes(value, boxes),
                () => Text::Line(value),
            })
        }
        b"Ch" => {
            // What each choice is called in the file, and what someone sees.
            let choices = match setting(field, b"Opt") {
                Some(Object::Array(choices)) => choices.iter::<Object>().filter_map(|choice| names(&choice)).collect(),
                _ => Vec::new(),
            };
            if has(18) {
                let value = first();
                let choice = choices.into_iter().find(|(name, _)| *name == value);
                return Some(Text::Line(choice.map_or(value, |(_, shown)| shown)));
            }
            let top = setting(field, b"TI").and_then(|top| as_number(&top)).unwrap_or(0.0) as usize;
            let choices = choices.into_iter().skip(top);
            Some(Text::List(choices.map(|(name, shown)| (shown, values.contains(&name))).collect()))
        }
        // Boxes to tick often have no picture for when they are empty.
        b"Btn" => Some(Text::Line(String::new())),
        _ => None,
    }
}

fn text(value: &Object<'static>) -> Option<String> {
    let text = match value {
        Object::String(text) => text_of(text.as_bytes()),
        Object::Stream(text) => text_of(&text.decoded_data().ok()?),
        _ => return None,
    };
    Some(text.replace("\r\n", "\n").replace('\r', "\n"))
}

fn names(choice: &Object<'static>) -> Option<(String, String)> {
    match choice {
        Object::Array(both) => {
            let both: Vec<String> = both.iter::<Object>().filter_map(|name| text(&name)).collect();
            Some((both.first()?.clone(), both.last()?.clone()))
        }
        _ => text(choice).map(|name| (name.clone(), name)),
    }
}

fn push_color(out: &mut Vec<u8>, color: &[f64], is_line: bool) {
    let operator = match (color.len(), is_line) {
        (1, false) => "g",
        (1, true) => "G",
        (3, false) => "rg",
        (3, true) => "RG",
        (4, false) => "k",
        (4, true) => "K",
        _ => return,
    };
    for part in color {
        push_number(out, *part);
        out.push(b' ');
    }
    out.extend_from_slice(operator.as_bytes());
}

fn push_box(out: &mut Vec<u8>, place: Rect) {
    for value in [place.x0, place.y0, place.width(), place.height()] {
        push_points(out, value);
        out.push(b' ');
    }
    out.extend_from_slice(b"re ");
}

/// Draws the background of a field and the lines around it, and says how much room those need.
fn frame(field: &Dict<'static>, settings: &Dict<'static>, whole: Rect) -> (Vec<u8>, f64) {
    let color = |key: &[u8], is_line: bool| {
        let mut out = Vec::new();
        push_color(
            &mut out,
            &settings.get::<Array>(key).unwrap_or_default().iter::<f64>().collect::<Vec<_>>(),
            is_line,
        );
        out
    };
    let style = field.get::<Dict>(b"BS").unwrap_or_default();
    let width = style.get::<f64>(b"W").unwrap_or(1.0).clamp(0.0, whole.width().min(whole.height()) / 2.0);
    let kind = style.get::<Object>(b"S").and_then(|kind| as_name(&kind).and_then(|kind| kind.first().copied()));
    let mut out = b"q ".to_vec();
    let background = color(b"BG", false);
    if !background.is_empty() {
        out.extend_from_slice(&background);
        out.push(b' ');
        push_box(&mut out, whole);
        out.extend_from_slice(b"f ");
    }
    let line = color(b"BC", true);
    if !line.is_empty() && width > 0.0 {
        out.extend_from_slice(&line);
        out.push(b' ');
        push_points(&mut out, width);
        out.extend_from_slice(b" w ");
        if kind == Some(b'D') {
            let dash: Vec<f64> = style.get::<Array>(b"D").unwrap_or_default().iter::<f64>().collect();
            out.push(b'[');
            for part in if dash.is_empty() { &[3.0][..] } else { &dash } {
                push_points(&mut out, part.max(0.0));
                out.push(b' ');
            }
            out.extend_from_slice(b"] 0 d ");
        }
        if kind == Some(b'U') {
            push(&mut out, format_args!("0 {0} m {1} {0} l S ", width / 2.0, whole.width()));
        } else {
            push_box(&mut out, whole.inset(-width / 2.0));
            out.extend_from_slice(b"S ");
        }
    }
    out.push(b'Q');
    // Lines that look raised or sunken are twice as wide.
    (out, if matches!(kind, Some(b'B' | b'I')) { 2.0 * width } else { width })
}

impl Text {
    pub fn is_empty(&self) -> bool {
        match self {
            Text::Line(text) | Text::Lines(text) | Text::Boxes(text, _) => text.is_empty(),
            Text::List(choices) => choices.is_empty(),
        }
    }
}

impl Look {
    /// The letters that a font needs.
    pub fn letters(&self) -> Vec<char> {
        let mut letters: Vec<char> = match &self.text {
            Text::Line(text) | Text::Lines(text) | Text::Boxes(text, _) => text.chars().collect(),
            Text::List(choices) => choices.iter().flat_map(|(text, _)| text.chars()).collect(),
        };
        letters.retain(|letter| !letter.is_control());
        letters.sort_unstable();
        letters.dedup();
        letters
    }

    /// The size and the instructions for the text, in a font that is already set.
    pub fn write(&self, font: &Dict<'static>, find: &dyn Fn(char) -> Option<Written>) -> (f64, Vec<u8>) {
        let [up, down] = height_of(font);
        let width = |text: &str| text.chars().filter_map(find).map(|(_, width)| width / 1000.0).sum::<f64>();
        let room = self.room;
        let size = if self.size > 0.0 { self.size } else { self.fitting(up - down, &width) };
        let height = (up - down) * size;

        let mut out = b"q ".to_vec();
        push_box(&mut out, room);
        out.extend_from_slice(b"W n ");
        let write = |out: &mut Vec<u8>, text: &str, x: f64, y: f64| {
            out.extend_from_slice(b"BT 1 0 0 1 ");
            push_points(out, x);
            out.push(b' ');
            push_points(out, y);
            out.extend_from_slice(b" Tm ");
            let codes = text.chars().filter_map(find).map(|(code, _)| code);
            let codes = codes.flat_map(|code| code.value.to_be_bytes().into_iter().skip(4 - usize::from(code.len)));
            push_string(out, &codes.collect::<Vec<u8>>());
            out.extend_from_slice(b" Tj ET ");
        };
        let start = |text: &str| match self.align {
            1 => room.x0.midpoint(room.x1 - width(text) * size),
            2 => room.x1 - width(text) * size,
            _ => room.x0,
        };
        let middle = room.y0.midpoint(room.y1) + height / 2.0 - up * size;
        let line = |i: usize| room.y1 - up * size - i as f64 * height;
        match &self.text {
            Text::Line(text) => write(&mut out, text, start(text), middle),
            Text::Lines(text) => {
                for (i, text) in wrap(text, room.width() / size, &width).iter().enumerate() {
                    write(&mut out, text, start(text), line(i));
                }
            }
            Text::Boxes(text, count) => {
                let one = room.width() / *count as f64;
                for (i, letter) in text.chars().take(*count).enumerate() {
                    let letter = letter.to_string();
                    let x = room.x0 + (i as f64 + 0.5) * one - width(&letter) * size / 2.0;
                    write(&mut out, &letter, x, middle);
                }
            }
            Text::List(choices) => {
                for (i, (choice, is_chosen)) in choices.iter().enumerate() {
                    let top = room.y1 - i as f64 * height;
                    if top <= room.y0 {
                        break;
                    }
                    if *is_chosen {
                        // White on blue, like in other programs.
                        out.extend_from_slice(b"q 0 0.2 0.443 rg ");
                        push_box(&mut out, Rect::new(room.x0, top - height, room.x1, top));
                        out.extend_from_slice(b"f 1 g ");
                        write(&mut out, choice, room.x0, line(i));
                        out.extend_from_slice(b"Q ");
                    } else {
                        write(&mut out, choice, room.x0, line(i));
                    }
                }
            }
        }
        out.push(b'Q');
        (size, out)
    }

    /// The largest size that lets the text fit the field.
    fn fitting(&self, height: f64, width: &dyn Fn(&str) -> f64) -> f64 {
        let room = self.room;
        let size = match &self.text {
            Text::Line(text) => (room.height() / height).min(room.width() / width(text).max(0.01)),
            Text::Boxes(_, count) => (room.height() / height).min(room.width() / *count as f64),
            Text::Lines(text) => {
                let mut size = SIZE_IN_LINES;
                while size > SIZES[0]
                    && wrap(text, room.width() / size, width).len() as f64 * height * size > room.height()
                {
                    size -= 0.5;
                }
                size
            }
            Text::List(_) => SIZE_IN_LINES,
        };
        size.clamp(SIZES[0], SIZES[1])
    }
}

/// How high the letters of a font go and how low.
fn height_of(font: &Dict<'static>) -> [f64; 2] {
    let inner = font.get::<Array>(b"DescendantFonts").and_then(|fonts| fonts.iter::<Dict>().next());
    let about = inner.as_ref().unwrap_or(font).get::<Dict>(b"FontDescriptor").unwrap_or_default();
    let [up, down] = [&b"Ascent"[..], b"Descent"].map(|key| about.get::<f64>(key).unwrap_or(0.0) / 1000.0);
    // Some files forget the minus.
    let down = -down.abs();
    if (0.3..2.0).contains(&(up - down)) { [up, down] } else { USUAL_HEIGHT }
}

/// Breaks text into lines. The room is in the same unit as the width.
fn wrap(text: &str, room: f64, width: &dyn Fn(&str) -> f64) -> Vec<String> {
    let mut lines = Vec::new();
    for paragraph in text.split('\n') {
        let mut line = String::new();
        for word in paragraph.split_inclusive(' ') {
            if !line.is_empty() && width(&line) + width(word.trim_end()) > room {
                lines.push(std::mem::take(&mut line));
            }
            line.push_str(word);
        }
        lines.push(line);
    }
    lines
}
