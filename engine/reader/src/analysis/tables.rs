//! Tables: their columns and rows, and how text that is only lined up becomes one.

use super::drawn::{Drawn, Rule};
use super::paragraphs::Align;
use super::text::{Segment, Text};
use hayro_interpret::kurbo::Rect;
use std::ops::Range;

pub struct Table {
    /// From the top left corner of the page.
    pub place: Rect,
    /// The edges of the columns, one more than there are columns.
    pub edges: Vec<f64>,
    /// Where the text of the outer columns can start and end in the PDF.
    pub ends: (f64, f64),
    /// How the text of each column is aligned.
    pub aligns: Vec<Aligned>,
    /// Whether nothing is drawn that shows how wide it is.
    pub is_open: bool,
    pub rows: Vec<Row>,
    /// How many rows at the top are headings.
    pub header_rows: usize,
}

pub struct Row {
    pub top: f64,
    pub bottom: f64,
    /// Without the places that a cell above reaches into.
    pub cells: Vec<Cell>,
}

impl Row {
    /// Makes several rows of it, one after the other at these heights. A cell with text across such a height reaches over it.
    fn cut(&self, heights: &[f64], text: &Text) -> Vec<Row> {
        let edges: Vec<f64> = [self.top].into_iter().chain(heights.iter().copied()).chain([self.bottom]).collect();
        let mut rows: Vec<Row> =
            edges.windows(2).map(|pair| Row { top: pair[0], bottom: pair[1], cells: Vec::new() }).collect();
        for cell in &self.cells {
            let mut start = 0;
            for end in 1..edges.len() {
                if end + 1 < edges.len() && cell.crosses(edges[end], text) {
                    continue;
                }
                let is_here = |segment: &usize| {
                    let segment = &text.segments[*segment];
                    let middle = segment.top().midpoint(segment.bottom());
                    (start == 0 || middle >= edges[start]) && (end + 1 == edges.len() || middle < edges[end])
                };
                rows[start].cells.push(Cell {
                    rowspan: end - start,
                    segments: cell.segments.iter().copied().filter(is_here).collect(),
                    ..Cell::new(cell.column, cell.colspan)
                });
                start = end;
            }
        }
        rows
    }
}

pub struct Cell {
    pub column: usize,
    pub colspan: usize,
    pub rowspan: usize,
    /// What's in it. These count in `Text::segments`.
    pub segments: Vec<usize>,
}

impl Cell {
    pub fn new(column: usize, colspan: usize) -> Self {
        Cell { column, colspan, rowspan: 1, segments: Vec::new() }
    }

    /// Whether there's text in it that is partly above and partly below a height.
    fn crosses(&self, height: f64, text: &Text) -> bool {
        let segments = self.segments.iter().map(|segment| &text.segments[*segment]);
        let mut distances =
            segments.map(|segment| (height - segment.top()).min(segment.bottom() - height) / segment.size);
        distances.any(|distance| distance > 0.15)
    }
}

/// A piece of text in a table: the column it starts in, how many it covers, and its number in `Text::segments`.
#[derive(Debug, Clone, Copy)]
struct Part {
    column: usize,
    colspan: usize,
    segment: usize,
}

/// Text at the same height, in the columns of a table.
struct Line {
    y: f64,
    size: f64,
    parts: Vec<Part>,
}

impl Line {
    fn columns(&self) -> usize {
        let mut columns: Vec<usize> = self.parts.iter().map(|part| part.column).collect();
        columns.dedup();
        columns.len()
    }

    fn has(&self, column: usize) -> bool {
        self.parts.iter().any(|part| part.column == column)
    }

    fn top(&self) -> f64 {
        self.y - 0.75 * self.size
    }

    fn bottom(&self) -> f64 {
        self.y + 0.22 * self.size
    }
}

fn lines(mut parts: Vec<Part>, text: &Text) -> Vec<Line> {
    let place = |part: &Part| &text.segments[part.segment];
    parts.sort_by(|a, b| place(a).y.total_cmp(&place(b).y));
    let mut lines: Vec<Line> = Vec::new();
    for part in parts {
        let Segment { y, size, .. } = *place(&part);
        match lines.last_mut().filter(|line| y - line.y < 0.3 * line.size.min(size)) {
            Some(line) => {
                line.size = line.size.max(size);
                line.parts.push(part);
            }
            None => lines.push(Line { y, size, parts: vec![part] }),
        }
    }
    for line in &mut lines {
        line.parts.sort_by(|a, b| place(a).x0.total_cmp(&place(b).x0));
    }
    lines
}

/// How the texts of a column are aligned, and where they start, end or have their middle because of that.
#[derive(Clone, Copy)]
pub struct Aligned {
    align: Align,
    at: f64,
}

/// How a single line in a cell is aligned. Most lines are aligned like the others in their column.
pub fn align_in_cell((x0, x1): (f64, f64), (left, right): (f64, f64), usual: Option<Aligned>) -> Align {
    let (before, after) = (x0 - left, right - x1);
    let is_centered = (before - after).abs() < 1.5 && before > 6.0;
    let Some(Aligned { align, at }) = usual else {
        // Text over several columns, such as a heading or the name of a sum.
        return match () {
            () if is_centered => Align::Center,
            () if after < 0.3 * before => Align::End,
            () => Align::Start,
        };
    };
    let own = match align {
        Align::Start | Align::Justify => x0,
        Align::End => x1,
        Align::Center => x0.midpoint(x1),
    };
    match align {
        _ if (own - at).abs() < 1.5 => align,
        // Headings are often in another place than the values below them.
        _ if is_centered => Align::Center,
        Align::End | Align::Center if before < 0.3 * after => Align::Start,
        Align::Center if after < 0.3 * before => Align::End,
        _ => align,
    }
}

