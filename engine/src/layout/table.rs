//! Tables: how high their rows are, how they go on from page to page, and their borders.

use super::flow::{Flow, SLACK};
use super::page::{Fill, Page, PlacedCell, PlacedRow, PlacedText, Rect, Story};
use super::stack::{Cursor, Stack};
use super::text::{PageNumbers, Shaper};
use crate::content;
use crate::template::{Borders, CellBorders, Color, Grid, Line, OriginalRow, Padding, VerticalAlign};
use std::ops::Range;
use std::rc::Rc;

/// Heading rows that take up more of the page than this aren't repeated.
const MAX_REPEATED_HEADER: f32 = 0.5;
/// A row that has to be broken anyway starts on a new page if less than this part of the page is left.
const MIN_ROOM_FOR_BROKEN_ROW: f32 = 0.25;
/// What's this close to the lower end of a row in an existing PDF moves with it, and everything else with the upper end.
const ROW_END: f32 = 3.0;

/// A table with all its text shaped, ready to be placed.
pub struct ShapedTable {
    /// The left edge of each column and the right edge of the last, from the left edge of the text.
    edges: Vec<f32>,
    pub header_rows: usize,
    pub header_columns: usize,
    pub is_layout: bool,
    borders: Borders,
    border: Line,
    padding: Padding,
    pub space_after: f32,
    pub rows: Vec<ShapedRow>,
    pub paragraphs: usize,
    /// What reaches over several rows of a table from an existing PDF.
    spans: Vec<Rc<OriginalRow>>,
}

pub struct ShapedRow {
    /// As long as no page ends within it.
    pub height: f32,
    /// How high it is at least.
    least: f32,
    pub cells: Vec<ShapedCell>,
    original: Option<Rc<OriginalRow>>,
}

impl ShapedRow {
    /// The height for cells that need this much. If it's nearly the one in the PDF, the difference is only rounding.
    fn settle(&self, needed: f32) -> f32 {
        let height = needed.max(self.least);
        let original = self.original.as_ref().map_or(height, |original| original.height);
        if (height - original).abs() < 0.1 { original } else { height }
    }
}

pub struct ShapedCell {
    pub columns: Range<usize>,
    pub rowspan: usize,
    background: Option<Color>,
    borders: CellBorders,
    vertical_align: VerticalAlign,
    pub content: Stack,
    /// How many paragraphs of the table come before this cell.
    pub first: usize,
}

impl ShapedTable {
    pub fn new(shaper: &mut Shaper, table: &content::Table, width: f32, numbers: PageNumbers) -> Self {
        let total = table.columns.iter().sum::<f32>().max(f32::MIN_POSITIVE);
        let left = width * (1.0 - table.width) * table.align.share();
        let width = width * table.width;
        let mut edges = vec![0.0];
        for column in &table.columns {
            edges.push(edges[edges.len() - 1] + column / total * width);
        }
        edges.iter_mut().for_each(|edge| *edge += left);
        let padding = table.cell_padding;
        let shaper = &mut Shaper { max_height: shaper.max_height - 2.0 * padding.y, ..shaper.reborrow() };
        let columns = table.columns.len();
        let mut grid = Grid::new(columns);
        let mut paragraphs = 0;
        let mut rows = Vec::with_capacity(table.rows.len());
        for (r, row) in table.rows.iter().enumerate() {
            // Cells never reach out of the heading or the table.
            let below = if r < table.header_rows { table.header_rows - r } else { table.rows.len() - r };
            let spans = row.cells.iter().map(|cell| (cell.colspan, cell.rowspan.min(below)));
            let (starts, _) = grid.row(spans);
            let mut cells = Vec::with_capacity(row.cells.len());
            for (cell, start) in row.cells.iter().zip(starts) {
                // Only while somebody is editing there can be a cell without a place. It goes over the last one.
                let columns = start.map_or(columns.saturating_sub(1)..columns, |start| start..start + cell.colspan);
                let inner = (edges[columns.end] - edges[columns.start] - 2.0 * padding.x).max(1.0);
                let content = Stack::new(shaper, &cell.content, inner, numbers);
                let first = paragraphs;
                paragraphs += content.items.len();
                cells.push(ShapedCell {
                    columns,
                    rowspan: if start.is_some() { cell.rowspan.min(below) } else { 1 },
                    background: cell.background,
                    borders: cell.borders,
                    vertical_align: cell.vertical_align,
                    content,
                    first,
                });
            }
            rows.push(ShapedRow { height: 0.0, least: row.height, cells, original: row.original.clone() });
        }
        let mut table = ShapedTable {
            edges,
            header_rows: table.header_rows.min(rows.len()),
            header_columns: table.header_columns,
            is_layout: table.is_layout,
            borders: table.borders,
            border: table.border,
            padding,
            space_after: table.space_after,
            rows,
            paragraphs,
            spans: table.original.iter().flat_map(|original| &original.spans).cloned().map(Rc::new).collect(),
        };
        table.measure();
        table
    }

