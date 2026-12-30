//! Tabs: gaps after which the text of a line goes on at a certain place.
//!
//! The text library doesn't know them. To it, a tab is an object in the text, as an image is, and somebody has to say how
//! wide it is. That depends on what else is on the line, and what is on the line depends on how wide it is. So lines are
//! broken again and again until everything fits together.

use super::text::{Brush, Line};
use crate::content::Stops;
use parley::layout::LineBreakData;
use parley::{Alignment, BreakLines, InlineBox, Layout, VerticalAlign, YieldData};
use std::ops::Range;

/// In ordinary text, tabs lead to multiples of this distance from the edge, as in Word, and leave at least such a gap.
const DISTANCE: f32 = 36.0;
const LEAST_GAP: f32 = 3.0;
/// How close the parts of a header can come to each other.
const BETWEEN_PARTS: f32 = 6.0;
/// The text after a tab ends this much before the end of the line. Otherwise rounding could move it to the next one.
const SLACK: f32 = 0.02;
/// A line is right as soon as those before it are, so this is only too little for a long paragraph full of tabs.
const MOST_ROUNDS: usize = 40;
/// The boxes of tabs in the layout have this number, plus the number of other tabs before it on the same line of the
/// template. All others have lower ones.
const FIRST_BOX: u64 = 1 << 32;

/// Where the tabs of a paragraph lead to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Tabs {
    pub stops: Stops,
    /// How wide the space for the paragraph is, and how wide it is without the paragraph's indents.
    pub width: f32,
    pub inner: f32,
    /// The indent on the side where lines start.
    pub indent: f32,
    pub is_justified: bool,
}

/// The box of a tab at this place in the text, as long as nobody knows how wide it is.
pub fn new_box(index: usize, before: usize) -> InlineBox {
    let vertical_align = VerticalAlign::BASELINE;
    InlineBox { id: FIRST_BOX + before as u64, index, width: 0.0, height: 0.0, baseline: Some(0.0), vertical_align }
}

/// Breaks a paragraph into lines of the same width. `with_tabs` is as in [`settle`].
pub fn break_lines(layout: &mut Layout<Brush>, width: f32, with_tabs: &[bool]) {
    let mut breaker = layout.break_lines();
    breaker.state_mut().set_layout_max_advance(width);
    breaker.state_mut().set_line_max_advance(width);
    let mut with_tabs = with_tabs.iter();
    while break_line(&mut breaker, with_tabs.next() == Some(&true)).is_some() {}
}

/// Breaks the next line. One with tabs isn't justified, because they say exactly where its text is.
pub fn break_line(breaker: &mut BreakLines<Brush>, has_tabs: bool) -> Option<LineBreakData> {
    let Some(YieldData::LineBreak(line)) = breaker.break_next() else { return None };
    if has_tabs {
        // It counts as full.
        breaker.set_prior_line_width(line.metrics.indent + line.metrics.advance - line.metrics.hanging_advance - 1.0);
    }
    Some(line)
}

/// The parts of a header that stay on one line together with the tab in front of them, because they aren't wider than
/// `room`. The last letter of each part isn't in there: it says whether the line can end after it.
pub fn together(layout: &mut Layout<Brush>, text: &str, room: f32) -> Vec<Range<usize>> {
    let tabs: Vec<usize> = layout.inline_boxes().filter(|found| found.id >= FIRST_BOX).map(|tab| tab.index).collect();
    // Where each part ends in the text, how wide it is, and where its last letter starts.
    let parts = tabs.iter().enumerate().map(|(number, tab)| {
        let part = &text[*tab..tabs.get(number + 1).copied().unwrap_or(text.len())];
        (tab + part.split('\n').next().unwrap_or(part).trim_end().len(), 0.0, 0)
    });
    let mut parts: Vec<(usize, f32, usize)> = parts.collect();
    layout.break_all_lines(None);
    for cluster in layout.lines().flat_map(|line| line.runs()).flat_map(|run| run.clusters()) {
        let at = cluster.text_range().start;
        let number = tabs.partition_point(|tab| *tab < at);
        let Some((end, width, last)) = number.checked_sub(1).map(|number| &mut parts[number]) else { continue };
        if at < *end {
            *width += cluster.advance();
            // Letters that the font has joined are one to the text library.
            *last = if cluster.is_ligature_continuation() { *last } else { at.max(*last) };
        }
    }
    let fitting = tabs.into_iter().zip(parts).filter(|(_, (_, width, last))| *last > 0 && *width <= room);
    fitting.map(|(tab, (.., last))| tab..last).collect()
}

