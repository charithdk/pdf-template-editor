//! Writes a font file from outlines. The letters in a PDF often come without what other programs need to use them.

use hayro_interpret::kurbo::{BezPath, PathEl, Point, Shape};
use std::collections::BTreeMap;

/// Outlines and widths count in this many parts of the size.
pub const UNITS: f64 = 2000.0;

pub struct Glyph {
    /// In units of the font, upwards from where the letter stands.
    pub outline: BezPath,
    pub advance: u16,
}

pub struct Names {
    pub family: String,
    /// Only letters, digits and hyphens.
    pub postscript: String,
    pub is_bold: bool,
    pub is_italic: bool,
}

pub struct Font {
    pub names: Names,
    /// The first one is for letters that are missing.
    pub glyphs: Vec<Glyph>,
    pub characters: BTreeMap<char, u16>,
    /// Several letters that are drawn as one glyph.
    pub ligatures: BTreeMap<Vec<u16>, u16>,
    pub ascent: i16,
    pub descent: i16,
    pub is_mono: bool,
}

#[derive(Default)]
struct Bytes(Vec<u8>);

impl Bytes {
    fn u8(&mut self, value: u8) -> &mut Self {
        self.0.push(value);
        self
    }

    fn u16(&mut self, value: u16) -> &mut Self {
        self.0.extend(value.to_be_bytes());
        self
    }

    fn i16(&mut self, value: i16) -> &mut Self {
        self.0.extend(value.to_be_bytes());
        self
    }

    fn u32(&mut self, value: u32) -> &mut Self {
        self.0.extend(value.to_be_bytes());
        self
    }

    fn all(&mut self, values: &[u16]) -> &mut Self {
        values.iter().for_each(|value| self.0.extend(value.to_be_bytes()));
        self
    }
}

impl Font {
    /// A font without any letters.
    pub fn blank() -> Self {
        let names = Names { family: "Blank".into(), postscript: "Blank".into(), is_bold: false, is_italic: false };
        Font {
            names,
            glyphs: vec![Glyph { outline: BezPath::new(), advance: UNITS as u16 }],
            characters: BTreeMap::new(),
            ligatures: BTreeMap::new(),
            ascent: UNITS as i16,
            descent: 0,
            is_mono: false,
        }
    }

