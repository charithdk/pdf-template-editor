//! Looks at every letter on finished pages: whether a font has it, and whether people can tell it from what is behind it.

use super::contrast::{can_be_scanned, contrast, needed};
use super::places::Places;
use crate::barcodes::BarcodeKind;
use crate::content::{ObjectKind, PictureKind};
use crate::error::Problem;
use crate::fonts::Fonts;
use crate::layout::Pages;
use crate::layout::page::{Page, PlacedText, Rect, Story};
use crate::layout::pictures::Caption;
use crate::layout::shapes;
use crate::layout::text::{Cluster, LineGlyphs, Piece, TextBlock, is_private};
use crate::template::{Barcode, Block, Color, ShapeKind};
use std::collections::BTreeSet;

const WHITE: Color = Color([0xFF; 3]);
/// About the middle of small letters, as a share of the size of the text.
const MIDDLE: f32 = 0.25;
/// Longer texts are cut off where somebody quotes them.
const MAX_QUOTE: usize = 40;

/// Something wrong with a piece of text.
#[derive(Clone, PartialEq)]
pub enum Flaw<'a> {
    /// No font has some of its letters, which are in the template itself or only in the sample data.
    MissingLetters { is_sample: bool },
    /// It means nothing without its font, as in fonts that are full of icons.
    PrivateSigns { font: String },
    /// It's hard to see.
    Faint { color: Color, ground: Color, needed: f64, style: Option<&'a str> },
}

/// The same flaw in one or more places.
pub struct Found<'a> {
    pub flaw: Flaw<'a>,
    /// The text in the first place.
    pub quote: String,
    /// The letters that it's about, if it isn't about whole texts.
    pub letters: Vec<String>,
    pub spots: BTreeSet<Spot>,
}

/// A place in the template, by its number in the layout. The order is that of the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Spot {
    story: usize,
    part: Part,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Part {
    /// A paragraph, and which piece of its content.
    Paragraph(usize, Option<usize>),
    Object(usize),
}

/// Something that text can be in front of. Without a colour, nobody knows what it looks like, as with a photo.
struct Area {
    rect: Rect,
    shape: ShapeKind,
    color: Option<Color>,
}

pub struct PageCheck<'a> {
    pub fonts: &'a Fonts,
    /// The parts of every story, by the number of the story.
    pub places: &'a [Places<'a>],
    pub found: Vec<Found<'a>>,
    /// What's wrong with a single barcode or field.
    pub problems: Vec<Problem>,
    /// The styles whose colour can be seen well somewhere.
    pub clear_styles: BTreeSet<&'a str>,
}

