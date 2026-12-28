//! Makes one glyph out of several, such as a letter and its vowel mark. So all that belongs to a letter is one character
//! in the PDF. Programs that copy, search or read out the text can't put it together again otherwise.

use skrifa::GlyphId;
use skrifa::raw::ps::cff::CffFontRef;
use skrifa::raw::ps::charstring::CommandSink;
use skrifa::raw::tables::glyf::{Glyf, Glyph};
use skrifa::raw::tables::loca::Loca;
use skrifa::raw::types::{Fixed, Tag};
use skrifa::raw::{FontRef, TableProvider};

/// Several glyphs as one. All sizes are in the units of the font.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Group {
    pub parts: Vec<Part>,
    pub advance: u16,
}

/// A glyph, and how far it is to the right and above of where it usually is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Part {
    pub glyph: u16,
    pub x: i16,
    pub y: i16,
}

/// The left, bottom, right and top edge of what is drawn.
type Bounds = [f32; 4];

fn extend(bounds: &mut Bounds, [left, bottom, right, top]: Bounds) {
    *bounds = [bounds[0].min(left), bounds[1].min(bottom), bounds[2].max(right), bounds[3].max(top)];
}

/// Adds glyphs at the end of a TrueType font, and extends the bounds of what is drawn. Gives `None` if that isn't
/// necessary.
pub fn add_to_truetype(data: &[u8], groups: &[Group], bounds: &mut Bounds) -> Option<Vec<u8>> {
    if groups.is_empty() {
        return None;
    }
    let font = FontRef::new(data).ok()?;
    let (glyf, loca, hmtx) = (font.glyf().ok()?, font.loca(None).ok()?, font.hmtx().ok()?);
    let count = u32::from(font.maxp().ok()?.num_glyphs());
    let table = |name: &[u8; 4]| font.table_data(Tag::new(name)).map(|table| table.as_bytes().to_vec());
    let mut outlines = table(b"glyf")?;
    let mut places = (0..=count as usize).map(|index| loca.get_raw(index)).collect::<Option<Vec<u32>>>()?;
    let metrics = |glyph| Some((hmtx.advance(glyph)?, hmtx.side_bearing(glyph)?));
    let mut metrics = (0..count).map(|glyph| metrics(GlyphId::new(glyph))).collect::<Option<Vec<(u16, i16)>>>()?;
    let mut most = Extent::default();

    for group in groups {
        let mut edges: Option<[i32; 4]> = None;
        let mut parts: Vec<(Part, Glyph)> = Vec::with_capacity(group.parts.len());
        for part in &group.parts {
            parts.extend(loca.get_glyf(part.glyph.into(), &glyf).ok()?.map(|glyph| (*part, glyph)));
        }
        let mut whole = Extent { parts: parts.len() as u16, ..Extent::default() };
        let mut entry = Vec::with_capacity(8 * parts.len());
        for (index, (part, glyph)) in parts.iter().enumerate() {
            // On its own, a glyph is moved until it starts where the list of widths says. As a part, it isn't.
            let [left, bottom, right, top] =
                [glyph.x_min(), glyph.y_min(), glyph.x_max(), glyph.y_max()].map(i32::from);
            let x = i32::from(part.x) + i32::from(metrics[usize::from(part.glyph)].1) - left;
            let y = i32::from(part.y);
            let own = [x + left, y + bottom, x + right, y + top];
            let all = edges.get_or_insert(own);
            *all = [all[0].min(own[0]), all[1].min(own[1]), all[2].max(own[2]), all[3].max(own[3])];
            whole.add(Extent::of(glyph, &loca, &glyf, 0)?);
            const WORDS_ARE_DISTANCES: u16 = 0x0003;
            const MORE_PARTS: u16 = 0x0020;
            let is_last = index + 1 == parts.len();
            for word in [WORDS_ARE_DISTANCES | if is_last { 0 } else { MORE_PARTS }, part.glyph] {
                entry.extend(word.to_be_bytes());
            }
            [x, y].iter().for_each(|distance| entry.extend(to_word(*distance).to_be_bytes()));
        }
        let mut start = 0;
        if let Some(edges) = edges {
            extend(bounds, edges.map(|edge| edge as f32));
            let edges = edges.map(to_word);
            start = edges[0];
            const HAS_PARTS: i16 = -1;
            outlines.extend(HAS_PARTS.to_be_bytes());
            edges.iter().for_each(|edge| outlines.extend(edge.to_be_bytes()));
            outlines.extend(entry);
            outlines.resize(outlines.len().next_multiple_of(4), 0);
            most.widen(whole);
        }
        places.push(outlines.len() as u32);
        metrics.push((group.advance, start));
    }

    let count = metrics.len() as u16;
    let (mut head, mut hhea, mut maxp) = (table(b"head")?, table(b"hhea")?, table(b"maxp")?);
    let put = |table: &mut Vec<u8>, at: usize, value: u16| {
        if let Some(bytes) = table.get_mut(at..at + 2) {
            bytes.copy_from_slice(&value.to_be_bytes());
        }
    };
    const LONG_PLACES: usize = 50;
    put(&mut head, LONG_PLACES, 1);
    const WIDTHS: usize = 34;
    put(&mut hhea, WIDTHS, count);
    const GLYPHS: usize = 4;
    put(&mut maxp, GLYPHS, count);
    for (at, value) in [(10, most.points), (12, most.contours), (28, most.parts), (30, most.depth)] {
        let known = maxp.get(at..at + 2).map_or(0, |bytes| u16::from_be_bytes([bytes[0], bytes[1]]));
        put(&mut maxp, at, known.max(value));
    }
    let hmtx = metrics.iter().flat_map(|(advance, start)| [advance.to_be_bytes(), start.to_be_bytes()].concat());
    let changed = [
        (*b"glyf", outlines),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx.collect()),
        (*b"loca", places.iter().flat_map(|place| place.to_be_bytes()).collect()),
        (*b"maxp", maxp),
    ];
    let tables = font.table_directory().table_records().iter().map(|record| {
        let name = record.tag().to_be_bytes();
        let table = changed.iter().find(|(changed, _)| *changed == name).map(|(_, table)| table.clone());
        Some((name, table.or_else(|| font.table_data(record.tag()).map(|table| table.as_bytes().to_vec()))?))
    });
    Some(font_file(tables.collect::<Option<Vec<_>>>()?))
}