impl Table {
    /// The cell at a position, with its left and right edges.
    pub fn cell_at(&mut self, x: f64, y: f64) -> Option<(f64, f64, &mut Cell)> {
        let row = self.rows.iter().position(|row| y <= row.bottom)?;
        let column = self.edges[1..].iter().position(|edge| x <= *edge)?;
        let reaches = |above: usize, cell: &Cell| {
            (cell.column..cell.column + cell.colspan).contains(&column) && above + cell.rowspan > row
        };
        let above = (0..=row).rev().find(|above| self.rows[*above].cells.iter().any(|cell| reaches(*above, cell)))?;
        let cell = self.rows[above].cells.iter_mut().find(|cell| reaches(above, cell))?;
        Some((self.edges[cell.column], self.edges[cell.column + cell.colspan], cell))
    }

    /// Everything that's in it.
    pub fn segments(&self) -> impl Iterator<Item = usize> {
        self.rows.iter().flat_map(|row| row.cells.iter().flat_map(|cell| cell.segments.iter().copied()))
    }

    /// Whether this is a table and not a form, which has boxes side by side with some text in each.
    pub fn is_sensible(&self, text: &Text) -> bool {
        let filled_cells = |row: &Row| row.cells.iter().filter(|cell| !cell.segments.is_empty()).count();
        let filled: usize = self.rows.iter().map(filled_cells).sum();
        let rows = self.rows.iter().filter(|row| filled_cells(row) > 1).count();
        if rows < 2 || filled == 0 {
            return false;
        }
        let (mut lines, mut crowded) = (0, 0);
        for cell in self.rows.iter().flat_map(|row| &row.cells) {
            let mut heights: Vec<f64> = cell.segments.iter().map(|index| text.segments[*index].y).collect();
            heights.sort_by(f64::total_cmp);
            let all = heights.len();
            heights.dedup_by(|a, b| (*a - *b).abs() < 1.5);
            lines += heights.len();
            crowded += usize::from(all > heights.len() + heights.len() / 3);
        }
        let is_large = rows > 3 && self.edges.len() > 3;
        crowded * 6 <= filled && (is_large || lines as f64 / filled as f64 <= 3.0)
    }

    /// Finds out how the text of each column is aligned, which shows when several rows are compared.
    pub fn find_aligns(&mut self, text: &Text) {
        let align = |column: usize| {
            let cells = |rows: std::ops::Range<usize>| -> Vec<(f64, f64, bool)> {
                let cells = self.rows[rows].iter().flat_map(|row| &row.cells);
                let cells = cells.filter(|cell| cell.column == column && cell.colspan == 1);
                let place = |index: &usize| {
                    let line = &text.segments[*index];
                    (line.x0, line.x1, is_value(&text.strings[*index]))
                };
                cells.flat_map(|cell| cell.segments.iter().map(place)).collect()
            };
            let places = cells(self.header_rows..self.rows.len());
            let head = cells(0..self.header_rows);
            let all: Vec<_> = if places.len() < 2 { places.iter().chain(&head).copied().collect() } else { places };
            let near = |a: f64, b: f64| (a - b).abs() < 1.2;
            // How many texts share a place, and where that is.
            let common = |of: &dyn Fn(&(f64, f64, bool)) -> f64| {
                let count = |one: &(f64, f64, bool)| all.iter().filter(|other| near(of(one), of(other))).count();
                all.iter().map(|one| (count(one), of(one))).max_by_key(|(count, _)| *count).unwrap_or((0, 0.0))
            };
            let (starts, start) = common(&|(x0, ..)| *x0);
            let (ends, end) = common(&|(_, x1, _)| *x1);
            let (centers, center) = common(&|(x0, x1, _)| x0.midpoint(*x1));
            let aligned = |align: Align| {
                let at = match align {
                    Align::Start | Align::Justify => start,
                    Align::End => end,
                    Align::Center => center,
                };
                Aligned { align, at }
            };
            let values = all.iter().filter(|(.., is_value)| *is_value).count() * 2 > all.len();
            if starts == ends && ends == centers && all.len() > 1 || all.len() == 1 {
                // All texts are equally wide.
                let (x0, x1) = all.iter().fold((f64::MAX, f64::MIN), |(a, b), (x0, x1, _)| (a.min(*x0), b.max(*x1)));
                let (before, after) = (x0 - self.edges[column], self.edges[column + 1] - x1);
                return aligned(if (before - after).abs() < 1.5 && before > 6.0 {
                    Align::Center
                } else if values && column > 0 && after < before {
                    Align::End
                } else {
                    Align::Start
                });
            }
            aligned(if starts >= ends && starts >= centers {
                Align::Start
            } else if ends >= centers {
                Align::End
            } else {
                Align::Center
            })
        };
        self.aligns = (0..self.edges.len() - 1).map(align).collect();
    }

    /// The edges of a cell as its lines show them, even if there's more room now.
    pub fn text_edges(&self, cell: &Cell) -> (f64, f64) {
        let (left, right) = (self.edges[cell.column], self.edges[cell.column + cell.colspan]);
        (left.max(self.ends.0), right.min(self.ends.1))
    }

    /// Uses the free room next to a table without lines, so that there's a place for longer text.
    pub fn widen(&mut self, (left, right): (f64, f64)) {
        if !self.is_open {
            return;
        }
        if self.aligns.last().is_some_and(|last| last.align == Align::Start) {
            self.place.x1 = self.place.x1.max(right);
        }
        if self.aligns.first().is_some_and(|first| first.align == Align::End) {
            self.place.x0 = self.place.x0.min(left);
        }
        let last = self.edges.len() - 1;
        (self.edges[0], self.edges[last]) = (self.place.x0, self.place.x1);
    }