    /// Makes each row high enough for the cells that end in it.
    fn measure(&mut self) {
        let mut ending: Vec<Vec<(usize, f32)>> = vec![Vec::new(); self.rows.len()];
        for (r, row) in self.rows.iter().enumerate() {
            for cell in &row.cells {
                ending[r + cell.rowspan - 1].push((r, cell.content.height + 2.0 * self.padding.y));
            }
        }
        for (r, cells) in ending.into_iter().enumerate() {
            let height = |from: usize| self.rows[from..r].iter().map(|row| row.height).sum::<f32>();
            let needed = cells.into_iter().map(|(from, needed)| needed - height(from));
            self.rows[r].height = self.rows[r].settle(needed.fold(0.0, f32::max));
        }
    }

    pub fn header_height(&self) -> f32 {
        self.rows[..self.header_rows].iter().map(|row| row.height).sum()
    }

    /// The height of the heading and the row after it, which always stay together.
    pub fn opening(&self) -> f32 {
        self.header_height() + self.rows.get(self.header_rows).map_or(0.0, |row| row.height)
    }

    fn height(&self) -> f32 {
        self.rows.iter().map(|row| row.height).sum()
    }

    /// Whether something that reaches over several rows is in this one. New rows are like those around them.
    fn is_in(&self, span: &OriginalRow, row: usize) -> bool {
        let above = self.rows[..=row].iter().rev().find_map(|row| row.original.as_ref());
        let below = self.rows[row..].iter().find_map(|row| row.original.as_ref());
        let is_inside = |place: &Rc<OriginalRow>| {
            let middle = place.y + place.height / 2.0;
            middle > span.y && middle < span.y + span.height
        };
        above.into_iter().chain(below).all(is_inside)
    }
}

/// A cell that has started, but not ended yet.
struct OpenCell<'t> {
    cell: &'t ShapedCell,
    last_row: usize,
    /// Where it starts on this page: the height, and the number of the row counted on this page.
    top: f32,
    row: usize,
    /// What's still to come.
    cursor: Cursor,
    /// Whether a part of it is on an earlier page.
    is_split: bool,
}

/// The part of a cell that is on this page.
struct Fragment<'t> {
    cell: &'t ShapedCell,
    rows: Range<usize>,
}

/// The same for a row.
struct RowPart {
    row: usize,
    /// Whether none of it is on an earlier page.
    is_start: bool,
}

/// A table while it's being placed.
struct Writer<'f, 'a, 't> {
    flow: &'f mut Flow<'a>,
    table: &'t ShapedTable,
    /// The number of its first paragraph.
    first: usize,
    /// Whether the heading is on every page.
    repeats: bool,
    /// Whether the heading that is being placed is a copy.
    is_copy: bool,
    open: Vec<OpenCell<'t>>,
    /// Where the table starts on this page, and whether anything is above it.
    start: f32,
    is_at_top: bool,
    /// The edges between the rows on this page, and these rows.
    edges: Vec<f32>,
    rows: Vec<RowPart>,
    fragments: Vec<Fragment<'t>>,
}

