//! Writes down what was found on a page, in the form that templates have.

use super::drawn::Drawn;
use super::lists::{Entry, Lists};
use super::numbers::{self, Field};
use super::paragraphs::{Align, BASELINE, Paragraph, paragraphs};
use super::repeated::Repeated;
use super::tables::{Cell, Table, align_in_cell};
use super::text::{Font, Position, Segment, Token};
use super::{Named, Owner, Parts};
use crate::content::Content;
use crate::links::{Link, Target};
use hayro_interpret::kurbo::{Point, Rect};
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// How high lines are at least, as a share of the size of their letters. In lower ones, the engine takes changed letters for
/// larger ones that need more room.
const LEAST_HEIGHT: f64 = 0.85;

/// Two decimals are far more exact than any printer.
fn round(value: f64) -> f64 {
    let value = (value * 100.0).round() / 100.0;
    if value == 0.0 { 0.0 } else { value }
}

/// An object without the entries that say nothing.
fn object(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Value {
    let is_empty = |value: &Value| match value {
        Value::Null | Value::Bool(false) => true,
        Value::Array(list) => list.is_empty(),
        Value::Object(map) => map.is_empty(),
        _ => false,
    };
    let entries = entries.into_iter().filter(|(_, value)| !is_empty(value));
    Value::Object(entries.map(|(name, value)| (name.to_owned(), value)).collect::<Map<_, _>>())
}

/// A length that is left out if it's 0.
fn length(value: f64) -> Value {
    let value = round(value);
    if value == 0.0 { Value::Null } else { json!(value) }
}

struct Writer<'a> {
    parts: &'a Parts,
    content: &'a Content,
    drawn: &'a Drawn,
    repeated: &'a Repeated,
    links: &'a [Link],
    /// Which of them belong to text.
    used_links: Vec<bool>,
    name: &'a mut dyn FnMut(&Font) -> Named,
    /// All words on the page, to find out whether a hyphen at the end of a line is part of a word.
    words: HashSet<String>,
}

pub fn page(
    parts: &Parts,
    content: &Content,
    drawn: &Drawn,
    repeated: &Repeated,
    links: &[Link],
    name: &mut dyn FnMut(&Font) -> Named,
) -> Value {
    let words = parts.text.strings.iter().flat_map(|string| string.split_whitespace()).map(bare);
    let words = words.filter(|word| !word.is_empty()).collect();
    let used_links = vec![false; links.len()];
    let mut writer = Writer { parts, content, drawn, repeated, links, used_links, name, words };
    writer.page()
}

/// A word in small letters and without anything around it.
fn bare(word: &str) -> String {
    word.trim_matches(|char: char| !char.is_alphanumeric()).to_lowercase()
}