/// Adds the table that says which glyph shows which letter.
pub fn with_letters(data: &[u8], letters: &[(char, u16)]) -> Option<Vec<u8>> {
    let mut letters: Vec<(u16, u16)> = letters
        .iter()
        .map(|(letter, glyph)| Some((u16::try_from(*letter as u32).ok()?, *glyph)))
        .collect::<Option<_>>()?;
    letters.sort();
    letters.dedup_by_key(|(letter, _)| *letter);
    // Letters next to each other whose glyphs are, too: the first and the last one, and how far away the glyphs are.
    let mut runs: Vec<[u16; 3]> = Vec::new();
    for (letter, glyph) in letters {
        let distance = glyph.wrapping_sub(letter);
        match runs.last_mut() {
            Some([_, last, known]) if *last + 1 == letter && *known == distance => *last = letter,
            _ => runs.push([letter, letter, distance]),
        }
    }
    runs.push([u16::MAX, u16::MAX, 1]);
    let count = runs.len() as u16;
    let half = 1 << count.ilog2();
    let (format, length, language) = (4, 16 + 8 * count, 0);
    let mut words = vec![format, length, language, 2 * count, 2 * half, half.ilog2() as u16, 2 * (count - half)];
    words.extend(runs.iter().map(|run| run[1]));
    words.push(0);
    words.extend(runs.iter().map(|run| run[0]));
    words.extend(runs.iter().map(|run| run[2]));
    words.resize(words.len() + runs.len(), 0);
    let (version, tables, windows, unicode) = (0u16, 1u16, 3u16, 1u16);
    let start = [version, tables, windows, unicode, 0, 12];
    let table = start.iter().chain(&words).flat_map(|word| word.to_be_bytes()).collect();

    let font = FontRef::new(data).ok()?;
    let others = font
        .table_directory()
        .table_records()
        .iter()
        .map(|record| Some((record.tag().to_be_bytes(), font.table_data(record.tag())?.as_bytes().to_vec())));
    let mut tables = others.chain([Some((*b"cmap", table))]).collect::<Option<Vec<([u8; 4], Vec<u8>)>>>()?;
    tables.sort_by_key(|(name, _)| *name);
    Some(font_file(tables))
}