    /// Headings at the top look different, or say what the values below are.
    pub fn find_header(&mut self, text: &Text, drawn: &Drawn) {
        let is_simple = |row: &Row| row.cells.iter().all(|cell| cell.rowspan == 1);
        let Some([first, rest @ ..]) = self.rows.get(..).filter(|rows| rows.len() > 1 && is_simple(&rows[0])) else {
            return;
        };
        let segments =
            |row: &Row| -> Vec<usize> { row.cells.iter().flat_map(|cell| cell.segments.iter().copied()).collect() };
        let top = segments(first);
        let below: Vec<usize> = rest.iter().take(4).flat_map(segments).collect();
        if top.len() < 2 || below.is_empty() {
            return;
        }
        let share = |of: &[usize], is: &dyn Fn(usize) -> bool| {
            of.iter().filter(|segment| is(**segment)).count() as f64 / of.len() as f64
        };
        let look = |segment: usize| {
            let token = &text.tokens[text.segments[segment].tokens[0]];
            (token.font.index, token.font.outline > 0.0, token.color)
        };
        let usual = look(top[0]);
        let is_special = share(&top, &|segment| look(segment) == usual) > 0.7
            && share(&below, &|segment| look(segment) == usual) < 0.35;
        let has_background = |row: &Row| {
            let middle = row.top.midpoint(row.bottom);
            let area = drawn.areas.iter().rev().find(|area| {
                area.place.y0 < middle
                    && area.place.y1 > middle
                    && area.place.x1 > self.place.x0 + 1.0
                    && area.place.x0 < self.place.x1 - 1.0
                    && area.place.height() < 3.0 * (row.bottom - row.top)
            });
            area.and_then(|area| area.color).filter(|color| *color != [255; 3])
        };
        // Rows can also have two colors in turn.
        let background = has_background(first);
        let is_colored = background.is_some() && rest.iter().take(4).all(|row| has_background(row) != background);
        let is_value = |segment: usize| is_value(&text.strings[segment]);
        let is_named = share(&top, &is_value) == 0.0 && top.len() > 2 && share(&below, &is_value) > 0.3;
        // Labels on the left can be bold too, but then the values next to them aren't.
        if is_special || is_colored || is_named {
            self.header_rows = 1;
        }
    }
}

/// Whether some text is a number, an amount, a date or something like that.
pub fn is_value(text: &str) -> bool {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let letters = text.chars().filter(|char| char.is_alphabetic()).count();
    (digits > 0 && digits * 3 >= letters * 2 && text.chars().count() < 28) || matches!(text.trim(), "-" | "–" | "—")
}

/// Whether text in columns is a table. It could also be two addresses side by side, or an article in two columns.
fn is_tabular(lines: &[Line], columns: usize, separators: &[f64], text: &Text) -> bool {
    let leads: Vec<&Line> = lines.iter().filter(|line| line.columns() > 1).collect();
    if leads.is_empty() {
        return false;
    }
    // Long lines that go on in the next one, in more than one column.
    let running = (0..columns).filter(|column| {
        let parts = || lines.iter().flat_map(|line| &line.parts).filter(|part| part.column == *column);
        let segments: Vec<&Segment> = parts().map(|part| &text.segments[part.segment]).collect();
        let words: usize = parts().map(|part| text.strings[part.segment].split_whitespace().count()).sum();
        let right = segments.iter().map(|segment| segment.x1).fold(0.0, f64::max);
        let is_full = |pair: &&[&Segment]| pair[0].x1 + text.first_word(pair[1]) + 0.25 * pair[0].size > right - 0.5;
        let full = segments.windows(2).filter(is_full).count();
        segments.len() > 2 && words >= segments.len() * 4 && full * 10 >= (segments.len() - 1) * 6
    });
    if running.count() > 1 {
        return false;
    }
    let share = |is: &dyn Fn(&Line) -> bool| leads.iter().filter(|line| is(line)).count() as f64 / leads.len() as f64;
    let string = |part: &Part| text.strings[part.segment].trim();
    let has_values = share(&|line| line.parts[1..].iter().any(|part| is_value(string(part)))) >= 0.5;
    let has_labels = share(&|line| string(&line.parts[0]).ends_with(':')) >= 0.4;
    let is_separated = lines.len() > 2 && {
        let between = |pair: &&[Line]| separators.iter().any(|y| *y > pair[0].y && *y < pair[1].y);
        lines.windows(2).filter(between).count() * 2 >= leads.len()
    };
    // Several blocks of text side by side rarely have their lines at the same heights.
    let is_filled = columns > 3 && share(&|line| line.columns() * 10 >= columns * 6) >= 0.4;
    is_filled || has_values || has_labels || is_separated
}

/// Finds out which lines of text make up the rows of a table. Text in a cell can go on in the next line.
fn group(lines: &[Line], columns: usize, separators: &[f64], text: &Text) -> Vec<Range<usize>> {
    let mut groups = Vec::new();
    let mut start = 0;
    for i in 1..=lines.len() {
        let is_separated = i == lines.len()
            || separators
                .iter()
                .any(|y| *y > lines[i - 1].y - 0.2 * lines[i - 1].size && *y < lines[i].y - 0.4 * lines[i].size);
        if is_separated {
            let part = group_part(&lines[start..i], columns, text);
            groups.extend(part.into_iter().map(|range| range.start + start..range.end + start));
            start = i;
        }
    }
    groups
}