impl Flow<'_> {
    pub(super) fn table(&mut self, table: &ShapedTable) {
        let first = self.next;
        self.next += table.paragraphs;
        self.skip_gap(None);
        let opening = table.opening();
        let page_height = self.area.height();
        self.begin(|flow, is_empty| {
            flow.clear(table.height(), table.edges[0], table.edges[table.edges.len() - 1]);
            (is_empty || opening > page_height || flow.fits(opening)).then_some(())
        });
        // Heading rows never stand alone at the bottom of a page.
        if !self.is_at_top() && !self.fits(opening) && opening <= page_height {
            self.new_page();
        }
        self.mark_start();
        let mut writer = Writer {
            repeats: table.header_rows > 0 && table.header_height() <= page_height * MAX_REPEATED_HEADER,
            is_copy: false,
            open: Vec::new(),
            start: self.y,
            is_at_top: self.is_at_top(),
            edges: vec![self.y],
            rows: Vec::new(),
            fragments: Vec::new(),
            table,
            first,
            flow: self,
        };
        for row in 0..table.rows.len() {
            writer.row(row);
        }
        writer.finish_page();
        self.leave_gap(table.space_after);
    }
}

impl<'t> Writer<'_, '_, 't> {
    fn row(&mut self, r: usize) {
        let heading = if self.repeats && r >= self.table.header_rows { self.table.header_height() } else { 0.0 };
        if !self.flow.fits(self.height(r, false)) && !self.is_first(heading) {
            let page_height = self.flow.area.height();
            let fits_on_a_page = self.height(r, true) <= self.flow.next_area().height() - heading + SLACK;
            let little_room = self.flow.area.bottom - self.flow.y < page_height * MIN_ROOM_FOR_BROKEN_ROW;
            if fits_on_a_page || little_room {
                self.next_page(r);
            }
        }
        let height = self.height(r, false);
        self.start_cells(r);
        let mut part = RowPart { row: r, is_start: true };
        if self.flow.fits(height) {
            self.end_row(part, height);
            self.end_cells(r);
            return;
        }
        // The row is longer than a page, so it's broken.
        loop {
            let (y, padding) = (self.flow.y, self.table.padding.y);
            let bottom = self.flow.area.bottom;
            let ending = || self.open.iter().filter(|open| open.last_row == r);
            let part_of = |open: &OpenCell, only_one_line: bool| {
                let (mut cursor, content) = (open.cursor, &open.cell.content);
                let (lines, used) = if only_one_line {
                    content.take_line(&mut cursor)
                } else {
                    content.take(&mut cursor, bottom - open.top - 2.0 * padding + SLACK)
                };
                (lines.len(), open.top + used + 2.0 * padding - y, content.is_done(cursor))
            };
            let mut parts: Vec<(usize, f32, bool)> = ending().map(|open| part_of(open, false)).collect();
            if parts.iter().all(|(lines, _, _)| *lines == 0) && parts.iter().any(|(_, _, is_done)| !is_done) {
                if !self.is_first(heading) {
                    self.next_page(r);
                    continue;
                }
                // Not even one line has room on an empty page, so put one there regardless.
                parts = ending().map(|open| part_of(open, true)).collect();
            }
            self.end_row(part, parts.iter().map(|(_, height, _)| *height).fold(0.0, f32::max));
            if parts.iter().all(|(_, _, is_done)| *is_done) {
                self.end_cells(r);
                return;
            }
            self.next_page(r);
            part = RowPart { row: r, is_start: false };
        }
    }