fn to_word(value: i32) -> i16 {
    value.clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16
}

/// How large a glyph is. Fonts say in advance what the largest one needs.
#[derive(Debug, Default, Clone, Copy)]
struct Extent {
    points: u16,
    contours: u16,
    parts: u16,
    /// How many levels of glyphs in glyphs there are.
    depth: u16,
}

impl Extent {
    fn of(glyph: &Glyph, loca: &Loca, glyf: &Glyf, level: usize) -> Option<Extent> {
        let mut extent = Extent::default();
        match glyph {
            Glyph::Simple(simple) => {
                extent.points = simple.num_points() as u16;
                extent.contours = simple.number_of_contours().max(0) as u16;
            }
            Glyph::Composite(composite) => {
                const DEEPEST: usize = 8;
                for part in composite.components().take_while(|_| level < DEEPEST) {
                    if let Some(glyph) = loca.get_glyf(part.glyph, glyf).ok()? {
                        extent.add(Extent::of(&glyph, loca, glyf, level + 1)?);
                    }
                }
            }
        }
        Some(extent)
    }

    fn add(&mut self, part: Extent) {
        self.points = self.points.saturating_add(part.points);
        self.contours = self.contours.saturating_add(part.contours);
        self.depth = self.depth.max(part.depth + 1);
    }

    fn widen(&mut self, other: Extent) {
        *self = Extent {
            points: self.points.max(other.points),
            contours: self.contours.max(other.contours),
            parts: self.parts.max(other.parts),
            depth: self.depth.max(other.depth),
        };
    }
}

/// Puts the tables of a TrueType font together. They have to be in the order of their names.
fn font_file(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    const VERSION: u32 = 0x0001_0000;
    const RECORD: usize = 16;
    /// Where the `head` table has a number that makes the sum of the whole file right.
    const CORRECTION: usize = 8;
    let count = tables.len();
    let entries = count.checked_ilog2().unwrap_or(0) as u16;
    let range = (1 << entries) * RECORD as u16;
    let mut out = VERSION.to_be_bytes().to_vec();
    for word in [count as u16, range, entries, (count * RECORD) as u16 - range] {
        out.extend(word.to_be_bytes());
    }
    let mut at = out.len() + count * RECORD;
    let mut correction = None;
    for (name, table) in &mut tables {
        if name == b"head" && table.len() >= CORRECTION + 4 {
            table[CORRECTION..CORRECTION + 4].fill(0);
            correction = Some(at + CORRECTION);
        }
        out.extend(*name);
        for number in [sum(table), at as u32, table.len() as u32] {
            out.extend(number.to_be_bytes());
        }
        at = (at + table.len()).next_multiple_of(4);
    }
    for (_, table) in tables {
        out.extend(table);
        out.resize(out.len().next_multiple_of(4), 0);
    }
    if let Some(at) = correction {
        const WHOLE: u32 = 0xB1B0_AFBA;
        let value = WHOLE.wrapping_sub(sum(&out));
        out[at..at + 4].copy_from_slice(&value.to_be_bytes());
    }
    out
}