fn group_part(lines: &[Line], columns: usize, text: &Text) -> Vec<Range<usize>> {
    let is_lead: Vec<bool> = lines.iter().map(|line| line.columns() > 1).collect();
    let leads = is_lead.iter().filter(|lead| **lead).count();
    if leads <= 1 && lines.len() < 8 {
        return std::iter::once(0..lines.len()).collect();
    }
    let distance = |i: usize| lines[i].y - lines[i - 1].y;
    let ranges = |is_start: &dyn Fn(usize) -> bool| -> Vec<Range<usize>> {
        let mut starts: Vec<usize> = (0..lines.len()).filter(|i| *i == 0 || is_start(*i)).collect();
        starts.push(lines.len());
        starts.windows(2).map(|pair| pair[0]..pair[1]).collect()
    };
    let is_same_height = |i: usize| distance(i) < 0.7 * lines[i].size.min(lines[i - 1].size);
    if leads < lines.len() {
        // Often there's more room between the rows than between the lines of a row.
        let distances = (1..lines.len()).filter(|i| !is_same_height(*i)).map(distance);
        let closest = distances.fold(f64::MAX, f64::min);
        let clusters = ranges(&|i| distance(i) > closest * 1.2);
        let with_one =
            clusters.iter().filter(|range| is_lead[(*range).clone()].iter().filter(|lead| **lead).count() == 1);
        if clusters.len() > 1 && with_one.count() * 10 >= clusters.len() * 8 {
            return clusters;
        }
        // Rows with a number or a name on the left end where the next one is.
        let has_first = |line: &Line| line.parts[0].column == 0;
        let leads = || lines.iter().zip(&is_lead).filter(|(_, is_lead)| **is_lead).map(|(line, _)| line);
        let others = lines.iter().zip(&is_lead).filter(|(_, is_lead)| !**is_lead);
        let is_close = (1..lines.len()).all(|i| is_lead[i] || distance(i) < 2.8 * lines[i].size);
        let is_keyed = leads().filter(|line| has_first(line)).count() * 10 >= leads().count() * 9;
        if is_close && is_keyed && others.clone().all(|(line, _)| !has_first(line)) {
            let first = is_lead.iter().position(|is_lead| *is_lead).unwrap_or(0);
            return ranges(&|i| is_lead[i] || i < first);
        }
    }
    // Otherwise, every line with text in several columns starts a row, and the others have to fit to one.
    let pitch = (1..lines.len()).filter(|i| is_lead[*i] && is_lead[*i - 1]).map(distance).fold(f64::MAX, f64::min);
    let belongs_above = |i: usize| {
        let (line, above) = (&lines[i], &lines[i - 1]);
        if is_same_height(i) {
            return true;
        }
        let size = line.size.min(above.size);
        if distance(i) > 1.65 * size {
            return false;
        }
        let continues = |part: &Part| {
            above.parts.iter().filter(|other| other.column == part.column).any(|other| {
                let (upper, lower) = (&text.segments[other.segment], &text.segments[part.segment]);
                let right = lines.iter().flat_map(|line| &line.parts).filter(|other| other.column == part.column);
                let right = right.map(|part| text.segments[part.segment].x1).fold(0.0, f64::max);
                let is_full = upper.x1 + text.first_word(lower) + 0.25 * upper.size > right;
                let look = |segment: &Segment| {
                    let token = &text.tokens[segment.tokens[0]];
                    (token.font.index, token.color)
                };
                let is_detail = lower.size < 0.96 * upper.size || look(lower) != look(upper);
                is_full || is_detail || pitch > 1.15 * distance(i) && pitch < f64::MAX
            })
        };
        if is_lead[i] {
            // Text that goes on in several columns at once.
            line.columns() < above.columns()
                && line.columns() * 5 < columns * 3
                && line.parts.iter().all(|part| continues(part) && !is_value(&text.strings[part.segment]))
        } else {
            line.parts.iter().all(continues)
        }
    };
    ranges(&|i| !belongs_above(i))
}

/// Where the lines between the columns of a row end and start again, all at the same height. Many programs draw them row by
/// row, so that's where another row starts, also if there's no line between the two.
fn joints(table: &Table, row: &Row, drawn: &Drawn) -> Vec<f64> {
    let mut walls = 0;
    let mut heights: Vec<f64> = Vec::new();
    for edge in &table.edges {
        let is_here = |rule: &&Rule| {
            let is_in_row = rule.to > row.top + 3.0 && rule.from < row.bottom - 3.0;
            (rule.at - edge).abs() < 3.0 && is_in_row && rule.to - rule.from > 5.0
        };
        let mut parts: Vec<(f64, f64)> = drawn.down.iter().filter(is_here).map(|rule| (rule.from, rule.to)).collect();
        parts.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        walls += usize::from(!parts.is_empty());
        let touching = parts.windows(2).map(|pair| (pair[0].1, pair[1].0));
        heights
            .extend(touching.filter(|(end, start)| (end - start).abs() < 1.5).map(|(end, start)| end.midpoint(start)));
    }
    heights.sort_by(f64::total_cmp);
    let same = heights.chunk_by(|a, b| b - a < 1.0).filter(|same| same.len() > 1 && same.len() * 5 > walls * 3);
    same.map(|same| same[same.len() / 2]).collect()
}