    /// Whether there's nothing on this page above the next row, except for the heading.
    fn is_first(&self, heading: f32) -> bool {
        self.is_at_top && self.flow.y <= self.start + heading + SLACK
    }

    /// How high a row is at the current position, or if it starts on the next page. Rows are as high as the cells that
    /// end in them need.
    fn height(&self, r: usize, on_next_page: bool) -> f32 {
        let padding = 2.0 * self.table.padding.y;
        let y = self.flow.y;
        let open = self.open.iter().filter(|open| open.last_row == r).map(|open| {
            if on_next_page {
                let mut cursor = open.cursor;
                open.cell.content.take(&mut cursor, y - open.top - padding + SLACK);
                open.cell.content.rest(cursor) + padding
            } else {
                open.top + open.cell.content.rest(open.cursor) + padding - y
            }
        });
        let row = &self.table.rows[r];
        let new = row.cells.iter().filter(|cell| cell.rowspan == 1);
        let needed = open.chain(new.map(|cell| cell.content.height + padding)).fold(0.0, f32::max);
        let is_split = self.open.iter().any(|open| open.last_row == r && open.is_split);
        if is_split { needed } else { row.settle(needed) }
    }

    fn start_cells(&mut self, r: usize) {
        let (top, row) = (self.flow.y, self.edges.len() - 1);
        let open = |cell: &'t ShapedCell| OpenCell {
            cell,
            last_row: r + cell.rowspan - 1,
            top,
            row,
            cursor: Cursor::default(),
            is_split: false,
        };
        self.open.extend(self.table.rows[r].cells.iter().map(open));
    }

    fn end_row(&mut self, part: RowPart, height: f32) {
        self.flow.y += height;
        self.edges.push(self.flow.y);
        self.rows.push(part);
    }

    /// Places the cells that end in this row.
    fn end_cells(&mut self, r: usize) {
        let open = std::mem::take(&mut self.open);
        let (mut ending, open): (Vec<_>, Vec<_>) = open.into_iter().partition(|open| open.last_row == r);
        self.open = open;
        for cell in &mut ending {
            self.place(cell, f32::INFINITY);
        }
    }

    /// Places as much of a cell as has room, down to the current position.
    fn place(&mut self, open: &mut OpenCell<'t>, room: f32) {
        let OpenCell { cell, top, .. } = *open;
        let padding = self.table.padding;
        let left = self.flow.area.left;
        let edges = &self.table.edges;
        let x = left + edges[cell.columns.start];
        let height = self.flow.y - top;
        let width = edges[cell.columns.end] - edges[cell.columns.start];
        let rect = Rect { x, y: top, width, height };
        let is_whole = !open.is_split;
        let (parts, used) = cell.content.take(&mut open.cursor, room);
        let left_over = (height - 2.0 * padding.y - used).max(0.0);
        let is_whole = is_whole && cell.content.is_done(open.cursor);
        let above = if is_whole { left_over * cell.vertical_align.share() } else { 0.0 };
        let (story, index, repeated) = (self.flow.story, self.first + cell.first, self.is_copy);
        let page = self.flow.page();
        page.cells.push(PlacedCell { story, index, rect });
        for part in parts {
            let placed = PlacedText {
                story,
                index: index + part.index,
                block: part.item.block.clone(),
                from: part.from,
                to: part.to,
                x: rect.x + padding.x + part.item.block.left,
                y: top + padding.y + above + part.y,
                bounds: rect,
                repeated,
                label: None,
                container: None,
            };
            page.text.push(placed.with_label(part.item.label.as_ref()));
        }
        self.fragments.push(Fragment { cell, rows: open.row..self.edges.len() - 1 });
    }

    /// Goes on with the table on the next page, under a copy of the heading rows.
    fn next_page(&mut self, r: usize) {
        let mut open = std::mem::take(&mut self.open);
        let last = self.edges.len() - 1;
        for cell in open.iter_mut().filter(|open| open.row < last) {
            self.place(cell, self.flow.y - cell.top - 2.0 * self.table.padding.y + SLACK);
            cell.is_split = true;
        }
        self.finish_page();
        self.flow.new_page();
        let header = if self.repeats && r >= self.table.header_rows { self.table.header_rows } else { 0 };
        let height = self.table.rows[..header].iter().chain([&self.table.rows[r]]).map(|row| row.height).sum();
        self.flow.clear(height, self.table.edges[0], self.table.edges[self.table.edges.len() - 1]);
        self.start = self.flow.y;
        self.is_at_top = true;
        self.edges.push(self.flow.y);
        self.is_copy = true;
        for r in 0..header {
            self.start_cells(r);
            self.end_row(RowPart { row: r, is_start: true }, self.table.rows[r].height);
            self.end_cells(r);
        }
        self.is_copy = false;
        for cell in &mut open {
            cell.top = self.flow.y;
            cell.row = self.edges.len() - 1;
        }
        self.open = open;
    }

    /// Finds out where the rows on this page are that belong to an existing PDF, and what reaches over several of them.
    fn place_rows(&self, parts: &[RowPart], edges: &[f32]) -> Vec<PlacedRow> {
        let table = self.table;
        let place = |original: &Rc<OriginalRow>, rows: Range<usize>, is_start: bool, from_end: f32| PlacedRow {
            original: original.clone(),
            top: edges[rows.start],
            bottom: edges[rows.end],
            split: original.y + original.height - from_end.min(original.height / 2.0),
            is_start,
        };
        let mut placed = Vec::new();
        for (index, part) in parts.iter().enumerate() {
            let original = table.rows[part.row].original.as_ref();
            placed.extend(original.map(|original| place(original, index..index + 1, part.is_start, ROW_END)));
        }
        for span in &table.spans {
            let mut start = 0;
            for group in parts.chunk_by(|a, b| table.is_in(span, a.row) == table.is_in(span, b.row)) {
                let RowPart { row, is_start } = group[0];
                if table.is_in(span, row) {
                    let is_first = is_start && (row == 0 || !table.is_in(span, row - 1));
                    placed.push(place(span, start..start + group.len(), is_first, f32::INFINITY));
                }
                start += group.len();
            }
        }
        placed
    }

    /// Adds the backgrounds and borders of the rows on this page.
    fn finish_page(&mut self) {
        let edges = std::mem::take(&mut self.edges);
        let fragments = std::mem::take(&mut self.fragments);
        let parts = std::mem::take(&mut self.rows);
        let table = self.table;
        let placed = self.place_rows(&parts, &edges);
        self.flow.page().rows.extend(placed);
        let (columns, rows) = (table.edges.len() - 1, edges.len() - 1);
        let mut grid: Vec<Option<usize>> = vec![None; columns * rows];
        for (number, fragment) in fragments.iter().enumerate() {
            for row in fragment.rows.clone() {
                grid[row * columns..][fragment.cell.columns.clone()].fill(Some(number));
            }
        }
        // Which cell is at a place, if the place is in the table.
        let at = |row: Option<usize>, column: Option<usize>| {
            let (row, column) = (row.filter(|row| *row < rows)?, column.filter(|column| *column < columns)?);
            grid[row * columns + column]
        };
        let sheet = Sheet {
            story: self.flow.story,
            left: self.flow.area.left,
            columns: &table.edges,
            rows: &edges,
            page: self.flow.page(),
        };
        sheet.draw(at, |number| fragments[number].cell, table);
    }
}