fn sum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0, |sum: u32, chunk| {
        let mut word = [0; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// Adds glyphs to the PostScript outlines that the subsetter has written, and extends the bounds of what is drawn. Then
/// it puts the glyphs in this order, where the added ones have the numbers after those of all others. A glyph can be
/// there more than once, and glyphs that are only a part of others needn't be there.
pub fn arrange_postscript(data: &[u8], groups: &[Group], order: &[u16], bounds: &mut Bounds) -> Option<Vec<u8>> {
    let font = CffFontRef::new_cff(data, 0, None).ok()?;
    let count = font.num_glyphs();
    // Each glyph belongs to one of the font's parts, which have a usual width.
    let part_of = |glyph: u32| font.subfont_index(GlyphId::new(glyph)).map(|part| part as u8);
    let mut parts = (0..count).map(part_of).collect::<Option<Vec<u8>>>()?;
    let mut glyphs: Vec<Vec<u8>> = Vec::with_capacity(count as usize + groups.len());
    for glyph in 0..count as usize {
        glyphs.push(font.charstrings().get(glyph)?.to_vec());
    }
    for group in groups {
        let own = group.parts.first().and_then(|part| parts.get(usize::from(part.glyph)).copied()).unwrap_or(0);
        let look = font.subfont(u16::from(own), &[]).ok()?;
        let mut outline = Outline { bytes: Vec::new(), at: [Fixed::ZERO; 2], moved: [Fixed::ZERO; 2], bounds: None };
        let advance = Fixed::from_i32(group.advance.into());
        if look.default_width() != Some(advance) {
            outline.push(advance - look.nominal_width());
        }
        for part in &group.parts {
            let look = font.subfont((*parts.get(usize::from(part.glyph))?).into(), &[]).ok()?;
            outline.moved = [part.x, part.y].map(|distance| Fixed::from_i32(distance.into()));
            font.evaluate_charstring(&look, part.glyph.into(), &[], &mut outline).ok()?;
        }
        const END: u8 = 14;
        outline.bytes.push(END);
        if let Some(edges) = outline.bounds {
            extend(bounds, edges);
        }
        glyphs.push(outline.bytes);
        parts.push(own);
    }
    let glyphs = order.iter().map(|glyph| glyphs.get(usize::from(*glyph)).cloned()).collect::<Option<Vec<_>>>()?;
    let parts = order.iter().map(|glyph| parts.get(usize::from(*glyph)).copied()).collect::<Option<Vec<_>>>()?;

    // The outlines are the last thing in the file. They and two lists with an entry for each glyph are written anew.
    let start = 4 + index_length(data.get(4..)?)?;
    let top = start + index_length(data.get(start..)?)?;
    const NAMES: &[u8] = &[15];
    const OUTLINES: &[u8] = &[17];
    const PARTS: &[u8] = &[12, 37];
    let place = |operator: &[u8]| Some(top_operand(&data[start..top], operator)? + start);
    let (names, outlines, choices) = (place(NAMES)?, place(OUTLINES)?, place(PARTS)?);
    let number = |at: usize| data.get(at..at + 4).map(|bytes| u32::from_be_bytes(bytes.try_into().unwrap_or_default()));
    let mut out = data.get(..number(outlines)? as usize)?.to_vec();
    let put = |out: &mut Vec<u8>, at: usize| {
        let place = out.len() as u32;
        out[at..at + 4].copy_from_slice(&place.to_be_bytes());
    };
    put(&mut out, names);
    // One range: the glyph with number 1 is called 1, and so on.
    out.extend([2, 0, 1]);
    out.extend((glyphs.len() as u16).saturating_sub(2).to_be_bytes());
    put(&mut out, choices);
    out.push(0);
    out.extend(parts);
    put(&mut out, outlines);
    out.extend((glyphs.len() as u16).to_be_bytes());
    out.push(4);
    let mut end = 1u32;
    out.extend(end.to_be_bytes());
    for glyph in &glyphs {
        end += glyph.len() as u32;
        out.extend(end.to_be_bytes());
    }
    out.extend(glyphs.concat());
    Some(out)
}

/// How long a list is that starts here: how many entries it has, where each one ends, and the entries themselves.
fn index_length(data: &[u8]) -> Option<usize> {
    let count = usize::from(u16::from_be_bytes([*data.first()?, *data.get(1)?]));
    if count == 0 {
        return Some(2);
    }
    let size = usize::from(*data.get(2)?);
    let last = data.get(3 + count * size..3 + (count + 1) * size)?;
    Some(2 + (count + 1) * size + last.iter().fold(0, |end, byte| end << 8 | usize::from(*byte)))
}

/// Where the four bytes of the number in front of an operator are, in the list with the only entry that describes the
/// whole font. The subsetter always writes places in the file with four bytes.
fn top_operand(list: &[u8], operator: &[u8]) -> Option<usize> {
    let size = usize::from(*list.get(2)?);
    let mut at = 3 + 2 * size;
    let mut operand = None;
    while let Some(byte) = list.get(at) {
        let length = match byte {
            12 => 2,
            0..=21 => 1,
            28 => 3,
            29 => 5,
            30 => 2 + list[at + 1..].iter().take_while(|byte| *byte & 0x0F != 0x0F).count(),
            247..=254 => 2,
            _ => 1,
        };
        if *byte <= 21 {
            if list.get(at..at + length)? == operator {
                return operand;
            }
            operand = None;
        } else {
            operand = (*byte == 29).then_some(at + 1);
        }
        at += length;
    }
    None
}

/// Writes outlines as PostScript fonts have them.
struct Outline {
    bytes: Vec<u8>,
    /// Where the last line ended. Everything counts from there.
    at: [Fixed; 2],
    moved: [Fixed; 2],
    bounds: Option<Bounds>,
}

impl Outline {
    fn push(&mut self, value: Fixed) {
        let whole = value.to_i32();
        if Fixed::from_i32(whole) != value {
            self.bytes.push(255);
            self.bytes.extend(value.to_be_bytes());
            return;
        }
        match whole {
            -107..=107 => self.bytes.push((whole + 139) as u8),
            _ => {
                self.bytes.push(28);
                self.bytes.extend(to_word(whole).to_be_bytes());
            }
        }
    }

    fn draw(&mut self, points: &[[Fixed; 2]], operator: u8) {
        for point in points {
            let to = [point[0] + self.moved[0], point[1] + self.moved[1]];
            self.push(to[0] - self.at[0]);
            self.push(to[1] - self.at[1]);
            self.at = to;
            let [x, y] = to.map(Fixed::to_f32);
            extend(self.bounds.get_or_insert([x, y, x, y]), [x, y, x, y]);
        }
        self.bytes.push(operator);
    }
}

impl CommandSink for Outline {
    fn move_to(&mut self, x: Fixed, y: Fixed) {
        self.draw(&[[x, y]], 21);
    }

    fn line_to(&mut self, x: Fixed, y: Fixed) {
        self.draw(&[[x, y]], 5);
    }

    fn curve_to(&mut self, ax: Fixed, ay: Fixed, bx: Fixed, by: Fixed, x: Fixed, y: Fixed) {
        self.draw(&[[ax, ay], [bx, by], [x, y]], 8);
    }

    fn close(&mut self) {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fonts::{Fonts, tests as test_fonts};
    use skrifa::MetadataProvider;
    use skrifa::instance::{LocationRef, Size};
    use skrifa::outline::{DrawSettings, OutlinePen};
    use subsetter::GlyphRemapper;

    /// Every point of an outline, and where it's moved to.
    #[derive(Default)]
    struct Points {
        all: Vec<(char, f32, f32)>,
        moved: (f32, f32),
    }

    impl Points {
        fn push(&mut self, kind: char, points: &[(f32, f32)]) {
            self.all.extend(points.iter().map(|(x, y)| (kind, x + self.moved.0, y + self.moved.1)));
        }
    }

    impl OutlinePen for Points {
        fn move_to(&mut self, x: f32, y: f32) {
            self.push('m', &[(x, y)]);
        }

        fn line_to(&mut self, x: f32, y: f32) {
            self.push('l', &[(x, y)]);
        }

        fn quad_to(&mut self, ax: f32, ay: f32, x: f32, y: f32) {
            self.push('q', &[(ax, ay), (x, y)]);
        }

        fn curve_to(&mut self, ax: f32, ay: f32, bx: f32, by: f32, x: f32, y: f32) {
            self.push('c', &[(ax, ay), (bx, by), (x, y)]);
        }

        fn close(&mut self) {}
    }

    fn draw(font: &FontRef, parts: &[Part]) -> Vec<(char, f32, f32)> {
        let mut points = Points::default();
        for part in parts {
            points.moved = (part.x.into(), part.y.into());
            let outline = font.outline_glyphs().get(part.glyph.into()).unwrap();
            outline.draw(DrawSettings::unhinted(Size::unscaled(), LocationRef::default()), &mut points).unwrap();
        }
        points.all
    }

    /// A font with only these letters, and the numbers of their glyphs in it.
    fn subset(data: &[u8], letters: &str) -> (Vec<u8>, Vec<u16>) {
        let font = FontRef::new(data).unwrap();
        let mut glyphs = GlyphRemapper::new();
        let numbers = letters.chars().map(|c| glyphs.remap(font.charmap().map(c).unwrap().to_u32() as u16)).collect();
        (subsetter::subset(data, 0, &glyphs).unwrap(), numbers)
    }

    #[test]
    fn adds_glyphs_to_truetype_fonts() {
        // Some of these letters are made of others already.
        for (name, letters) in
            [("Tajawal-Regular", "\u{631}\u{64b}"), ("Carlito-Regular", "Éq"), ("Carlito-Regular", "ếÅ")]
        {
            let (font, glyphs) = subset(&test_fonts::file(name), letters);
            let old = FontRef::new(&font).unwrap();
            let count = old.maxp().unwrap().num_glyphs();
            let moved = |index: usize, x: i16, y: i16| Part { glyph: glyphs[index], x, y };
            let groups = [
                Group { parts: vec![moved(0, 0, 0), moved(1, 120, -35)], advance: 611 },
                Group { parts: Vec::new(), advance: 250 },
                Group { parts: vec![moved(1, -300, 7), moved(0, 1, 1), moved(1, 2, 2)], advance: 0 },
            ];
            let mut bounds = [0.0; 4];
            let data = add_to_truetype(&font, &groups, &mut bounds).unwrap();
            let new = FontRef::new(&data).unwrap();
            assert_eq!(new.maxp().unwrap().num_glyphs(), count + 3);
            let mut edges = [0.0; 4];
            for (index, group) in groups.iter().enumerate() {
                let glyph = count + index as u16;
                let own = draw(&new, &[Part { glyph, x: 0, y: 0 }]);
                assert_eq!(own, draw(&old, &group.parts), "{name} {letters}");
                assert_eq!(new.hmtx().unwrap().advance(glyph.into()), Some(group.advance));
                own.iter().for_each(|(_, x, y)| extend(&mut edges, [*x, *y, *x, *y]));
            }
            // Curves stay between their points, which can lie a bit outside.
            assert!(
                bounds.iter().zip(edges).all(|(ours, theirs)| (ours - theirs).abs() < 60.0),
                "{bounds:?} {edges:?}"
            );
            for glyph in 0..count {
                let part = [Part { glyph, x: 0, y: 0 }];
                assert_eq!(draw(&new, &part), draw(&old, &part));
                let width = |font: &FontRef| font.hmtx().unwrap().advance(glyph.into());
                assert_eq!(width(&new), width(&old));
            }
            assert_eq!(sum(&data), 0xB1B0_AFBA, "the sum of the whole file");
            assert_eq!(add_to_truetype(&font, &[], &mut bounds), None);
        }
    }

    /// Every point of a glyph in PostScript outlines, moved by some distance.
    struct Recorder(Vec<(f32, f32)>, (f32, f32));

    impl CommandSink for Recorder {
        fn move_to(&mut self, x: Fixed, y: Fixed) {
            self.0.push((x.to_f32() + self.1.0, y.to_f32() + self.1.1));
        }

        fn line_to(&mut self, x: Fixed, y: Fixed) {
            self.move_to(x, y);
        }

        fn curve_to(&mut self, ax: Fixed, ay: Fixed, bx: Fixed, by: Fixed, x: Fixed, y: Fixed) {
            [(ax, ay), (bx, by), (x, y)].iter().for_each(|(x, y)| self.move_to(*x, *y));
        }

        fn close(&mut self) {}
    }

    /// The points of a glyph, and its width.
    fn evaluate(font: &CffFontRef, part: Part) -> (Vec<(f32, f32)>, f32) {
        let own = font.subfont(font.subfont_index(GlyphId::new(part.glyph.into())).unwrap(), &[]).unwrap();
        let mut points = Recorder(Vec::new(), (part.x.into(), part.y.into()));
        let width = font.evaluate_charstring(&own, u32::from(part.glyph).into(), &[], &mut points).unwrap();
        (points.0, width.or(own.default_width()).unwrap_or_default().to_f32())
    }

    #[test]
    fn adds_glyphs_to_postscript_outlines() {
        let path = format!("{}/../parity/fonts/SourceSansPro-Regular.otf", env!("CARGO_MANIFEST_DIR"));
        let whole = std::fs::read(path).unwrap();
        Fonts::default().add(whole.clone()).unwrap();
        let (font, glyphs) = subset(&whole, "Xq\u{302}\u{303} ");
        let table = FontRef::new(&font).unwrap().table_data(Tag::new(b"CFF ")).unwrap();
        let old = CffFontRef::new_cff(table.as_bytes(), 0, None).unwrap();
        let count = old.num_glyphs();
        let moved = |index: usize, x: i16, y: i16| Part { glyph: glyphs[index], x, y };
        let mut groups = vec![
            Group { parts: vec![moved(0, 0, 0), moved(2, 300, 1200)], advance: 1611 },
            Group { parts: Vec::new(), advance: 250 },
            Group { parts: vec![moved(3, -300, 7), moved(1, -1, 1)], advance: 0 },
        ];
        // Enough of them that places in the file need more than two bytes.
        groups.extend((0..1200).map(|x| Group { parts: vec![moved(0, x, 0), moved(1, 0, x)], advance: x as u16 }));
        let mut bounds = [0.0; 4];
        let all: Vec<u16> = (0..count as u16 + groups.len() as u16).collect();
        let data = arrange_postscript(table.as_bytes(), &groups, &all, &mut bounds).unwrap();
        let new = CffFontRef::new_cff(&data, 0, None).unwrap();
        assert_eq!(new.num_glyphs(), count + groups.len() as u32);
        let mut edges = [0.0; 4];
        for (index, group) in groups.iter().enumerate() {
            let (points, width) = evaluate(&new, Part { glyph: count as u16 + index as u16, x: 0, y: 0 });
            points.iter().for_each(|(x, y)| extend(&mut edges, [*x, *y, *x, *y]));
            let parts: Vec<_> = group.parts.iter().flat_map(|part| evaluate(&old, *part).0).collect();
            assert_eq!((points, width), (parts, f32::from(group.advance)), "{index}");
        }
        assert_eq!(bounds, edges);
        for glyph in 0..count as u16 {
            let part = Part { glyph, x: 0, y: 0 };
            assert_eq!(evaluate(&new, part), evaluate(&old, part));
        }

        let order = [0, count as u16 + 2, glyphs[1], glyphs[0], glyphs[1]];
        let data = arrange_postscript(table.as_bytes(), &groups, &order, &mut bounds).unwrap();
        let ordered = CffFontRef::new_cff(&data, 0, None).unwrap();
        assert_eq!(ordered.num_glyphs(), 5);
        for (index, glyph) in order.into_iter().enumerate() {
            let at = |glyph| Part { glyph, x: 0, y: 0 };
            assert_eq!(evaluate(&ordered, at(index as u16)), evaluate(&new, at(glyph)), "{index}");
        }
        assert_eq!(arrange_postscript(table.as_bytes(), &groups, &[0, 9999], &mut bounds), None);
        assert_eq!(arrange_postscript(&table.as_bytes()[..50], &groups, &all, &mut bounds), None);
    }
}