/// Splits rows of a table that contain several lines of text which belong together across the columns. Some tables only
/// have lines between their columns.
pub fn split_rows(table: &mut Table, text: &Text, drawn: &Drawn) {
    let mut index = 0;
    // The rows before this one end where the lines between their columns do.
    let mut end_of_drawn = 0;
    while index < table.rows.len() {
        let row = &table.rows[index];
        let reaches_in = table.rows[..index]
            .iter()
            .enumerate()
            .any(|(above, row)| row.cells.iter().any(|cell| above + cell.rowspan > index));
        if reaches_in || row.cells.iter().any(|cell| cell.rowspan > 1) {
            index += 1;
            continue;
        }
        let is_drawn = index < end_of_drawn;
        let joints = if is_drawn { Vec::new() } else { joints(table, row, drawn) };
        if joints.len() > 1 || joints.iter().any(|height| row.cells.iter().any(|cell| cell.crosses(*height, text))) {
            let rows = row.cut(&joints, text);
            end_of_drawn = index + rows.len();
            table.rows.splice(index..=index, rows);
            continue;
        }
        let part = |cell: &Cell, segment: usize| Part { column: cell.column, colspan: cell.colspan, segment };
        let parts = row.cells.iter().flat_map(|cell| cell.segments.iter().map(|segment| part(cell, *segment)));
        let lines = lines(parts.collect(), text);
        let columns = row.cells.iter().filter(|cell| !cell.segments.is_empty()).count();
        let leads = lines.iter().filter(|line| line.columns() > 1).count();
        if leads < 2 || !is_tabular(&lines, columns, &joints, text) {
            index += 1;
            continue;
        }
        let groups = group(&lines, columns, &joints, text);
        // Within a single row, some cells have several lines, but most only have one.
        let filled =
            |lines: &[Line]| row.cells.iter().filter(|cell| lines.iter().any(|line| line.has(cell.column))).count();
        let filled = groups.iter().map(|range| filled(&lines[range.clone()])).sum::<usize>() as f64;
        let share = filled / (columns * groups.len()) as f64;
        if share < 0.5 || (is_drawn && (share < 0.8 || groups.len() < 3)) {
            index += 1;
            continue;
        }
        let places: Vec<(usize, usize)> = row.cells.iter().map(|cell| (cell.column, cell.colspan)).collect();
        let rows = make_rows(&lines, &groups, &joints, row.top, row.bottom, |parts| {
            let mut cells: Vec<Cell> = places.iter().map(|(column, colspan)| Cell::new(*column, *colspan)).collect();
            for part in parts {
                if let Some(cell) = cells.iter_mut().find(|cell| cell.column == part.column) {
                    cell.segments.push(part.segment);
                }
            }
            cells
        });
        let count = rows.len();
        table.rows.splice(index..=index, rows);
        index += count;
        end_of_drawn += count - 1;
    }
}

/// Makes a row of each group of lines. The rows touch each other, halfway between the text or where something is drawn.
fn make_rows(
    lines: &[Line],
    groups: &[Range<usize>],
    separators: &[f64],
    top: f64,
    bottom: f64,
    cells: impl Fn(&[Part]) -> Vec<Cell>,
) -> Vec<Row> {
    let ends = |group: &Range<usize>| {
        let lines = &lines[group.clone()];
        (lines.iter().map(Line::top).fold(f64::MAX, f64::min), lines.iter().map(Line::bottom).fold(f64::MIN, f64::max))
    };
    let mut from = top;
    let mut rows = Vec::new();
    for (i, group) in groups.iter().enumerate() {
        let end = ends(group).1;
        let to = match groups.get(i + 1).map(ends) {
            Some((next, _)) => {
                let drawn = separators.iter().find(|y| **y > end - 1.5 && **y < next + 1.5);
                drawn.copied().unwrap_or(end.midpoint(next))
            }
            None => bottom,
        };
        let parts: Vec<Part> = lines[group.clone()].iter().flat_map(|line| line.parts.iter().copied()).collect();
        rows.push(Row { top: from, bottom: to, cells: cells(&parts) });
        from = to;
    }
    // Room below the last text isn't part of its row.
    if let [.., before, last] = &mut rows[..] {
        let usual = before.bottom - before.top;
        let text = ends(&groups[groups.len() - 1]);
        let end = text.1 + (text.0 - last.top).max(0.0);
        if last.bottom - end > usual.max(8.0) {
            let columns: Vec<Cell> = last.cells.iter().map(|cell| Cell::new(cell.column, cell.colspan)).collect();
            let rest = Row { top: end, bottom: last.bottom, cells: columns };
            last.bottom = end;
            rows.push(rest);
        }
    }
    rows
}

/// How far below a line the next row can start, in parts of the size.
const REACH: f64 = 2.7;