impl Writer<'_> {
    fn pieces(&self, owner: Owner) -> Vec<usize> {
        self.parts.pieces.get(&owner).cloned().unwrap_or_default()
    }

    fn page(&mut self) -> Value {
        let Repeated { size: [width, height], mut top, bottom, .. } = *self.repeated;
        // The engine counts lists in the order of the frames.
        let mut frames: Vec<(Rect, Inside)> = Vec::new();
        for frame in &self.parts.frames {
            let mut paragraphs: Vec<&Paragraph> = frame.paragraphs.iter().collect();
            paragraphs.sort_by(|a, b| self.line(a.lines[0]).y.total_cmp(&self.line(b.lines[0]).y));
            let height = round(self.height_of(&paragraphs, 0));
            let y0 = round(self.line(paragraphs[0].lines[0]).y) - BASELINE * height;
            frames.push((Rect { y0, ..frame.place }, Inside::Text(paragraphs)));
        }
        for (index, table) in self.parts.tables.iter().enumerate() {
            let (first, last) = (&table.rows[0], &table.rows[table.rows.len() - 1]);
            let place = Rect::new(table.edges[0], first.top, table.edges[table.edges.len() - 1], last.bottom);
            frames.push((place, Inside::Table(index)));
        }
        frames.sort_by(|(a, _), (b, _)| a.y0.total_cmp(&b.y0).then(a.x0.total_cmp(&b.x0)));
        let mut lists = Lists::default();
        let mut written = Vec::with_capacity(frames.len());
        for (mut place, content) in frames {
            place = Rect::new(round(place.x0), round(place.y0), round(place.x1), round(place.y1));
            let mut own = Lists::default();
            let is_repeated = self.repeated.has(place);
            let content = match content {
                Inside::Text(paragraphs) => {
                    let lists = if is_repeated { &mut own } else { &mut lists };
                    let (content, end) = self.stack(&paragraphs, place, None, lists);
                    // Whatever is below keeps its distance to this.
                    place.y1 = end;
                    content
                }
                Inside::Table(index) => {
                    lists.end();
                    vec![self.table(index, &self.parts.tables[index])]
                }
            };
            if is_repeated && place.y1 < bottom {
                top = top.max(place.y1);
            }
            written.push(object([
                ("x", json!(place.x0)),
                ("y", json!(place.y0)),
                ("width", json!(round(place.width()))),
                ("height", json!(round(place.height()))),
                ("repeat", json!(is_repeated)),
                ("content", Value::Array(content)),
            ]));
        }
        let shapes = self.parts.shapes.shapes.iter().enumerate();
        let shape = |pieces: Vec<usize>, place: Rect, is_rigid: bool, link: Option<String>| {
            object([
                ("pieces", json!(pieces)),
                ("x", json!(round(place.x0))),
                ("y", json!(round(place.y0))),
                ("width", json!(round(place.width()))),
                ("height", json!(round(place.height()))),
                ("rigid", json!(is_rigid)),
                ("repeat", json!(self.repeated.has(place))),
                ("link", json!(link)),
            ])
        };
        let mut shapes: Vec<Value> = shapes
            .map(|(index, found)| shape(self.pieces(Owner::Shape(index)), found.place, found.is_rigid, None))
            .collect();
        for (link, _) in self.links.iter().zip(&self.used_links).filter(|(_, is_used)| !**is_used) {
            let Rect { x0, y0, x1, y1 } = link.place;
            let place = Rect::new(x0, height - y1, x1, height - y0);
            shapes.extend(address(link).map(|address| shape(Vec::new(), place, true, Some(address))));
        }
        object([
            ("type", json!("pdf-page")),
            ("width", json!(round(width))),
            ("height", json!(round(height))),
            ("top", json!(round(top))),
            ("bottom", json!(round(bottom))),
            ("background", json!(self.pieces(Owner::Background))),
            ("shapes", json!(shapes)),
            ("frames", Value::Array(written)),
        ])
    }

    fn line(&self, index: usize) -> &Segment {
        &self.parts.text.segments[index]
    }

    /// The height of the lines of a paragraph. If it's just one line, it depends on what's above and below.
    fn height_of(&self, paragraphs: &[&Paragraph], index: usize) -> f64 {
        let paragraph = paragraphs[index];
        let own = self.line(paragraph.lines[0]);
        if paragraph.lines.len() > 1 {
            return paragraph.line_height.max(own.size * LEAST_HEIGHT);
        }
        let above = index.checked_sub(1).map(|above| &paragraphs[above].lines);
        let above = above.map(|lines| own.y - self.line(lines[lines.len() - 1]).y);
        let below = paragraphs.get(index + 1).map(|below| self.line(below.lines[0]).y - own.y);
        // What isn't further away is beside it.
        let distances = [above, below].into_iter().flatten().filter(|distance| *distance > 0.5 * own.size);
        distances.fold(own.size * 1.2, f64::min).max(own.size * LEAST_HEIGHT)
    }

    /// Writes paragraphs below each other, and says where they end. In a cell, the first one shouldn't start above it, and
    /// `below` is the room under the text of the last one.
    ///
    /// Adds up the rounded values like the engine, so that rounding never moves anything.
    fn stack(
        &mut self,
        paragraphs: &[&Paragraph],
        place: Rect,
        below: Option<f64>,
        lists: &mut Lists,
    ) -> (Vec<Value>, f64) {
        let mut end = place.y0;
        let mut content = Vec::with_capacity(paragraphs.len());
        for (index, paragraph) in paragraphs.iter().enumerate() {
            let first = self.line(paragraph.lines[0]);
            let last = self.line(paragraph.lines[paragraph.lines.len() - 1]);
            let (y, last_y) = (round(first.y), round(last.y));
            let mut height = self.height_of(paragraphs, index);
            if index == 0 && below.is_some() && paragraph.lines.len() == 1 {
                height = height.min((y - end) / BASELINE).max(LEAST_HEIGHT * first.size);
            }
            let height = round(height);
            let is_first = index == 0 && below.is_none();
            let before = if is_first { 0.0 } else { round(y - BASELINE * height - end) };
            end += before + height + last_y - y;
            let after = below.filter(|_| index + 1 == paragraphs.len()).map(|below| round(last.bottom() + below - end));
            let spaces = Spaces { height, before, after: after.unwrap_or(0.0) };
            content.push(self.paragraph(paragraph, place, spaces, lists));
        }
        (content, end)
    }

    fn paragraph(&mut self, paragraph: &Paragraph, place: Rect, spaces: Spaces, lists: &mut Lists) -> Value {
        let text = &self.parts.text;
        let mut runs: Vec<Run> = Vec::new();
        let mut lines = Vec::new();
        let mut length_so_far = 0;
        // The words of a label that can't be written any other way are part of the text.
        let first = &text.segments[paragraph.lines[0]];
        let label_size = paragraph.label.map_or(0, |(tokens, _)| tokens);
        let label = text.string(self.content, &first.tokens[..label_size]);
        // When the number changes, all of its line is drawn again.
        let entry = if label_size > 0 && self.can_be_drawn(first) {
            lists.entry(label.trim(), first.x0 - place.x0)
        } else {
            None
        };
        if entry.is_none() {
            lists.end();
        }
        for (i, index) in paragraph.lines.iter().enumerate() {
            let segment = &text.segments[*index];
            let tokens = &segment.tokens[if i == 0 && entry.is_some() { label_size } else { 0 }..];
            let mut words: Vec<Run> = Vec::with_capacity(tokens.len());
            for (j, token_index) in tokens.iter().enumerate() {
                let token = &text.tokens[*token_index];
                let mut string: String =
                    self.content.letters[token.letters.clone()].iter().map(|letter| &*letter.text).collect();
                string = string.replace('\u{A0}', " ").replace('\u{AD}', "-");
                for (ligature, letters) in LIGATURES {
                    if string.contains(ligature) {
                        string = string.replace(ligature, letters);
                    }
                }
                let next = tokens.get(j + 1).map(|next| &text.tokens[*next]);
                match next {
                    Some(next) if token.has_space_to(next) => string.push(' '),
                    Some(_) => {}
                    None => {
                        if let Some(next) = paragraph.lines.get(i + 1) {
                            self.end_line(&mut string, &text.strings[*next]);
                        }
                    }
                }
                words.push(Run { look: self.look(segment, token), text: string, field: None });
            }
            let mut numbers = Value::Null;
            if self.repeated.numbered.contains(index) {
                words = self.with_numbers(words);
                if words.iter().any(|run| run.field.is_some()) {
                    numbers = json!([self.repeated.number.number, self.repeated.number.count]);
                }
            }
            let from = length_so_far;
            for word in words {
                length_so_far += if word.field.is_some() { 1 } else { word.text.encode_utf16().count() };
                match runs.last_mut().filter(|last| last.look == word.look && last.field.or(word.field).is_none()) {
                    Some(run) => run.text.push_str(&word.text),
                    None => runs.push(word),
                }
            }
            let start = tokens.first().map_or(segment.x0, |token| text.tokens[*token].x0);
            let mut line = json!({
                "from": from,
                "to": length_so_far,
                "x": round(start - place.x0),
                "y": round(segment.y),
                "width": round(segment.x1 - start),
                "pieces": self.pieces(Owner::Line(*index)),
            });
            if !numbers.is_null() {
                line["numbers"] = numbers;
            }
            lines.push(line);
        }
        let content = runs.into_iter().map(|Run { mut look, text, field }| {
            match field {
                Some(Field::PageNumber) => look.insert("field".into(), json!("page-number")),
                Some(Field::PageCount) => look.insert("field".into(), json!("page-count")),
                None => look.insert("text".into(), Value::String(text)),
            };
            Value::Object(look)
        });
        let align = match paragraph.align {
            Align::Start => Value::Null,
            Align::Center => json!("center"),
            Align::End => json!("end"),
            Align::Justify => json!("justify"),
        };
        // The label stands out to the left.
        let labelled = paragraph.label.map(|_| first.x0 - paragraph.left);
        let no_noise = |value: f64| if value.abs() < 0.3 { 0.0 } else { value };
        let start = no_noise(paragraph.left - place.x0).max(0.0);
        let first_line = no_noise(labelled.unwrap_or(paragraph.first_line)).max(-start);
        let indent = object([
            ("start", length(start)),
            ("end", length((place.x1 - paragraph.right).max(0.0))),
            ("firstLine", length(first_line)),
        ]);
        let (list, label) = entry.map_or((Value::Null, None), |Entry { list, label }| (list, Some(label)));
        let (y, last) = (round(first.y), &text.segments[paragraph.lines[paragraph.lines.len() - 1]]);
        let mut original = object([
            ("y", json!(round(y - BASELINE * spaces.height))),
            ("height", json!(round(round(last.y) - y + spaces.height))),
            ("label", json!(label)),
        ]);
        original["lines"] = Value::Array(lines);
        object([
            ("type", json!("paragraph")),
            ("style", json!("pdf")),
            ("align", align),
            ("lineHeight", json!(spaces.height)),
            ("spaceBefore", length(spaces.before)),
            ("spaceAfter", length(spaces.after)),
            ("indent", indent),
            ("list", list),
            ("content", content.collect()),
            ("original", original),
        ])
    }

    /// Puts fields in the place of the page numbers in a line.
    fn with_numbers(&self, words: Vec<Run>) -> Vec<Run> {
        let line: String = words.iter().map(|word| &*word.text).collect();
        let Some(found) = numbers::find(&line, self.repeated.number) else { return words };
        let mut runs = Vec::with_capacity(words.len() + 2);
        let mut start = 0;
        for Run { look, text, .. } in words {
            let end = start + text.len();
            let mut done = 0;
            let mut add = |text: &str, field: Option<Field>| {
                if !text.is_empty() {
                    runs.push(Run { look: look.clone(), text: text.to_owned(), field });
                }
            };
            for (place, field) in found.fields.iter().filter(|(place, _)| place.start >= start && place.end <= end) {
                add(&text[done..place.start - start], None);
                add(&text[place.start - start..place.end - start], Some(*field));
                done = place.end - start;
            }
            add(&text[done..], None);
            start = end;
        }
        runs
    }

    /// Whether the editor's fonts have the letters of a line.
    fn can_be_drawn(&mut self, line: &Segment) -> bool {
        line.tokens.iter().all(|index| {
            let token = &self.parts.text.tokens[*index];
            let mut chars = self.content.letters[token.letters.clone()].iter().flat_map(|letter| letter.text.chars());
            // Latin, Greek and Cyrillic letters, and the usual signs.
            chars.all(|char| matches!(char, '\0'..'\u{530}' | '\u{1E00}'..'\u{2600}'))
                || (self.name)(&token.font).is_own
        })
    }

    /// What comes between the last word of a line and the first one of the next.
    fn end_line(&self, string: &mut String, next: &str) {
        let is_split = string.ends_with(['-', '\u{2010}']) && next.trim_start().starts_with(char::is_lowercase);
        if !is_split {
            string.push(' ');
            return;
        }
        let first = string.trim_end_matches(['-', '\u{2010}']);
        let second = next.split_whitespace().next().unwrap_or("");
        let (a, b) = (bare(first), bare(second));
        let known = |word: &str| self.words.contains(word);
        let is_compound = known(&format!("{a}-{b}")) || (known(&a) && known(&b) && !known(&format!("{a}{b}")));
        if !is_compound && !a.is_empty() {
            string.truncate(first.len());
        }
    }

    /// How a word looks.
    fn look(&mut self, segment: &Segment, token: &Token) -> Map<String, Value> {
        let Named { family, is_bold, is_italic, .. } = (self.name)(&token.font);
        let color = |[r, g, b]: [u8; 3]| json!(format!("#{r:02X}{g:02X}{b:02X}"));
        let position = segment.position(token);
        let size = if position == Position::Normal { token.size } else { segment.size };
        let height = self.repeated.size[1];
        let middle = Point::new(token.x0.midpoint(token.x1), height - (token.y - 0.3 * token.size));
        let link = self.links.iter().position(|link| link.place.contains(middle)).and_then(|index| {
            self.used_links[index] = true;
            address(&self.links[index])
        });
        let look = object([
            ("font", json!(family)),
            ("size", json!(round(size))),
            ("color", color(token.color)),
            ("bold", json!(is_bold)),
            ("italic", json!(is_italic)),
            ("underline", json!(token.marks.is_underlined)),
            ("strike", json!(token.marks.is_struck)),
            ("highlight", token.marks.highlight.map_or(Value::Null, color)),
            (
                "position",
                match position {
                    Position::Normal => Value::Null,
                    Position::Superscript => json!("superscript"),
                    Position::Subscript => json!("subscript"),
                },
            ),
            ("link", json!(link)),
        ]);
        match look {
            Value::Object(look) => look,
            _ => Map::new(),
        }
    }

    fn table(&mut self, number: usize, table: &Table) -> Value {
        let body = table.rows.iter().skip(table.header_rows);
        let filled = body.filter(|row| row.cells.iter().any(|cell| !cell.segments.is_empty()));
        let smallest = filled.map(|row| row.bottom - row.top).fold(f64::MAX, f64::min);
        let mut rows = Vec::new();
        for (index, row) in table.rows.iter().enumerate() {
            let mut cells: Vec<(&Cell, Vec<Paragraph>)> = Vec::new();
            for cell in &row.cells {
                let edges = Some(table.text_edges(cell));
                cells.push((cell, paragraphs(&self.parts.text, self.drawn, &self.lines_of(cell), edges)));
            }
            // The room below the text is that of the cell with the most text.
            let room = |cell: &Cell| {
                let last = cell.segments.iter().map(|index| self.line(*index).bottom()).fold(row.top, f64::max);
                table.rows[index + cell.rowspan - 1].bottom - last
            };
            let own = || cells.iter().filter(|(cell, paragraphs)| cell.rowspan == 1 && !paragraphs.is_empty());
            let below = own().map(|(cell, _)| room(cell)).fold(f64::MAX, f64::min);
            let above = own().map(|(_, paragraphs)| self.line(paragraphs[0].lines[0]).top() - row.top);
            let size = own().map(|(_, paragraphs)| self.line(paragraphs[0].lines[0]).size).fold(0.0, f64::max);
            let above = above.fold(f64::MAX, f64::min).max(0.4 * size);
            // Then it isn't the text that makes the row so high.
            let has_room = below == f64::MAX || below > above + 1.5;
            let rooms: Vec<f64> =
                cells.iter().map(|(cell, _)| room(cell).min(if has_room { above.min(below) } else { below })).collect();
            let cells: Vec<Value> = cells
                .into_iter()
                .zip(rooms)
                .map(|((cell, paragraphs), below)| self.cell(table, cell, paragraphs, row.top, below))
                .collect();
            let height = round(round(row.bottom) - round(row.top));
            rows.push(object([
                ("height", json!(if has_room { height } else { round(smallest).min(height) })),
                ("cells", Value::Array(cells)),
                ("original", self.place_of_rows(number, table, index, index)),
            ]));
        }
        fill_empty_cells(&mut rows);
        let columns = table.edges.windows(2).map(|pair| round(round(pair[1]) - round(pair[0])));
        let (first, last) = (&table.rows[0], &table.rows[table.rows.len() - 1]);
        let mut spans: Vec<(usize, usize)> = Vec::new();
        for owner in self.parts.pieces.keys() {
            match *owner {
                Owner::Rows(table, first, last, _) if table == number && first < last => spans.push((first, last)),
                _ => {}
            }
        }
        spans.sort_unstable();
        spans.dedup();
        let spans: Vec<Value> =
            spans.into_iter().map(|(first, last)| self.place_of_rows(number, table, first, last)).collect();
        object([
            ("type", json!("table")),
            ("columns", columns.collect()),
            ("headerRows", if table.header_rows > 0 { json!(table.header_rows) } else { Value::Null }),
            ("borders", json!("none")),
            ("cellPadding", json!({ "x": 0, "y": 0 })),
            ("rows", Value::Array(rows)),
            (
                "original",
                object([
                    ("y", json!(round(first.top))),
                    ("height", json!(round(round(last.bottom) - round(first.top)))),
                    ("spans", json!(spans)),
                ]),
            ),
        ])
    }

    /// Where some rows of a table are, and what reaches from the first to the last of them.
    fn place_of_rows(&self, number: usize, table: &Table, first: usize, last: usize) -> Value {
        let (top, bottom) = (round(table.rows[first].top), round(table.rows[last].bottom));
        object([
            ("y", json!(top)),
            ("height", json!(round(bottom - top))),
            ("shapes", json!(self.pieces(Owner::Rows(number, first, last, false)))),
            ("pictures", json!(self.pieces(Owner::Rows(number, first, last, true)))),
        ])
    }

    /// The text of a cell, from top to bottom.
    fn lines_of(&self, cell: &Cell) -> Vec<usize> {
        let mut lines = cell.segments.clone();
        lines.sort_by(|a, b| {
            self.line(*a).y.total_cmp(&self.line(*b).y).then(self.line(*a).x0.total_cmp(&self.line(*b).x0))
        });
        lines
    }

    fn cell(&mut self, table: &Table, cell: &Cell, mut paragraphs: Vec<Paragraph>, top: f64, below: f64) -> Value {
        let (left, right) = (table.edges[cell.column], table.edges[cell.column + cell.colspan]);
        for paragraph in &mut paragraphs {
            let lines = paragraph.lines.iter().map(|index| self.line(*index));
            let (x0, x1) = lines.fold((f64::MAX, f64::MIN), |(a, b), line| (a.min(line.x0), b.max(line.x1)));
            // Text can come this close to the edges of the cell, unless a word would have fit on a line then.
            let around = (x0 - left).min(right - x1).clamp(0.0, 0.5 * self.line(paragraph.lines[0]).size);
            let words = paragraph.lines.windows(2).map(|pair| {
                let (line, next) = (self.line(pair[0]), self.line(pair[1]));
                line.x1 + 0.25 * line.size + self.parts.text.first_word(next) - 0.1
            });
            let end = words.fold(right - around, f64::min);
            if paragraph.lines.len() == 1 && paragraph.label.is_none() {
                let usual = table.aligns.get(cell.column).filter(|_| cell.colspan == 1);
                paragraph.align = align_in_cell((x0, x1), (left, right), usual.copied());
            }
            match paragraph.align {
                Align::Start | Align::Justify => paragraph.right = end.max(x1),
                Align::End => (paragraph.left, paragraph.right) = (left + around, x1),
                Align::Center => {
                    let center = x0.midpoint(x1);
                    let half = (center - left).min(right - center) - around.min(4.0);
                    let half = half.max((x1 - x0) / 2.0);
                    (paragraph.left, paragraph.right) = (center - half, center + half);
                }
            }
        }
        let place = Rect::new(round(left), round(top), round(right), f64::MAX);
        let paragraphs: Vec<&Paragraph> = paragraphs.iter().collect();
        let (content, _) = self.stack(&paragraphs, place, Some(below), &mut Lists::default());
        object([
            ("colspan", if cell.colspan > 1 { json!(cell.colspan) } else { Value::Null }),
            ("rowspan", if cell.rowspan > 1 { json!(cell.rowspan) } else { Value::Null }),
            ("content", Value::Array(content)),
        ])
    }
}