    pub fn write(&self) -> Vec<u8> {
        let mut tables: Vec<(&[u8; 4], Vec<u8>)> = vec![
            (b"CFF ", self.cff()),
            (b"OS/2", self.os2()),
            (b"cmap", self.cmap()),
            (b"head", self.head()),
            (b"hhea", self.hhea()),
            (b"hmtx", self.hmtx()),
            (b"maxp", Bytes::default().u32(0x0000_5000).u16(self.glyphs.len() as u16).0.clone()),
            (b"name", self.name()),
            (b"post", self.post()),
        ];
        if !self.ligatures.is_empty() {
            tables.insert(1, (b"GSUB", self.gsub()));
        }
        let count = tables.len() as u16;
        let power = count.ilog2() as u16;
        let mut out = Bytes(b"OTTO".to_vec());
        out.all(&[count, 16 << power, power, count * 16 - (16 << power)]);
        let mut offset = 12 + 16 * tables.len();
        let mut head = 0;
        for (tag, table) in &tables {
            if *tag == b"head" {
                head = offset;
            }
            out.0.extend(*tag);
            out.u32(checksum(table)).u32(offset as u32).u32(table.len() as u32);
            offset += table.len().next_multiple_of(4);
        }
        for (_, table) in &tables {
            out.0.extend(table);
            out.0.resize(out.0.len().next_multiple_of(4), 0);
        }
        let adjustment = 0xB1B0_AFBA_u32.wrapping_sub(checksum(&out.0));
        out.0[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
        out.0
    }

    fn bounds(&self) -> [i16; 4] {
        let all = self.glyphs.iter().filter(|glyph| !glyph.outline.elements().is_empty());
        let all = all.map(|glyph| glyph.outline.control_box()).reduce(|a, b| a.union(b)).unwrap_or_default();
        [all.x0.floor() as i16, all.y0.floor() as i16, all.x1.ceil() as i16, all.y1.ceil() as i16]
    }

    fn head(&self) -> Vec<u8> {
        let style = u16::from(self.names.is_bold) | u16::from(self.names.is_italic) << 1;
        let mut out = Bytes::default();
        // The date is always the same, so that the same letters give the same file.
        out.u32(0x0001_0000).u32(0x0001_0000).u32(0).u32(0x5F0F_3CF5).u16(0b11).u16(UNITS as u16);
        out.all(&[0, 0, 0xD6A8, 0x3280, 0, 0, 0xD6A8, 0x3280]);
        self.bounds().iter().for_each(|value| {
            out.i16(*value);
        });
        out.all(&[style, 6, 2, 0, 0]);
        out.0
    }

    fn hhea(&self) -> Vec<u8> {
        let [left, _, right, _] = self.bounds();
        let widest = self.glyphs.iter().map(|glyph| glyph.advance).max().unwrap_or(0);
        let mut out = Bytes::default();
        out.u32(0x0001_0000).i16(self.ascent).i16(self.descent).i16(0).u16(widest);
        out.i16(left).i16(0).i16(right).i16(1).i16(0).i16(0);
        out.all(&[0, 0, 0, 0, 0, self.glyphs.len() as u16]);
        out.0
    }

    fn hmtx(&self) -> Vec<u8> {
        let mut out = Bytes::default();
        for glyph in &self.glyphs {
            let left = if glyph.outline.elements().is_empty() { 0.0 } else { glyph.outline.control_box().x0 };
            out.u16(glyph.advance).i16(left.floor() as i16);
        }
        out.0
    }

    fn os2(&self) -> Vec<u8> {
        let widths = self.glyphs.iter().map(|glyph| u32::from(glyph.advance)).filter(|width| *width > 0);
        let average = widths.clone().sum::<u32>() / widths.count().max(1) as u32;
        let (first, last) = (self.characters.keys().next(), self.characters.keys().next_back());
        let index = |char: Option<&char>| char.map_or(0, |char| u16::try_from(*char as u32).unwrap_or(0xFFFF));
        let top = |char: char| {
            let glyph = self.characters.get(&char).map(|index| &self.glyphs[usize::from(*index)]);
            glyph.map_or(0, |glyph| glyph.outline.control_box().y1.round() as i16)
        };
        let (is_bold, is_italic) = (self.names.is_bold, self.names.is_italic);
        let selection = match (is_bold, is_italic) {
            (false, false) => 1 << 6,
            _ => u16::from(is_italic) | u16::from(is_bold) << 5,
        };
        let mut out = Bytes::default();
        out.u16(4).u16(average as u16).u16(if is_bold { 700 } else { 400 }).u16(5);
        // Nobody restricted this file. Fonts that must not be used for new text never get here.
        out.u16(0);
        out.all(&[1300, 1200, 0, 280, 1300, 1200, 0, 960, 100, 520, 0]);
        out.0.extend([2, 0, 0, 0, 0, if self.is_mono { 9 } else { 0 }, 0, 0, 0, 0]);
        out.u32(0).u32(0).u32(0).u32(0);
        out.0.extend(b"NONE");
        out.u16(selection).u16(index(first)).u16(index(last));
        out.i16(self.ascent).i16(self.descent).i16(0);
        out.u16(self.ascent.max(0) as u16).u16(self.descent.unsigned_abs());
        out.u32(1).u32(0);
        out.i16(top('x')).i16(top('H')).u16(0).u16(32).u16(3);
        out.0
    }

    fn post(&self) -> Vec<u8> {
        let mut out = Bytes::default();
        out.u32(0x0003_0000).u32(0).i16(-200).i16(100).u32(u32::from(self.is_mono)).u32(0).u32(0).u32(0).u32(0);
        out.0
    }

    fn name(&self) -> Vec<u8> {
        let Names { family, postscript, is_bold, is_italic } = &self.names;
        let style = match (is_bold, is_italic) {
            (false, false) => "Regular",
            (true, false) => "Bold",
            (false, true) => "Italic",
            (true, true) => "Bold Italic",
        };
        let full = format!("{family} {style}");
        let entries = [(1, family.as_str()), (2, style), (3, full.as_str()), (4, full.as_str()), (6, postscript)];
        let mut out = Bytes::default();
        out.all(&[0, entries.len() as u16, 6 + 12 * entries.len() as u16]);
        let mut text = Bytes::default();
        for (id, value) in entries {
            let start = text.0.len();
            value.encode_utf16().for_each(|unit| {
                text.u16(unit);
            });
            // For Windows, in English.
            out.all(&[3, 1, 0x409, id, (text.0.len() - start) as u16, start as u16]);
        }
        out.0.extend(text.0);
        out.0
    }

    fn cmap(&self) -> Vec<u8> {
        let mut ranges: Vec<[u32; 3]> = Vec::new();
        for (char, glyph) in &self.characters {
            let (char, glyph) = (*char as u32, u32::from(*glyph));
            match ranges.last_mut().filter(|[start, end, first]| char == *end + 1 && glyph == first + char - start) {
                Some(range) => range[1] = char,
                None => ranges.push([char, char, glyph]),
            }
        }
        let mut out = Bytes::default();
        out.all(&[0, 1, 3, 10]).u32(12);
        out.all(&[12, 0]).u32(16 + 12 * ranges.len() as u32).u32(0).u32(ranges.len() as u32);
        ranges.iter().flatten().for_each(|value| {
            out.u32(*value);
        });
        out.0
    }

    /// Says which letters are replaced by a ligature.
    fn gsub(&self) -> Vec<u8> {
        let mut out = Bytes::default();
        // One script with one feature, which has one lookup.
        out.u32(0x0001_0000).all(&[10, 30, 44]);
        out.u16(1).0.extend(b"DFLT");
        out.all(&[8, 4, 0, 0, 0xFFFF, 1, 0]);
        out.u16(1).0.extend(b"liga");
        out.all(&[8, 0, 1, 0]);
        out.all(&[1, 4, 4, 0, 1, 8]);
        // For each first letter, the longest ones have to come first.
        let mut sets: BTreeMap<u16, Vec<(&[u16], u16)>> = BTreeMap::new();
        for (letters, glyph) in &self.ligatures {
            sets.entry(letters[0]).or_default().push((&letters[1..], *glyph));
        }
        sets.values_mut().for_each(|set| set.sort_by_key(|(rest, _)| std::cmp::Reverse(rest.len())));
        let mut offset = 6 + 2 * sets.len();
        let coverage = offset;
        offset += 4 + 2 * sets.len();
        out.all(&[1, coverage as u16, sets.len() as u16]);
        let mut bodies = Bytes::default();
        for set in sets.values() {
            out.u16((offset + bodies.0.len()) as u16);
            let mut start = 2 + 2 * set.len();
            bodies.u16(set.len() as u16);
            for (rest, _) in set {
                bodies.u16(start as u16);
                start += 4 + 2 * rest.len();
            }
            for (rest, glyph) in set {
                bodies.all(&[*glyph, rest.len() as u16 + 1]).all(rest);
            }
        }
        out.all(&[1, sets.len() as u16]);
        sets.keys().for_each(|first| {
            out.u16(*first);
        });
        out.0.extend(bodies.0);
        out.0
    }

    fn cff(&self) -> Vec<u8> {
        let count = self.glyphs.len() as u16;
        let name = index(&[self.names.postscript.as_bytes().to_vec()]);
        let strings = index(&[b"Adobe".to_vec(), b"Identity".to_vec()]);
        let charstrings = index(&self.glyphs.iter().map(charstring).collect::<Vec<_>>());
        let mut charset = Bytes::default();
        if count > 1 {
            charset.u8(2).u16(1).u16(count - 2);
        } else {
            charset.u8(0);
        }
        let mut select = Bytes::default();
        select.u8(3).u16(1).u16(0).u8(0).u16(count);
        let matrix = |out: &mut Vec<u8>| {
            for value in ["0.0005", "0", "0", "0.0005", "0", "0"] {
                real(out, value);
            }
            out.extend([12, 7]);
        };
        // Offsets always take up five bytes, so the length of this doesn't depend on them.
        let top = |offsets: [usize; 4]| {
            let mut out = Vec::new();
            [391, 392, 0].iter().for_each(|value| integer(&mut out, *value));
            out.extend([12, 30]);
            matrix(&mut out);
            self.bounds().iter().for_each(|value| integer(&mut out, i32::from(*value)));
            out.push(5);
            integer(&mut out, i32::from(count));
            out.extend([12, 34]);
            let operators: [&[u8]; 4] = [&[15], &[12, 37], &[17], &[12, 36]];
            for (offset, operator) in offsets.iter().zip(operators) {
                out.push(29);
                out.extend((*offset as u32).to_be_bytes());
                out.extend(operator);
            }
            index(&[out])
        };
        let no_subroutines = index(&[]);
        let start = 4 + name.len() + top([0; 4]).len() + strings.len() + no_subroutines.len();
        let select_at = start + charset.0.len();
        let charstrings_at = select_at + select.0.len();
        let private_at = charstrings_at + charstrings.len();
        // An empty one means that every width is written down.
        let mut private = Vec::new();
        integer(&mut private, 0);
        private.push(20);
        integer(&mut private, 0);
        private.push(21);
        let mut dict = Vec::new();
        // The scale is written down once, for all letters.
        for value in ["1", "0", "0", "1", "0", "0"] {
            real(&mut dict, value);
        }
        dict.extend([12, 7]);
        integer(&mut dict, private.len() as i32);
        dict.push(29);
        dict.extend((private_at as u32).to_be_bytes());
        dict.push(18);
        let dicts_at = private_at + private.len();

        let mut out = vec![1, 0, 4, 4];
        out.extend(name);
        out.extend(top([start, select_at, charstrings_at, dicts_at]));
        out.extend(strings);
        out.extend(no_subroutines);
        out.extend(charset.0);
        out.extend(select.0);
        out.extend(charstrings);
        out.extend(private);
        out.extend(index(&[dict]));
        out
    }
}

fn checksum(table: &[u8]) -> u32 {
    table.chunks(4).fold(0, |sum: u32, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn index(entries: &[Vec<u8>]) -> Vec<u8> {
    let mut out = (entries.len() as u16).to_be_bytes().to_vec();
    if entries.is_empty() {
        return out;
    }
    out.push(4);
    let mut offset = 1_u32;
    out.extend(offset.to_be_bytes());
    for entry in entries {
        offset += entry.len() as u32;
        out.extend(offset.to_be_bytes());
    }
    entries.iter().for_each(|entry| out.extend(entry));
    out
}

/// A number, the way that both kinds of data in a font write it.
fn integer(out: &mut Vec<u8>, value: i32) {
    match value {
        -107..=107 => out.push((value + 139) as u8),
        108..=1131 => out.extend([(((value - 108) >> 8) + 247) as u8, ((value - 108) & 0xFF) as u8]),
        -1131..=-108 => out.extend([(((-value - 108) >> 8) + 251) as u8, ((-value - 108) & 0xFF) as u8]),
        _ => {
            out.push(28);
            out.extend((value.clamp(-32768, 32767) as i16).to_be_bytes());
        }
    }
}

/// A number with decimals. Two digits share a byte.
fn real(out: &mut Vec<u8>, value: &str) {
    out.push(30);
    let mut digits: Vec<u8> = value.bytes().map(|byte| if byte == b'.' { 10 } else { byte - b'0' }).collect();
    digits.push(15);
    if digits.len() % 2 == 1 {
        digits.push(15);
    }
    out.extend(digits.chunks(2).map(|pair| pair[0] << 4 | pair[1]));
}

fn charstring(glyph: &Glyph) -> Vec<u8> {
    let mut out = Vec::new();
    let mut width = Some(i32::from(glyph.advance));
    let mut last = (0, 0);
    let grid = |point: Point| (point.x.round() as i32, point.y.round() as i32);
    // Everything counts from the point before.
    let mut step = |out: &mut Vec<u8>, point: Point| {
        let (x, y) = grid(point);
        integer(out, x - last.0);
        integer(out, y - last.1);
        last = (x, y);
    };
    let mut from = Point::ZERO;
    for element in glyph.outline.elements() {
        match *element {
            PathEl::MoveTo(point) => {
                if let Some(width) = width.take() {
                    integer(&mut out, width);
                }
                step(&mut out, point);
                out.push(21);
                from = point;
            }
            PathEl::LineTo(point) => {
                step(&mut out, point);
                out.push(5);
                from = point;
            }
            PathEl::QuadTo(control, point) => {
                let near = |end: Point| end + (control - end) * (2.0 / 3.0);
                [near(from), near(point), point].into_iter().for_each(|point| step(&mut out, point));
                out.push(8);
                from = point;
            }
            PathEl::CurveTo(a, b, point) => {
                [a, b, point].into_iter().for_each(|point| step(&mut out, point));
                out.push(8);
                from = point;
            }
            // Outlines are always closed.
            PathEl::ClosePath => {}
        }
    }
    if let Some(width) = width {
        integer(&mut out, width);
    }
    out.push(14);
    out
}

/// Makes letters bolder by moving their outlines outwards.
pub fn embolden(outline: &BezPath, distance: f64) -> BezPath {
    // Holes go around the other way, so the same step makes them smaller.
    let sign = if outline.area() > 0.0 { 1.0 } else { -1.0 };
    let mut out = BezPath::new();
    let mut contour: Vec<PathEl> = Vec::new();
    let mut flush = |contour: &mut Vec<PathEl>| {
        let points: Vec<Point> = contour.iter().flat_map(points_of).collect();
        let moved = outwards(&points, sign * distance);
        let mut next = moved.into_iter();
        let mut take = || next.next().unwrap_or_default();
        for element in contour.drain(..) {
            out.push(match element {
                PathEl::MoveTo(_) => PathEl::MoveTo(take()),
                PathEl::LineTo(_) => PathEl::LineTo(take()),
                PathEl::QuadTo(..) => PathEl::QuadTo(take(), take()),
                PathEl::CurveTo(..) => PathEl::CurveTo(take(), take(), take()),
                PathEl::ClosePath => PathEl::ClosePath,
            });
        }
    };
    for element in outline.elements() {
        if matches!(element, PathEl::MoveTo(_)) {
            flush(&mut contour);
        }
        contour.push(*element);
    }
    flush(&mut contour);
    out
}

fn points_of(element: &PathEl) -> Vec<Point> {
    match *element {
        PathEl::MoveTo(a) | PathEl::LineTo(a) => vec![a],
        PathEl::QuadTo(a, b) => vec![a, b],
        PathEl::CurveTo(a, b, c) => vec![a, b, c],
        PathEl::ClosePath => Vec::new(),
    }
}

fn outwards(points: &[Point], distance: f64) -> Vec<Point> {
    let count = points.len();
    let direction = |from: usize, step: usize| {
        // Points can lie on top of each other.
        (1..count).map(|i| points[(from + i * step) % count] - points[from]).find(|vector| vector.hypot() > 0.01)
    };
    let move_point = |i: usize| {
        let (Some(out), Some(back)) = (direction(i, 1), direction(i, count - 1)) else { return points[i] };
        let (out, back) = (out.normalize(), -back.normalize());
        let turn = 1.0 + out.dot(back);
        if turn < 0.07 {
            return points[i];
        }
        // To the right of both directions, further out where the outline has a corner.
        let side = out + back;
        points[i] + hayro_interpret::kurbo::Vec2::new(side.y, -side.x) * (distance / turn.max(0.5))
    };
    (0..count).map(move_point).collect()
}