/// Finds tables in text that is only lined up. `is_free` says which segments aren't part of something else yet.
pub fn plain_tables(text: &Text, drawn: &Drawn, is_free: &[bool]) -> Vec<Table> {
    let mut is_free = is_free.to_vec();
    running_text(text, &is_free).into_iter().for_each(|segment| is_free[segment] = false);
    let everything = text.segments.iter().enumerate().filter(|(index, _)| is_free[*index]);
    let part = |(index, _): (usize, &Segment)| Part { column: 0, colspan: 1, segment: index };
    let rows = lines(everything.map(part).collect(), text);
    let mut group: Vec<usize> = (0..text.segments.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    let segment = |part: &Part| &text.segments[part.segment];
    for (index, row) in rows.iter().enumerate() {
        for pair in row.parts.windows(2) {
            let (a, b) = (segment(&pair[0]), segment(&pair[1]));
            if a.x1 >= b.x0 || drawn.separates_words(a.x1, b.x0, a.y, a.size) {
                continue;
            }
            let size = a.size.max(b.size);
            let mut bottom = row.bottom();
            for below in rows[index + 1..].iter().take(40) {
                // Lines between the rows say that they belong together, even if there's a lot of room.
                let is_ruled = || drawn.separates_lines(bottom - 1.0, below.top() + 1.0, a.x0, b.x1);
                let distance = below.top() - bottom;
                let is_near = distance < REACH * size || (distance < 2.2 * REACH * size && is_ruled());
                if !is_near || below.top() - row.bottom() > 14.0 * size {
                    break;
                }
                let overlaps = |part: &&Part, other: &Segment| {
                    let own = segment(part);
                    own.x0 < other.x1 - 0.5 && own.x1 > other.x0 + 0.5
                };
                let under_a = below.parts.iter().find(|part| overlaps(part, a));
                let under_b = below.parts.iter().find(|part| overlaps(part, b));
                bottom = bottom.max(below.bottom());
                match (under_a, under_b) {
                    (Some(first), Some(second)) if first.segment == second.segment => break,
                    (Some(first), Some(second)) => {
                        let (c, d) = (segment(first), segment(second));
                        let has_room = b.x0.min(d.x0) - a.x1.max(c.x1) > 0.25 * size;
                        if has_room && (is_lined_up(a, c) || is_lined_up(b, d)) {
                            let all = [&pair[0], &pair[1], first, second].map(|part| root(&mut group, part.segment));
                            all.iter().for_each(|i| group[*i] = all[0]);
                        }
                        break;
                    }
                    // A cell can be empty, and text can go on for some lines.
                    _ => {}
                }
            }
        }
    }
    let mut found: Vec<(usize, Vec<usize>)> = Vec::new();
    for index in (0..text.segments.len()).filter(|index| is_free[*index]) {
        let own = root(&mut group, index);
        match found.iter_mut().find(|(other, _)| *other == own) {
            Some((_, list)) => list.push(index),
            None => found.push((own, vec![index])),
        }
    }
    let mut tables = Vec::new();
    let parts = found.into_iter().flat_map(|(_, segments)| split_at_lines(segments, text, drawn));
    for segments in parts.filter(|segments| segments.len() > 3) {
        if segments.iter().any(|segment| !is_free[*segment]) {
            continue;
        }
        if let Some(table) = plain_table(segments, text, drawn, &is_free, &rows) {
            table.segments().for_each(|segment| is_free[segment] = false);
            tables.push(table);
        }
    }
    tables
}

/// Long blocks of text, such as the columns of an article. These aren't part of a table next to them.
fn running_text(text: &Text, is_free: &[bool]) -> Vec<usize> {
    let segments: Vec<usize> = (0..text.segments.len()).filter(|index| is_free[*index]).collect();
    let mut is_used = vec![false; text.segments.len()];
    let mut running = Vec::new();
    for (i, start) in segments.iter().enumerate() {
        if is_used[*start] {
            continue;
        }
        let mut block = vec![*start];
        let mut last = &text.segments[*start];
        for index in &segments[i + 1..] {
            let next = &text.segments[*index];
            let distance = next.y - last.y;
            if distance > 2.0 * last.size {
                break;
            }
            let is_same =
                (next.size - last.size).abs() < 0.12 * last.size && (next.x0 - last.x0).abs() < 2.6 * last.size;
            if distance > 0.8 * last.size && is_same && !is_used[*index] {
                block.push(*index);
                last = next;
            }
        }
        block.iter().for_each(|index| is_used[*index] = true);
        let right = block.iter().map(|index| text.segments[*index].x1).fold(0.0, f64::max);
        let words: usize = block.iter().map(|index| text.strings[*index].split_whitespace().count()).sum();
        let is_full = |pair: &&[usize]| {
            let (this, next) = (&text.segments[pair[0]], &text.segments[pair[1]]);
            this.x1 + text.first_word(next) + 0.25 * this.size > right - 0.5
        };
        let full = block.windows(2).filter(is_full).count();
        if block.len() > 5 && words >= 4 * block.len() && full * 10 >= 7 * (block.len() - 1) {
            running.extend(block);
        }
    }
    running
}

/// Text above a line can have quite different columns than the text below it. Then it isn't the same table.
fn split_at_lines(segments: Vec<usize>, text: &Text, drawn: &Drawn) -> Vec<Vec<usize>> {
    let place = place_of(&segments, text);
    let is_inside = |rule: &&Rule| {
        rule.at > place.y0 && rule.at < place.y1 && overlap(rule.from, rule.to, &place) > 0.6 * place.width()
    };
    for rule in drawn.long.iter().filter(is_inside) {
        let (above, below): (Vec<usize>, Vec<usize>) =
            segments.iter().partition(|index| text.segments[**index].y < rule.at + 0.5);
        let (Some(upper), Some(lower)) = (columns(&above, text), columns(&below, text)) else { continue };
        let misfits = |segments: &[usize], columns: &[(f64, f64)]| {
            let count = segments.iter().filter(|index| touched(columns, &text.segments[**index]) > 1).count();
            count as f64 / segments.len() as f64
        };
        if misfits(&above, &lower) > 0.25 && misfits(&below, &upper) > 0.0 {
            let mut parts = vec![above];
            parts.extend(split_at_lines(below, text, drawn));
            return parts;
        }
    }
    vec![segments]
}

fn place_of(segments: &[usize], text: &Text) -> Rect {
    segments.iter().map(|index| text.segments[*index].place()).reduce(|a, b| a.union(b)).unwrap_or_default()
}

/// How much of a table is between two places.
fn overlap(from: f64, to: f64, place: &Rect) -> f64 {
    to.min(place.x1) - from.max(place.x0)
}

/// How many columns some text is in.
fn touched(columns: &[(f64, f64)], segment: &Segment) -> usize {
    let Segment { x0, x1, size, .. } = *segment;
    columns.iter().filter(|(from, to)| x0 < to - 0.2 * size && x1 > from + 0.2 * size).count()
}

/// Whether two pieces of text have the same left edge, right edge or middle.
fn is_lined_up(a: &Segment, b: &Segment) -> bool {
    let near = |a: f64, b: f64| (a - b).abs() < 1.6;
    near(a.x0, b.x0) || near(a.x1, b.x1) || near(a.center(), b.center())
}

fn plain_table(mut segments: Vec<usize>, text: &Text, drawn: &Drawn, is_free: &[bool], rows: &[Line]) -> Option<Table> {
    let mut place = place_of(&segments, text);
    let mut columns = columns(&segments, text)?;
    // Text in between, such as the second line of a cell, and rows above and below that fit.
    loop {
        let mut added = Vec::new();
        let part = |index: &usize| Part { column: 0, colspan: 1, segment: *index };
        let own = lines(segments.iter().map(part).collect(), text);
        let last_line = own.last().map_or(0.0, |line| line.y);
        // Lines with just one piece of text, and how far they are from the ones above.
        let singles = own.windows(2).filter(|pair| pair[1].parts.len() == 1);
        let singles = singles.map(|pair| (text.segments[pair[1].parts[0].segment].x0, pair[1].y - pair[0].y));
        let singles: Vec<(f64, f64)> = singles.collect();
        for row in rows {
            let is_near = row.top() < place.y1 + REACH * row.size && row.bottom() > place.y0 - REACH * row.size;
            if !is_near || row.parts.iter().all(|part| segments.contains(&part.segment)) {
                continue;
            }
            let is_inside = row.y > place.y0 && row.y < place.y1;
            let new: Vec<usize> = row
                .parts
                .iter()
                .map(|part| part.segment)
                .filter(|index| {
                    let segment = &text.segments[*index];
                    is_free[*index]
                        && !segments.contains(index)
                        && segment.x0 > place.x0 - 2.0 * segment.size
                        && segment.x1 < place.x1 + 2.0 * segment.size
                })
                .collect();
            let fits = |index: &usize| touched(&columns, &text.segments[*index]) <= 1;
            let is_whole_row = new.len() == row.parts.len();
            let crosses = drawn.separates_lines(place.y1.min(row.y), place.y0.max(row.y), place.x0, place.x1);
            // Headings above a line and sums below one are part of the table, if they have the same columns.
            let is_same = columns.len() > 2 && new.len() * 10 >= columns.len() * 6;
            let is_next = new.len() > 1 && is_whole_row && new.iter().all(fits) && (!crosses || is_same);
            // The last row can have further lines, just like the ones before.
            let goes_on = new.len() == 1 && is_whole_row && !crosses && row.y > place.y1 && {
                let distance = row.y - last_line;
                let x0 = text.segments[new[0]].x0;
                singles.iter().any(|(other, usual)| (x0 - other).abs() < 1.6 && distance < 1.15 * usual)
                    || segments.iter().any(|above| fills_line(text, &segments, *above, new[0])) && {
                        // Two texts side by side have such lines too.
                        let parts = segments.iter().map(|index| part_in(&columns, text, *index)).collect();
                        is_tabular(&lines(parts, text), columns.len(), &Across::new(drawn, &place).edges(), text)
                    }
            };
            if !new.is_empty() && ((is_inside && new.iter().all(fits)) || is_next || goes_on) {
                added.extend(new);
                if goes_on {
                    break;
                }
            }
        }
        if added.is_empty() {
            break;
        }
        segments.extend(added);
        place = place_of(&segments, text);
        columns = self::columns(&segments, text)?;
    }
    // Lines with text of others next to it aren't a problem, but text of others in the middle is.
    let count = columns.len();
    if count < 2 {
        return None;
    }
    let across = Across::new(drawn, &place);
    let separators = across.edges();
    let Across { rules, bands } = across;

    // The table is as wide as its lines. Those above and below could belong to something else.
    let around = 0.3 * text.segments[segments[0]].size;
    let (mut left, mut right) = (place.x0 - around, place.x1 + around);
    let ends = rules.iter().map(|rule| (rule.at, rule.at, rule.from, rule.to));
    for (top, bottom, from, to) in ends.chain(bands.iter().map(|area| (area.y0, area.y1, area.x0, area.x1))) {
        let is_inside = top > place.y0 && bottom < place.y1;
        if is_inside || (from > place.x0 - 40.0 && to < place.x1 + 40.0) {
            left = left.min(from);
            right = right.max(to);
        }
    }
    let mut edges = vec![left];
    edges.extend(columns.windows(2).map(|pair| pair[0].1.midpoint(pair[1].0)));
    edges.push(right);

    let lines = lines(segments.iter().map(|index| part_in(&columns, text, *index)).collect(), text);
    if !is_tabular(&lines, count, &separators, text) {
        return None;
    }
    let groups = group(&lines, count, &separators, text);
    let (first, last) = (&lines[0], &lines[lines.len() - 1]);
    let above = separators.iter().rev().find(|y| **y < first.top() + 1.5 && **y > first.top() - 1.5 * first.size);
    let below = separators.iter().find(|y| **y > last.bottom() - 1.5 && **y < last.bottom() + 1.5 * last.size);
    let gaps = groups.windows(2).map(|pair| lines[pair[1].start].top() - lines[pair[0].end - 1].bottom());
    let around = gaps.fold(f64::MAX, f64::min).clamp(0.0, first.size) / 2.0;
    let top = above.copied().unwrap_or(first.top() - around);
    let bottom = below.copied().unwrap_or(last.bottom() + around);
    let rows = make_rows(&lines, &groups, &separators, top, bottom, |parts| cells(parts, count));
    let place = Rect::new(left, top, right, bottom);
    let is_open = rules.is_empty() && bands.is_empty();
    let ends = (left, right);
    let mut table = Table { place, edges, ends, aligns: Vec::new(), is_open, rows, header_rows: 0 };
    table.find_header(text, drawn);
    table.find_aligns(text);
    let filled = table.rows.iter().filter(|row| row.cells.iter().filter(|cell| !cell.segments.is_empty()).count() > 1);
    (filled.count() > 1).then_some(table)
}

/// What is drawn across most of a table, or just above or below it.
struct Across<'a> {
    rules: Vec<&'a Rule>,
    bands: Vec<Rect>,
}

