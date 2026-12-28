//! Finds tables that have lines around their cells.

use super::drawn::{Drawn, Rule};
use super::tables::{Cell, Row, Table, split_rows};
use super::text::Text;
use hayro_interpret::kurbo::Rect;

/// Lines this close to each other are meant to touch.
const NEAR: f64 = 3.0;
/// Drawings can have far more lines than any table.
const MAX_LINES: usize = 3000;

/// Everything that is drawn at the same height, or at the same distance from the left.
struct Wall {
    at: f64,
    /// The parts that are drawn, from the start to the end.
    parts: Vec<(f64, f64)>,
}

impl Wall {
    fn covers(&self, from: f64, to: f64) -> bool {
        let covered = |(start, end): &(f64, f64)| (end.min(to) - start.max(from)).max(0.0);
        self.parts.iter().map(covered).sum::<f64>() > 0.8 * (to - from)
    }
}

/// Puts lines at about the same place together.
fn walls(mut lines: Vec<(f64, f64, f64)>) -> Vec<Wall> {
    lines.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut walls: Vec<(f64, Wall)> = Vec::new();
    for (at, from, to) in lines {
        match walls.last_mut().filter(|(first, wall)| at - wall.at < 3.6 && at - *first < 4.2) {
            Some((_, wall)) => {
                wall.at = at;
                wall.parts.push((from, to));
            }
            None => walls.push((at, Wall { at, parts: vec![(from, to)] })),
        }
    }
    let middle = |(first, mut wall): (f64, Wall)| {
        wall.at = first.midpoint(wall.at);
        wall.parts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f64, f64)> = Vec::new();
        for (from, to) in wall.parts {
            match merged.last_mut().filter(|last| from - last.1 < NEAR) {
                Some(last) => last.1 = last.1.max(to),
                None => merged.push((from, to)),
            }
        }
        Wall { at: wall.at, parts: merged }
    };
    walls.into_iter().map(middle).collect()
}

/// Lines that cross each other.
struct Lattice {
    /// From the top to the bottom, and from the left to the right.
    across: Vec<Wall>,
    down: Vec<Wall>,
}

fn lattices(drawn: &Drawn) -> Vec<Lattice> {
    let line = |rule: &Rule| (rule.at, rule.from, rule.to);
    let mut across: Vec<_> = drawn.across.iter().map(line).collect();
    let mut down: Vec<_> = drawn.down.iter().map(line).collect();
    for area in drawn.areas.iter().filter(|area| area.color.is_some_and(|color| color != [255; 3])) {
        let Rect { x0, y0, x1, y1 } = area.place;
        across.extend([(y0, x0, x1), (y1, x0, x1)]);
        down.extend([(x0, y0, y1), (x1, y0, y1)]);
    }
    if across.len() > MAX_LINES || down.len() > MAX_LINES {
        return Vec::new();
    }
    let (across, mut down) = (walls(across), walls(down));
    close_sides(&across, &mut down);
    let parts = |walls: &[Wall]| -> Vec<(usize, (f64, f64))> {
        walls.iter().enumerate().flat_map(|(i, wall)| wall.parts.iter().map(move |part| (i, *part))).collect()
    };
    let (across_parts, down_parts) = (parts(&across), parts(&down));
    // Everything that is connected gets the same number.
    let mut group: Vec<usize> = (0..across_parts.len() + down_parts.len()).collect();
    fn root(group: &mut [usize], mut i: usize) -> usize {
        while group[i] != i {
            group[i] = group[group[i]];
            i = group[i];
        }
        i
    }
    for (i, (wall, (from, to))) in across_parts.iter().enumerate() {
        let y = across[*wall].at;
        for (j, (other, (top, bottom))) in down_parts.iter().enumerate() {
            let x = down[*other].at;
            let is_touching = x > from - NEAR && x < to + NEAR && y > top - NEAR && y < bottom + NEAR;
            if is_touching {
                let (a, b) = (root(&mut group, i), root(&mut group, across_parts.len() + j));
                group[a] = b;
            }
        }
    }
    let mut roots: Vec<usize> = (0..group.len()).map(|i| root(&mut group, i)).collect();
    let of_parts = roots.clone();
    roots.sort_unstable();
    roots.dedup();
    let chosen = |walls: &[Wall], parts: &[(usize, (f64, f64))], offset: usize, wanted: usize| -> Vec<Wall> {
        let mut found: Vec<(usize, Wall)> = Vec::new();
        for (_, (wall, part)) in parts.iter().enumerate().filter(|(i, _)| of_parts[offset + i] == wanted) {
            match found.last_mut().filter(|last| last.0 == *wall) {
                Some(last) => last.1.parts.push(*part),
                None => found.push((*wall, Wall { at: walls[*wall].at, parts: vec![*part] })),
            }
        }
        found.into_iter().map(|(_, wall)| wall).collect()
    };
    let lattices = roots.into_iter().map(|wanted| Lattice {
        across: chosen(&across, &across_parts, 0, wanted),
        down: chosen(&down, &down_parts, across_parts.len(), wanted),
    });
    lattices.filter(|lattice| lattice.across.len() > 1 && lattice.down.len() > 2).collect()
}