impl<'a> PageCheck<'a> {
    pub fn new(fonts: &'a Fonts, places: &'a [Places<'a>]) -> Self {
        let (found, problems, clear_styles) = Default::default();
        PageCheck { fonts, places, found, problems, clear_styles }
    }

    pub fn run(&mut self, pages: &Pages, missing: &[Page]) {
        // Most headers and footers are the same on many pages.
        let mut known = BTreeSet::new();
        let all = pages.pages.iter().map(|sheet| vec![&sheet.furniture, &sheet.body]);
        for layers in all.chain(missing.iter().map(|furniture| vec![furniture])) {
            let mut areas = Vec::new();
            if layers.iter().any(|page| page.pdf.is_some()) {
                areas.push(Area::unknown());
            }
            for page in layers {
                let mut is_new =
                    |text: &PlacedText| !text.repeated && (text.story == Story::Body || known.insert(text.block.id));
                let texts: Vec<&PlacedText> = page.text.iter().filter(|text| is_new(text)).collect();
                // In the order in which a page is painted.
                self.objects(page, &texts, true, &mut areas);
                areas.extend(page.shading.iter().map(|fill| Area::of(fill.rect, Some(fill.color))));
                self.texts(&texts, None, &mut areas);
                self.objects(page, &texts, false, &mut areas);
            }
        }
    }

    /// Where something is in the template.
    pub fn path(&self, spot: Spot) -> String {
        let places = &self.places[spot.story];
        let path = match spot.part {
            Part::Paragraph(index, piece) => places.paragraphs.get(index).map(|place| match piece {
                Some(piece) => format!("{}.content[{piece}]", place.path),
                None => place.path.clone(),
            }),
            Part::Object(index) => places.objects.get(index).map(|place| place.path.clone()),
        };
        path.unwrap_or_default()
    }

    fn objects(&mut self, page: &Page, texts: &[&PlacedText], is_behind: bool, areas: &mut Vec<Area>) {
        for (number, placed) in page.objects.iter().enumerate().filter(|(_, object)| object.is_behind() == is_behind) {
            let (rect, story) = (placed.rect, placed.story as usize);
            match &placed.object.kind {
                ObjectKind::Shape { shape, fill, .. } => {
                    let color = fill.filter(|_| shape.has_inside());
                    areas.extend(color.map(|color| Area { rect, shape: *shape, color: Some(color) }));
                }
                ObjectKind::Picture(kind) => {
                    let spot = Spot { story, part: Part::Object(placed.index) };
                    self.picture(kind, placed.object.caption.as_ref(), rect, spot, areas);
                }
            }
            if is_behind && placed.story != Story::Body {
                // A watermark is faint on purpose.
                self.texts(texts, Some(number), &mut vec![Area::unknown()]);
            } else {
                self.texts(texts, Some(number), areas);
            }
        }
    }

    /// The text of the page itself, or in one text box.
    fn texts(&mut self, texts: &[&PlacedText], container: Option<usize>, areas: &mut Vec<Area>) {
        for placed in texts.iter().filter(|placed| placed.container == container) {
            let story = placed.story as usize;
            let paragraph = self.places[story].paragraphs.get(placed.index).map(|place| place.item);
            let spot = |piece: Option<usize>| Spot { story, part: Part::Paragraph(placed.index, piece) };
            let style = paragraph.map(|paragraph| &*paragraph.style);
            let pieces = paragraph.map_or(&[][..], |paragraph| &paragraph.content);
            let has_own_color = |piece: usize| pieces.get(piece).is_none_or(|piece| piece.color.is_some());
            if let Some(label) = &placed.label {
                // It looks like the text if all of the text looks the same.
                let is_own = !pieces.is_empty() && pieces.iter().all(|piece| piece.color.is_some());
                let line = label.block.glyphs(self.fonts, 0);
                let owner = |_| (spot(None), style.filter(|_| !is_own));
                self.line(&label.block, &line, [label.x, label.y], areas, owner);
            }
            for line in placed.new_lines().flatten() {
                let glyphs = placed.block.glyphs(self.fonts, line);
                let origin = [placed.x, placed.top()];
                self.line(&placed.block, &glyphs, origin, areas, |run| {
                    (spot(Some(run)), style.filter(|_| !has_own_color(run)))
                });
                for cluster in glyphs.clusters.iter().filter(|cluster| cluster.is_picture) {
                    let Some(picture) = placed.block.picture(cluster.brush) else { continue };
                    let rect = placed.picture_place(&glyphs, cluster, picture);
                    let spot = spot(piece_of(&placed.block, cluster).map(|piece| piece.run));
                    self.picture(&picture.kind, picture.caption.as_ref(), rect, spot, areas);
                }
            }
        }
    }

    fn picture(
        &mut self,
        kind: &PictureKind,
        caption: Option<&Caption>,
        rect: Rect,
        spot: Spot,
        areas: &mut Vec<Area>,
    ) {
        match kind {
            PictureKind::Image(_) => areas.push(Area::of(rect, None)),
            PictureKind::Barcode(printed) => {
                let barcode = self.barcode(spot);
                if let Some(problem) = &printed.problem {
                    let has_inputs = |barcode: &Barcode| barcode.content.0.iter().any(|part| part.variable.is_some());
                    let message =
                        if barcode.is_some_and(has_inputs) { with_the_sample(problem) } else { problem.clone() };
                    self.problems.push(Problem::new(self.path(spot), "bad-barcode", message));
                }
                let is_qr = barcode.is_some_and(|barcode| barcode.kind == BarcodeKind::Qr);
                let points = [0.02, 0.5, 0.98].map(|share| (rect.x + share * rect.width, rect.y + share * rect.height));
                let mut grounds = points.into_iter().filter_map(|(x, y)| ground(areas, x, y));
                if grounds.any(|ground| !can_be_scanned(printed.color, ground, !is_qr)) {
                    let message = if is_qr {
                        "The QR code is hard to scan. Its squares have to be much darker than what is behind them"
                    } else {
                        "The barcode is hard to scan. Its bars have to be much darker than what is behind them, also in the red light that many scanners use"
                    };
                    self.problems.push(Problem::new(self.path(spot), "hard-to-scan", message));
                    return;
                }
            }
            PictureKind::Field(field) => {
                if let Some(problem) = &field.problem {
                    self.problems.push(Problem::new(self.path(spot), "bad-value", with_the_sample(problem)));
                }
                areas.extend(field.fill.map(|fill| Area::of(rect, Some(fill))));
            }
        }
        if let Some(Caption { block, x, y }) = caption {
            for line in 0..block.lines.len() {
                let glyphs = block.glyphs(self.fonts, line);
                self.line(block, &glyphs, [rect.x + x, rect.y + y], areas, |_| (spot, None));
            }
        }
    }

    /// The barcode that is there in the template.
    fn barcode(&self, spot: Spot) -> Option<&'a Barcode> {
        let places = &self.places[spot.story];
        match spot.part {
            Part::Object(index) => match places.objects.get(index)?.item {
                Block::Barcode(barcode, _) => Some(barcode),
                _ => None,
            },
            Part::Paragraph(index, piece) => places.paragraphs.get(index)?.item.content.get(piece?)?.barcode.as_ref(),
        }
    }