impl<'a> Across<'a> {
    fn new(drawn: &'a Drawn, place: &Rect) -> Self {
        let across = |from: f64, to: f64| overlap(from, to, place) > 0.6 * place.width();
        let near = |y: f64| y > place.y0 - 1.5 * 12.0 && y < place.y1 + 1.5 * 12.0;
        let is_visible = |color: Option<[u8; 3]>| color.is_some_and(|color| color != [255; 3]);
        let bands = drawn.areas.iter().filter(|area| is_visible(area.color)).map(|area| area.place).filter(|area| {
            across(area.x0, area.x1) && area.height() < 0.9 * place.height() && near(area.y0) && near(area.y1)
        });
        Across {
            rules: drawn.long.iter().filter(|rule| near(rule.at) && across(rule.from, rule.to)).collect(),
            bands: bands.collect(),
        }
    }

    /// Where something ends or starts, from top to bottom.
    fn edges(&self) -> Vec<f64> {
        let mut edges: Vec<f64> = self.rules.iter().map(|rule| rule.at).collect();
        edges.extend(self.bands.iter().flat_map(|area| [area.y0, area.y1]));
        edges.sort_by(f64::total_cmp);
        edges.dedup_by(|a, b| (*a - *b).abs() < 1.5);
        edges
    }
}