/// Some tables have lines between their columns, but none on the left and right. There, the lines across end at the same
/// place.
fn close_sides(across: &[Wall], down: &mut Vec<Wall>) {
    let mut ends: Vec<(f64, f64)> = Vec::new();
    for wall in across {
        // Only lines that cross one which goes down.
        let crosses = |from: f64, to: f64| {
            let is_crossed = |other: &Wall| {
                let is_at = |part: &(f64, f64)| part.0 < wall.at + NEAR && part.1 > wall.at - NEAR;
                other.at > from + NEAR && other.at < to - NEAR && other.parts.iter().any(is_at)
            };
            down.iter().any(is_crossed)
        };
        let parts = wall.parts.iter().filter(|(from, to)| crosses(*from, *to));
        ends.extend(parts.flat_map(|(from, to)| [(*from, wall.at), (*to, wall.at)]));
    }
    ends.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
    let mut start = 0;
    while start < ends.len() {
        let x = ends[start].0;
        let end = start + ends[start..].iter().take_while(|(other, _)| other - x < 1.0).count();
        let is_closed = down.iter().any(|wall| (wall.at - x).abs() < NEAR + 1.0);
        if end - start > 2 && !is_closed {
            let heights = || ends[start..end].iter().map(|(_, y)| *y);
            let (top, bottom) = (heights().fold(f64::MAX, f64::min), heights().fold(f64::MIN, f64::max));
            down.push(Wall { at: x, parts: vec![(top, bottom)] });
        }
        start = end;
    }
    down.sort_by(|a, b| a.at.total_cmp(&b.at));
}

/// The tables with lines around their cells.
pub fn ruled_tables(text: &Text, drawn: &Drawn) -> Vec<Table> {
    let mut tables: Vec<Table> = lattices(drawn).iter().flat_map(|lattice| lattice.tables(text, drawn)).collect();
    // If there's a table in a cell of another one, its text belongs to that cell.
    tables.sort_by(|a, b| b.place.area().total_cmp(&a.place.area()));
    let mut is_taken = vec![false; text.segments.len()];
    tables.retain(|table| {
        let is_free = table.segments().all(|segment| !is_taken[segment]);
        table.segments().filter(|_| is_free).for_each(|segment| is_taken[segment] = true);
        is_free
    });
    tables
}