/// Text that looks the same, or a page number.
struct Run {
    look: Map<String, Value>,
    text: String,
    field: Option<Field>,
}

/// The heights of the lines of a paragraph and of the space above and below it.
struct Spaces {
    height: f64,
    before: f64,
    after: f64,
}

/// What a frame holds.
enum Inside<'a> {
    Text(Vec<&'a Paragraph>),
    Table(usize),
}

/// Where a link leads, in the form that templates have. Other kinds of addresses don't work in all programs.
fn address(link: &Link) -> Option<String> {
    match &link.target {
        Target::Page(index, _) => Some(format!("#page={}", index + 1)),
        Target::Address(address) if address.to_ascii_lowercase().starts_with("www.") => {
            Some(format!("http://{address}"))
        }
        Target::Address(address) => {
            // Some are written in capital letters.
            let (kind, rest) = address.split_once(':')?;
            let address = format!("{}:{rest}", kind.to_ascii_lowercase());
            let is_known = ["https://", "http://", "mailto:", "tel:"].iter().any(|start| address.starts_with(start));
            is_known.then_some(address)
        }
    }
}

/// Lets text in an empty cell start where that of the other rows does.
fn fill_empty_cells(rows: &mut [Value]) {
    let column = |cells: &[Value], index: usize| -> u64 {
        cells[..index].iter().map(|cell| cell["colspan"].as_u64().unwrap_or(1)).sum()
    };
    let mut found: Vec<(usize, u64, Value)> = Vec::new();
    for (number, row) in rows.iter().enumerate() {
        let cells = row["cells"].as_array().map(Vec::as_slice).unwrap_or_default();
        for (index, cell) in cells.iter().enumerate() {
            if let Some(paragraph) = cell["content"].get(0).filter(|paragraph| paragraph["list"].is_null()) {
                let kept = ["type", "style", "align", "lineHeight", "spaceBefore", "indent"];
                let kept = kept.into_iter().map(|key| (key, paragraph[key].clone()));
                found.push((number, column(cells, index), object(kept)));
            }
        }
    }
    for (number, row) in rows.iter_mut().enumerate() {
        let height = row["original"]["height"].as_f64().unwrap_or(0.0);
        let Some(cells) = row["cells"].as_array_mut() else { continue };
        for index in 0..cells.len() {
            if !cells[index]["content"].is_null() {
                continue;
            }
            let own = column(cells, index);
            let near = found.iter().filter(|(_, column, _)| *column == own);
            let near = near.min_by_key(|(other, ..)| other.abs_diff(number)).map(|(.., paragraph)| paragraph.clone());
            let mut paragraph =
                near.unwrap_or_else(|| json!({ "type": "paragraph", "style": "pdf", "lineHeight": 12 }));
            // It must not make the row higher.
            let line = paragraph["lineHeight"].as_f64().unwrap_or(12.0).min(height).max(0.01);
            let space = paragraph["spaceBefore"].as_f64().unwrap_or(0.0).min(height - line);
            paragraph["lineHeight"] = json!(round(line));
            paragraph["spaceBefore"] = json!(round(space));
            cells[index]["content"] = json!([paragraph]);
        }
    }
}

const LIGATURES: [(&str, &str); 7] = [
    ("\u{FB00}", "ff"),
    ("\u{FB01}", "fi"),
    ("\u{FB02}", "fl"),
    ("\u{FB03}", "ffi"),
    ("\u{FB04}", "ffl"),
    ("\u{FB05}", "st"),
    ("\u{FB06}", "st"),
];