/// The columns that some text is in.
fn part_in(columns: &[(f64, f64)], text: &Text, index: usize) -> Part {
    let Segment { x0, x1, size, .. } = text.segments[index];
    let first = columns.iter().rposition(|(from, _)| *from <= x0 + 0.3 * size).unwrap_or(0);
    // Text in the free part of a column belongs to the next one if it touches that.
    let last = columns.iter().rposition(|(from, _)| x1 > from + 0.3 * size).unwrap_or(first).max(first);
    let first = if columns[first].1 < x0 && last > first { first + 1 } else { first };
    Part { column: first, colspan: last - first + 1, segment: index }
}

/// Whether a line of a table is so long that its text has to go on in the next one, which isn't in the table yet.
fn fills_line(text: &Text, table: &[usize], above: usize, next: usize) -> bool {
    let (upper, lower) = (&text.segments[above], &text.segments[next]);
    let is_same = |other: &Segment| (other.x0 - lower.x0).abs() < 1.6 && (other.size - lower.size).abs() < 0.5;
    let distance = lower.y - upper.y;
    if !is_same(upper) || distance < 0.7 * lower.size || distance > 1.4 * lower.size {
        return false;
    }
    let column = table.iter().map(|index| &text.segments[*index]).filter(|other| is_same(other));
    let right = column.map(|other| other.x1).fold(lower.x1, f64::max);
    text.strings[above].split_whitespace().count() > 3
        && upper.x1 + text.first_word(lower) + 0.25 * upper.size > right - 0.5
}

/// The cells of a row. Where text covers several columns, so does its cell.
fn cells(parts: &[Part], columns: usize) -> Vec<Cell> {
    // Text further down in the same row can cover more or fewer columns.
    let mut starts: Vec<bool> = vec![true; columns];
    for part in parts {
        starts.iter_mut().skip(part.column + 1).take(part.colspan - 1).for_each(|start| *start = false);
    }
    let first: Vec<usize> = (0..columns).filter(|column| starts[*column]).collect();
    let end = |i: usize| first.get(i + 1).copied().unwrap_or(columns);
    let mut cells: Vec<Cell> =
        first.iter().enumerate().map(|(i, column)| Cell::new(*column, end(i) - column)).collect();
    for part in parts {
        if let Some(cell) = cells.iter_mut().rev().find(|cell| cell.column <= part.column) {
            cell.segments.push(part.segment);
        }
    }
    cells
}

/// Where the text of each column is.
fn columns(segments: &[usize], text: &Text) -> Option<Vec<(f64, f64)>> {
    let part = |index: &usize| Part { column: 0, colspan: 1, segment: *index };
    let mut rows = lines(segments.iter().map(part).collect(), text);
    rows.sort_by_key(|row| std::cmp::Reverse(row.parts.len()));
    let mut columns: Vec<(f64, f64)> = Vec::new();
    for row in &rows {
        for part in &row.parts {
            let Segment { x0, x1, size, .. } = text.segments[part.segment];
            let touched: Vec<usize> = (0..columns.len())
                .filter(|i| x0 < columns[*i].1 - 0.05 * size && x1 > columns[*i].0 + 0.05 * size)
                .collect();
            match touched[..] {
                [] => {
                    let place = columns.partition_point(|column| column.0 < x0);
                    columns.insert(place, (x0, x1));
                }
                [one] => {
                    let (from, to) = columns[one];
                    columns[one] = (from.min(x0), to.max(x1));
                }
                // It covers several columns.
                _ => {}
            }
        }
    }
    // Headings on the left and numbers on the right can be in the same column without being above each other.
    let filled = |column: (f64, f64)| -> Vec<bool> {
        let is_in = |part: &Part| {
            let segment = &text.segments[part.segment];
            segment.center() > column.0 && segment.center() < column.1
        };
        rows.iter().map(|row| row.parts.iter().any(is_in)).collect()
    };
    let mut i = 0;
    while i + 1 < columns.len() {
        let (a, b) = (filled(columns[i]), filled(columns[i + 1]));
        let both = a.iter().zip(&b).filter(|(a, b)| **a && **b).count();
        let gap = columns[i + 1].0 - columns[i].1;
        let size = text.segments[segments[0]].size;
        let few = a.iter().filter(|filled| **filled).count().min(b.iter().filter(|filled| **filled).count());
        if columns.len() > 2 && both == 0 && gap < 4.0 * size && few <= 2 {
            columns[i].1 = columns[i + 1].1;
            columns.remove(i + 1);
        } else {
            i += 1;
        }
    }
    (columns.len() > 1).then_some(columns)
}