impl Lattice {
    fn tables(&self, text: &Text, drawn: &Drawn) -> Vec<Table> {
        // Which lines go down through each of the bands between the lines across.
        let bands: Vec<Vec<usize>> = self
            .across
            .windows(2)
            .map(|pair| {
                let (top, bottom) = (pair[0].at, pair[1].at);
                (0..self.down.len()).filter(|i| self.down[*i].covers(top, bottom)).collect()
            })
            .collect();
        let is_part = |a: &[usize], b: &[usize]| a.iter().all(|wall| b.contains(wall));
        let mut tables = Vec::new();
        let mut start = 0;
        while start < bands.len() {
            let mut main = bands[start].clone();
            let mut end = start + 1;
            if main.len() < 2 {
                start = end;
                continue;
            }
            while let Some(next) = bands.get(end).filter(|next| next.len() >= 2) {
                if is_part(&main, next) {
                    main.clone_from(next);
                } else if !is_part(next, &main) {
                    break;
                }
                end += 1;
            }
            // A title or some text in a box above or below isn't part of the table.
            let (mut first, mut last) = (start, end);
            while first < last && bands[first].len() < 3 {
                first += 1;
            }
            while last > first && bands[last - 1].len() < 3 {
                last -= 1;
            }
            if main.len() > 2 && last > first {
                tables.extend(self.table(first, &bands[first..last], &main, text, drawn));
            }
            start = end;
        }
        tables
    }

    fn table(&self, first: usize, bands: &[Vec<usize>], main: &[usize], text: &Text, drawn: &Drawn) -> Option<Table> {
        let edges: Vec<f64> = main.iter().map(|wall| self.down[*wall].at).collect();
        let (left, right) = (edges[0], edges[edges.len() - 1]);
        let mut rows: Vec<Row> = Vec::new();
        // For each column, the row and cell that still go on.
        let mut open: Vec<Option<(usize, usize)>> = vec![None; edges.len() - 1];
        for (band, walls) in bands.iter().enumerate() {
            let (top, bottom) = (self.across[first + band].at, self.across[first + band + 1].at);
            let mut cells: Vec<Cell> = Vec::new();
            let mut column = 0;
            while column + 1 < edges.len() {
                let mut end = column + 1;
                while end + 1 < edges.len() && !walls.contains(&main[end]) {
                    end += 1;
                }
                let is_open = !self.across[first + band].covers(edges[column], edges[end]);
                let above = open[column].filter(|(row, cell)| {
                    let above: &Cell = &rows[*row].cells[*cell];
                    is_open && above.column == column && above.colspan == end - column
                });
                open[column + 1..end].fill(None);
                match above {
                    Some((row, cell)) => rows[row].cells[cell].rowspan += 1,
                    None => {
                        open[column] = Some((band, cells.len()));
                        cells.push(Cell::new(column, end - column));
                    }
                }
                column = end;
            }
            rows.push(Row { top, bottom, cells });
        }
        join_undivided(&mut rows);

        let place = Rect::new(left, rows[0].top, right, rows[rows.len() - 1].bottom);
        let ends = (left, right);
        let mut table = Table { place, edges, ends, aligns: Vec::new(), is_open: false, rows, header_rows: 0 };
        let mut total = 0;
        let mut misplaced = 0;
        for (index, segment) in text.segments.iter().enumerate() {
            let y = segment.y - 0.3 * segment.size;
            if y < place.y0 || y > place.y1 || segment.center() < left || segment.center() > right {
                continue;
            }
            total += 1;
            match table.cell_at(segment.center(), y) {
                Some((x0, x1, cell)) => {
                    cell.segments.push(index);
                    let is_outside = segment.x0 < x0 - 0.5 * segment.size || segment.x1 > x1 + 0.5 * segment.size;
                    misplaced += usize::from(is_outside);
                }
                None => misplaced += 1,
            }
        }
        if misplaced * 8 > total || total < 2 {
            return None;
        }
        split_rows(&mut table, text, drawn);
        Some(table).filter(|table| table.is_sensible(text))
    }
}

/// If a line isn't there for any of the columns, the rows above and below are the same row.
fn join_undivided(rows: &mut Vec<Row>) {
    let mut i = 0;
    while i + 1 < rows.len() {
        if !rows[i + 1].cells.is_empty() {
            i += 1;
            continue;
        }
        let next = rows.remove(i + 1);
        rows[i].bottom = next.bottom;
        for (j, row) in rows[..=i].iter_mut().enumerate() {
            for cell in &mut row.cells {
                if j + cell.rowspan > i + 1 {
                    cell.rowspan -= 1;
                }
            }
        }
    }
}