    /// Looks at the letters of a line. `owner` says for each run of the text where it is, and which style it has its
    /// colour from, if that isn't its own.
    fn line(
        &mut self,
        block: &TextBlock,
        line: &LineGlyphs,
        [left, top]: [f32; 2],
        areas: &[Area],
        owner: impl Fn(usize) -> (Spot, Option<&'a str>),
    ) {
        let same = |a: &Cluster, b: &Cluster| {
            let [one, other] = [a, b].map(|cluster| piece_of(block, cluster).map(|piece| piece.start));
            (a.brush, a.size, a.face, a.is_picture, one) == (b.brush, b.size, b.face, b.is_picture, other)
        };
        for stretch in line.clusters.chunk_by(same).filter(|stretch| !stretch[0].is_picture) {
            let Some(piece) = piece_of(block, &stretch[0]) else { continue };
            let (spot, style) = owner(piece.run);
            let mut visible = stretch.iter().filter(|cluster| !cluster.is_space && !cluster.is_line_break);
            let Some(first) = visible.next() else { continue };
            let last = visible.next_back().unwrap_or(first);
            let letters = || first.text.start.min(last.text.start)..first.text.end.max(last.text.end);
            let quote = || shortened(&block.text[letters()]);

            let face = &self.fonts.face(first.face).info;
            for cluster in stretch.iter().filter(|cluster| !cluster.is_line_break) {
                let letter = &block.text[cluster.text.clone()];
                if line.is_missing(cluster) {
                    let is_sample = piece.path.is_some();
                    self.add(Flaw::MissingLetters { is_sample }, spot, quote).push(letter.into());
                } else if letter.contains(is_private) {
                    self.add(Flaw::PrivateSigns { font: face.family.clone() }, spot, quote).push(letter.into());
                }
            }

            let needed = needed(first.size, face.bold);
            let color = Color(first.brush.color);
            let y = top + line.baseline - first.brush.raise - MIDDLE * first.size;
            let (start, end) = (left + first.x, left + last.x + last.width);
            let grounds = [start + 0.5, (start + end) / 2.0, end - 0.5].into_iter().filter_map(|x| {
                let highlight = first.brush.highlight.map(Color);
                highlight.or_else(|| ground(areas, x, y))
            });
            let grounds = grounds.map(|ground| (ground, contrast(color, ground)));
            let Some((ground, lowest)) = grounds.min_by(|(_, a), (_, b)| a.total_cmp(b)) else { continue };
            if lowest < needed {
                self.add(Flaw::Faint { color, ground, needed, style }, spot, quote);
            } else {
                self.clear_styles.extend(style);
            }
        }
    }

    /// Returns the letters that the flaw is about, so that one more can be added.
    fn add(&mut self, flaw: Flaw<'a>, spot: Spot, quote: impl Fn() -> String) -> &mut Vec<String> {
        let known = self.found.iter().position(|found| found.flaw == flaw);
        let index = known.unwrap_or(self.found.len());
        if known.is_none() {
            self.found.push(Found { flaw, quote: String::new(), letters: Vec::new(), spots: BTreeSet::new() });
        }
        let found = &mut self.found[index];
        if found.spots.first().is_none_or(|first| spot < *first) {
            found.quote = quote();
        }
        found.spots.insert(spot);
        &mut found.letters
    }
}

impl Area {
    fn of(rect: Rect, color: Option<Color>) -> Area {
        Area { rect, shape: ShapeKind::Rectangle, color }
    }

    /// Everywhere.
    fn unknown() -> Area {
        Area::of(Rect { x: f32::MIN, y: f32::MIN, width: f32::INFINITY, height: f32::INFINITY }, None)
    }
}

/// The colour behind a point, or `None` if nobody knows it.
fn ground(areas: &[Area], x: f32, y: f32) -> Option<Color> {
    let area = areas.iter().rev().find(|area| shapes::contains(area.shape, area.rect, x, y));
    area.map_or(Some(WHITE), |area| area.color)
}

/// Which piece of a text a letter belongs to.
fn piece_of<'b>(block: &'b TextBlock, cluster: &Cluster) -> Option<&'b Piece> {
    block.pieces.get(block.pieces.partition_point(|piece| piece.bytes.end <= cluster.text.start))
}

fn with_the_sample(problem: &str) -> String {
    format!("{problem}. That is because of the sample data")
}

fn shortened(text: &str) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    match text.char_indices().nth(MAX_QUOTE) {
        Some((end, _)) => format!("{}…", text[..end].trim_end()),
        None => text,
    }
}