/// Breaks a paragraph into lines, as often as its tabs need it. `break_lines` does that once. It gets to know which lines
/// have tabs as soon as that matters, and returns `None` if the paragraph can't be here.
pub fn settle<T>(
    tabs: Option<Tabs>,
    layout: &mut Layout<Brush>,
    mut break_lines: impl FnMut(&mut Layout<Brush>, &[bool]) -> Option<(Vec<Line>, T)>,
) -> Option<(Vec<Line>, T)> {
    let Some(tabs) = tabs else { return break_lines(layout, &[]) };
    let count = layout.inline_boxes().len();
    for number in 0..count {
        layout.edit_inline_box(number, |found| {
            if found.id >= FIRST_BOX {
                found.width = tabs.at_first();
            }
        });
    }
    if tabs.is_justified {
        layout.set_alignment(Alignment::Start, Default::default());
    }
    let mut round = 0;
    let (mut lines, mut other) = loop {
        let result = break_lines(layout, &[])?;
        round += 1;
        if round == MOST_ROUNDS || !tabs.fit(layout, &result.0) {
            break result;
        }
    };
    let with_tabs: Vec<bool> = layout.lines().map(|line| has_tabs(layout, &line)).collect();
    if tabs.is_justified {
        layout.set_alignment(Alignment::Justify, Default::default());
        (lines, other) = break_lines(layout, &with_tabs)?;
    }
    // Whatever the alignment is, lines with tabs start where lines usually do.
    for ((place, line), _) in lines.iter_mut().zip(layout.lines()).zip(with_tabs).filter(|(_, has_tabs)| *has_tabs) {
        let metrics = line.metrics();
        place.start = match layout.is_rtl() {
            true => place.right - metrics.indent - metrics.advance,
            false => place.left + metrics.indent,
        };
    }
    Some((lines, other))
}

impl Tabs {
    /// How wide a tab is as long as nobody knows what else is on its line.
    fn at_first(&self) -> f32 {
        match self.stops {
            Stops::Even => 0.0,
            Stops::MiddleAndEnd => BETWEEN_PARTS,
        }
    }

    /// Makes the tabs as wide as they should be with these lines. Returns whether that is something new.
    fn fit(&self, layout: &mut Layout<Brush>, lines: &[Line]) -> bool {
        let is_rtl = layout.is_rtl();
        let boxes: Vec<(usize, u64, f32)> =
            layout.inline_boxes().map(|found| (found.index, found.id, found.width)).collect();
        let mut changed = Vec::new();
        // Tabs that lead to the end of a line leave no room for anything else. So if a line changes, the tabs after it have to
        // start again: some of what comes after them could be further up now.
        let mut is_right = true;
        for (line, place) in layout.lines().zip(lines) {
            // The tabs in the order in which people read them, and how wide the text before, between and after them is.
            let mut tabs = Vec::new();
            let mut widths = vec![0.0];
            let mut runs: Vec<_> = line.runs().collect();
            if is_rtl {
                runs.reverse();
            }
            for run in runs {
                match boxes.binary_search_by_key(&run.text_range().start, |(index, ..)| *index) {
                    Ok(number) if boxes[number].1 >= FIRST_BOX => {
                        tabs.push(number);
                        widths.push(0.0);
                    }
                    _ => widths[tabs.len()] += run.advance(),
                }
            }
            if tabs.is_empty() {
                continue;
            }
            widths[tabs.len()] -= line.metrics().hanging_advance;

            // Everything counts from the edge of the space for the paragraph, in the direction of the text.
            let start = self.indent + if is_rtl { self.inner - place.right } else { place.left };
            let end = start + place.right - place.left - SLACK;
            // This is never more than what the line was broken with, so whatever is on it will still fit.
            let gap = |number: usize| {
                let has_text_before = widths[..=number].iter().any(|width| *width > 0.0);
                let is_last_before_text = widths[number + 1] > 0.0 || number + 1 == tabs.len();
                if has_text_before && is_last_before_text { BETWEEN_PARTS } else { 0.0 }
            };
            let mut rest: f32 = (0..tabs.len()).map(|number| gap(number) + widths[number + 1]).sum();
            let mut at = start + line.metrics().indent + widths[0];
            for (number, tab) in tabs.iter().enumerate() {
                let (_, id, old) = boxes[*tab];
                let width = widths[number + 1];
                rest -= gap(number) + width;
                let next = match self.stops {
                    Stops::Even => self.next_stop(at).min(end).max(at),
                    Stops::MiddleAndEnd => {
                        let latest = end - rest - width;
                        let best = match id - FIRST_BOX {
                            0 => (self.width - width) / 2.0,
                            1 => latest,
                            _ => at,
                        };
                        best.min(latest).max(at + gap(number))
                    }
                };
                let new = if is_right || self.stops == Stops::Even { next - at } else { self.at_first() };
                if new != old {
                    changed.push((*tab, new));
                }
                at = next + width;
            }
            is_right = changed.is_empty();
        }
        for (tab, width) in &changed {
            layout.edit_inline_box(*tab, |tab| tab.width = *width);
        }
        !changed.is_empty()
    }

    fn next_stop(&self, at: f32) -> f32 {
        if at + 1.0 <= self.indent {
            // The first line starts further out than the others. Then its text goes on where they start.
            return self.indent;
        }
        (((at + LEAST_GAP) / DISTANCE).floor() + 1.0) * DISTANCE
    }
}

fn has_tabs(layout: &Layout<Brush>, line: &parley::Line<Brush>) -> bool {
    let text = line.text_range();
    layout.inline_boxes().any(|found| found.id >= FIRST_BOX && text.contains(&found.index))
}