/// The rows of a table on one page.
struct Sheet<'p> {
    story: Story,
    left: f32,
    columns: &'p [f32],
    rows: &'p [f32],
    page: &'p mut Page,
}

impl<'p> Sheet<'p> {
    fn draw<'t>(
        self,
        at: impl Fn(Option<usize>, Option<usize>) -> Option<usize>,
        cell: impl Fn(usize) -> &'t ShapedCell,
        table: &ShapedTable,
    ) {
        let Sheet { story, left, columns, rows, page } = self;
        let shaded = page.shading.len();
        let color_at = |r: usize, c: usize| at(Some(r), Some(c)).and_then(|number| cell(number).background);
        let area = |c: usize, from: usize, to: usize| Rect {
            x: left + columns[c],
            y: rows[from],
            width: columns[c + 1] - columns[c],
            height: rows[to] - rows[from],
        };
        for r in 0..rows.len() - 1 {
            for c in 0..columns.len() - 1 {
                if let Some(color) = color_at(r, c) {
                    page.shade(Fill { story, rect: area(c, r, r + 1), color });
                }
            }
        }
        page.join_shaded_rows(shaded);
        // Where the areas of two rows aren't equally wide, both are still there. Another one hides the line between them.
        for c in 0..columns.len() - 1 {
            join(
                rows.len() - 1,
                |r| color_at(r, c),
                |from, to, color| {
                    let fill = Fill { story, rect: area(c, from, to), color };
                    if to - from > 1 && !page.shading[shaded..].iter().any(|other| other.covers(&fill)) {
                        page.shade(fill);
                    }
                },
            );
        }

        let mut lines = Vec::new();
        for (r, y) in rows.iter().enumerate() {
            let usual = match table.borders {
                Borders::None => None,
                Borders::Rows => (r > 0).then_some(table.border),
                Borders::Grid => Some(table.border),
            };
            let line = |c: usize| {
                let (above, below) = (at(r.checked_sub(1), Some(c)), at(Some(r), Some(c)));
                border(above, below, |n| cell(n).borders.bottom, |n| cell(n).borders.top, usual)
            };
            join(columns.len() - 1, line, |from, to, Line { color, width }| {
                let x = left + columns[from] - width / 2.0;
                let rect = Rect { x, y: y - width / 2.0, width: columns[to] - columns[from] + width, height: width };
                lines.push(Fill { story, rect, color });
            });
        }
        let usual = (table.borders == Borders::Grid).then_some(table.border);
        for (c, x) in columns.iter().enumerate() {
            let line = |r: usize| {
                let (before, after) = (at(Some(r), c.checked_sub(1)), at(Some(r), Some(c)));
                border(before, after, |n| cell(n).borders.right, |n| cell(n).borders.left, usual)
            };
            join(rows.len() - 1, line, |from, to, Line { color, width }| {
                let (x, y) = (left + x - width / 2.0, rows[from] - width / 2.0);
                let rect = Rect { x, y, width, height: rows[to] - rows[from] + width };
                lines.push(Fill { story, rect, color });
            });
        }
        page.lines.append(&mut lines);
    }
}

/// The line between two cells. What one of them asks for goes before what's usual in the table. If both ask for
/// something, the wider line wins.
fn border(
    before: Option<usize>,
    after: Option<usize>,
    end: impl Fn(usize) -> Option<Line>,
    start: impl Fn(usize) -> Option<Line>,
    usual: Option<Line>,
) -> Option<Line> {
    if before == after {
        return None; // the inside of a merged cell, or outside of the table
    }
    let line = match (before.and_then(end), after.and_then(start)) {
        (Some(before), Some(after)) if before.width > after.width => Some(before),
        (_, Some(line)) | (Some(line), None) => Some(line),
        (None, None) => usual,
    };
    line.filter(|line| line.width > 0.0)
}

/// Finds neighbours with the same line or colour, so that they become one.
fn join<T: PartialEq>(count: usize, look: impl Fn(usize) -> Option<T>, mut add: impl FnMut(usize, usize, T)) {
    let mut from = 0;
    while from < count {
        let current = look(from);
        let to = (from + 1..count).find(|next| look(*next) != current).unwrap_or(count);
        if let Some(look) = current {
            add(from, to, look);
        }
        from = to;
    }
}
