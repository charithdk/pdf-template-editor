//! Lines and areas that are drawn on a page, which say a lot about how its text belongs together.

use crate::content::{Content, Kind, Path, rects};
use hayro_interpret::kurbo::{BezPath, PathEl, Point, Rect};

/// Anything thinner than this is a line, even if the page fills a rectangle.
const LINE: f64 = 2.6;

/// A straight line from left to right, or from top to bottom.
#[derive(Debug, Clone, Copy)]
pub struct Rule {
    pub atom: usize,
    /// The position across: how far down the page a line from left to right is.
    pub at: f64,
    pub from: f64,
    pub to: f64,
    pub width: f64,
}

/// A filled rectangle.
#[derive(Debug, Clone, Copy)]
pub struct Area {
    pub atom: usize,
    /// From the top left corner of the page, like everything here.
    pub place: Rect,
    pub color: Option<[u8; 3]>,
}

#[derive(Default)]
pub struct Drawn {
    /// From left to right, from the top of the page to its bottom.
    pub across: Vec<Rule>,
    /// From top to bottom, from the left side of the page to its right.
    pub down: Vec<Rule>,
    pub areas: Vec<Area>,
    /// Like `across`, but parts that go on at the same height are one line. Tables often have one for each column.
    pub long: Vec<Rule>,
}

impl Drawn {
    pub fn new(content: &Content, colors: &dyn Fn(usize) -> Option<[u8; 3]>, size: [f64; 2]) -> Self {
        let mut drawn = Drawn::default();
        for (atom, item) in content.atoms.iter().enumerate() {
            if let (Kind::Path(path), false) = (&item.kind, item.hidden) {
                drawn.path(atom, path, item.bounds, colors(atom), size);
            }
        }
        drawn.across.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
        drawn.down.sort_by(|a, b| a.at.total_cmp(&b.at).then(a.from.total_cmp(&b.from)));
        drawn.long = long(&drawn.across);
        drawn
    }

    fn path(&mut self, atom: usize, path: &Path, shown: Rect, color: Option<[u8; 3]>, [_, height]: [f64; 2]) {
        let upside_down = |rect: Rect| Rect::new(rect.x0, height - rect.y1, rect.x1, height - rect.y0);
        // What is cut off doesn't count.
        let shown = upside_down(shown).inflate(0.01, 0.01);
        if path.fill.is_some()
            && let Some(rects) = rects(&path.path)
        {
            for rect in rects.into_iter().map(upside_down) {
                let rect = rect.intersect(shown);
                if rect.width() < 0.0 || rect.height() < 0.0 {
                    continue;
                }
                match (rect.width() < LINE, rect.height() < LINE) {
                    (true, true) => {}
                    (false, true) => self.across.push(Rule {
                        atom,
                        at: rect.center().y,
                        from: rect.x0,
                        to: rect.x1,
                        width: rect.height(),
                    }),
                    (true, false) => self.down.push(Rule {
                        atom,
                        at: rect.center().x,
                        from: rect.y0,
                        to: rect.y1,
                        width: rect.width(),
                    }),
                    (false, false) => self.areas.push(Area { atom, place: rect, color }),
                }
            }
        }
        if let Some(width) = path.stroke {
            for (a, b) in straight(&path.path) {
                let (a, b) = (Point::new(a.x, height - a.y), Point::new(b.x, height - b.y));
                let (from, to) = (Point::new(a.x.min(b.x), a.y.min(b.y)), Point::new(a.x.max(b.x), a.y.max(b.y)));
                if to.y - from.y < 0.5 && to.x - from.x >= LINE {
                    let (start, end) = (from.x.max(shown.x0), to.x.min(shown.x1));
                    self.across.push(Rule { atom, at: from.y.midpoint(to.y), from: start, to: end, width });
                } else if to.x - from.x < 0.5 && to.y - from.y >= LINE {
                    let (start, end) = (from.y.max(shown.y0), to.y.min(shown.y1));
                    self.down.push(Rule { atom, at: from.x.midpoint(to.x), from: start, to: end, width });
                }
            }
        }
    }

    /// Whether a line runs down between two places on a line of text.
    pub fn separates_words(&self, from: f64, to: f64, baseline: f64, size: f64) -> bool {
        let first = self.down.partition_point(|rule| rule.at < from - 0.12 * size);
        let near = self.down[first..].iter().take_while(|rule| rule.at <= to + 0.12 * size);
        near.into_iter().any(|rule| rule.from < baseline - 0.25 * size && rule.to > baseline - 0.35 * size)
    }

    /// Whether a line runs across between two lines of text, all the way along both.
    pub fn separates_lines(&self, top: f64, bottom: f64, from: f64, to: f64) -> bool {
        let first = self.across.partition_point(|rule| rule.at < top);
        let near = self.across[first..].iter().take_while(|rule| rule.at <= bottom);
        let middle = from.midpoint(to);
        // Lines are often drawn in parts, one for each column.
        let covered = near.filter(|rule| rule.from < to && rule.to > from).map(|rule| (rule.from, rule.to));
        let all = covered.reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
        all.is_some_and(|(start, end)| start <= middle && end >= middle && end - start > 0.75 * (to - from))
    }
}

fn long(across: &[Rule]) -> Vec<Rule> {
    let mut long: Vec<Rule> = Vec::new();
    let mut start = 0;
    while start < across.len() {
        let end = start + across[start..].iter().take_while(|rule| rule.at < across[start].at + 0.8).count();
        let mut parts = across[start..end].to_vec();
        parts.sort_by(|a, b| a.from.total_cmp(&b.from));
        let first = long.len();
        for part in parts {
            match long[first..].last_mut().filter(|last| part.from < last.to + 3.0) {
                Some(last) => last.to = last.to.max(part.to),
                None => long.push(part),
            }
        }
        start = end;
    }
    long
}

/// The straight parts of a path.
fn straight(path: &BezPath) -> Vec<(Point, Point)> {
    let mut parts = Vec::new();
    let (mut start, mut last) = (Point::ZERO, Point::ZERO);
    for element in path.elements() {
        match *element {
            PathEl::MoveTo(point) => {
                start = point;
                last = point;
            }
            PathEl::LineTo(point) => {
                parts.push((last, point));
                last = point;
            }
            PathEl::QuadTo(_, point) | PathEl::CurveTo(_, _, point) => last = point,
            PathEl::ClosePath => {
                parts.push((last, start));
                last = start;
            }
        }
        if parts.len() > 5000 {
            break;
        }
    }
    parts
}
