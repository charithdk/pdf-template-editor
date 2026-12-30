//! Draws the pages. Everything on them either belongs to a tag, or is marked as something that screen readers skip.

use crate::content::{FormField, ObjectKind, PictureKind};
use crate::existing::ExistingPdfs;
use crate::fonts::Fonts;
use crate::images::AllImages;
use crate::layout::flow::SLACK;
use crate::layout::page::{Page, PlacedObject, PlacedText, Rect, Story};
use crate::layout::pictures::{self, Caption, bars};
use crate::layout::shapes::{Outline, Step};
use crate::layout::text::{Cluster, LineGlyphs, PieceKind, TextBlock};
use crate::pdf::existing::Copies;
use crate::pdf::fonts::UsedFonts;
use crate::pdf::forms::Forms;
use crate::pdf::images::UsedImages;
use crate::pdf::objects::{compressed, dict, name, push_numbers, real, text};
use crate::pdf::tags::Tags;
use crate::pdf::words::Spot;
use crate::template::{Color, Line, page_link};
use lopdf::{Document, Object, ObjectId, StringFormat};
use std::rc::Rc;

pub struct Writer<'a> {
    pub doc: Document,
    pub fonts: &'a Fonts,
    pub images: AllImages<'a>,
    pub pdfs: &'a ExistingPdfs,
    /// The fonts and images that all pages share.
    pub resources: ObjectId,
    pub used_fonts: UsedFonts,
    pub used_images: UsedImages,
    pub forms: Forms,
    pub copies: Copies,
    /// Files with pages of existing PDFs have none, because nothing is known about the meaning of what's on those.
    pub tags: Option<Tags>,
    pub missing: Vec<Missing>,
    /// What's wrong with images and existing PDFs that turned out to be damaged.
    pub damaged: Vec<String>,
}

/// Something that no font has a glyph for.
#[derive(PartialEq)]
pub struct Missing {
    /// Where it is in the data, or `None` if the template itself contains it.
    pub path: Option<Rc<str>>,
    pub letter: String,
}

/// A page while it is being written.
pub struct Sheet {
    pub id: ObjectId,
    pub height: f32,
    pub content: String,
    /// For each piece of marked text, the tag it belongs to. `None` if the file has no tags.
    marks: Option<Vec<Object>>,
    pub annotations: Vec<Object>,
    /// The existing PDF that links to other pages mean.
    pub file: Option<String>,
}

const LAYOUT: &str = "/Artifact <</Type /Layout>> BDC\n";

/// What a piece of a paragraph is: ordinary text, a link or a picture, all by their numbers.
type Kind = (u16, u16);

fn kind_of(piece: &[Cluster]) -> Kind {
    let Cluster { brush, is_picture, .. } = &piece[0];
    (brush.link, if *is_picture { brush.chip } else { 0 })
}

/// The text of a line or a part of it as it's read, if some of it runs from right to left. Then it's written in another
/// order.
fn spoken(block: &TextBlock, pieces: &[&[Cluster]]) -> Option<String> {
    let mut clusters: Vec<&Cluster> = pieces.iter().copied().flatten().collect();
    if !clusters.iter().any(|cluster| cluster.is_rtl) {
        return None;
    }
    clusters.sort_by_key(|cluster| cluster.text.start);
    Some(clusters.iter().map(|cluster| block.spoken(cluster)).collect())
}

impl Sheet {
    pub fn new(id: ObjectId, height: f32, marks: Option<Vec<Object>>) -> Sheet {
        Sheet { id, height, content: String::new(), marks, annotations: Vec::new(), file: None }
    }

    /// Left, bottom, right and top, as PDF counts them.
    pub fn corners(&self, rect: Rect) -> [f32; 4] {
        [rect.x, self.height - rect.bottom(), rect.right(), self.height - rect.y]
    }

    pub fn push_rect(&mut self, rect: Rect) {
        self.push_rects(&[rect]);
    }

    /// Fills several areas at once, so that nothing shines through between neighbours.
    fn push_rects(&mut self, rects: &[Rect]) {
        for rect in rects {
            push_numbers(&mut self.content, &[rect.x, self.height - rect.bottom(), rect.width, rect.height]);
            self.content.push_str("re ");
        }
        self.content.push_str("f\n");
    }

    /// Starts something that isn't part of what a screen reader should read out.
    fn open_artifact(&mut self, story: Story, is_content: bool) {
        self.open(match story {
            Story::Body if is_content => "/Artifact <</Type /Pagination>> BDC\n",
            Story::Body => LAYOUT,
            Story::Header | Story::FirstHeader | Story::EvenHeader => {
                "/Artifact <</Type /Pagination /Subtype /Header>> BDC\n"
            }
            Story::Footer | Story::FirstFooter | Story::EvenFooter => {
                "/Artifact <</Type /Pagination /Subtype /Footer>> BDC\n"
            }
        });
    }

    /// Says what the following is, if the file has tags.
    fn open(&mut self, mark: &str) {
        self.content.push_str(if self.marks.is_some() { mark } else { "" });
    }

    fn close(&mut self) {
        self.open("EMC\n");
    }

    /// Areas of one colour that mean nothing.
    fn fill(&mut self, areas: impl Iterator<Item = (Rect, [u8; 3])>) {
        let mut current = None;
        for (rect, color) in areas {
            if current.is_none() {
                self.open(LAYOUT);
            }
            if current.replace(color) != Some(color) {
                push_color(&mut self.content, color);
            }
            self.push_rect(rect);
        }
        if current.is_some() {
            self.close();
        }
    }

    /// Draws an area and its edge.
    pub fn paint(&mut self, steps: &[Step], fill: Option<Color>, border: Option<Line>) {
        if let Some(border) = border {
            push_numbers(&mut self.content, &border.color.0.map(|part| f32::from(part) / 255.0));
            self.content.push_str("RG ");
            push_numbers(&mut self.content, &[border.width]);
            self.content.push_str("w\n");
        }
        // Lines have no inside.
        let fill = fill.filter(|_| steps.last() == Some(&Step::Close));
        if let Some(fill) = fill {
            push_color(&mut self.content, fill.0);
        }
        if !steps.is_empty() {
            self.push_path(steps);
            self.content.push_str(match (fill, border) {
                (Some(_), Some(_)) => "B\n",
                (Some(_), None) => "f\n",
                (None, Some(_)) => "S\n",
                (None, None) => "n\n",
            });
        }
    }

    pub fn push_path(&mut self, steps: &[Step]) {
        let height = self.height;
        let mut push = |points: &[(f32, f32)], operator: &str| {
            points.iter().for_each(|(x, y)| push_numbers(&mut self.content, &[*x, height - y]));
            self.content.push_str(operator);
        };
        for step in steps {
            match step {
                Step::Move(to) => push(&[*to], "m\n"),
                Step::Line(to) => push(&[*to], "l\n"),
                Step::Curve(a, b, to) => push(&[*a, *b, *to], "c\n"),
                Step::Close => push(&[], "h\n"),
            }
        }
    }
}

impl Writer<'_> {
    /// Writes a page with the header and footer below the text.
    pub fn page(&mut self, id: ObjectId, layers: [&Page; 2], [width, height]: [f32; 2], page_tree: ObjectId) {
        let mut sheet = Sheet::new(id, height, self.tags.is_some().then(Vec::new));
        for layer in layers {
            self.behind(&mut sheet, layer);
            self.in_front(&mut sheet, layer);
        }
        let content = self.doc.add_object(compressed(dict([]), sheet.content.into_bytes()));
        let mut entries = dict([
            ("Type", name("Page")),
            ("Parent", page_tree.into()),
            ("MediaBox", [0.0, 0.0, width, height].map(real).to_vec().into()),
            ("Resources", self.resources.into()),
            ("Contents", content.into()),
        ]);
        if let (Some(tags), Some(marks)) = (&mut self.tags, sheet.marks) {
            let marks = self.doc.add_object(marks);
            entries.set("StructParents", tags.add_parent(marks.into()));
            entries.set("Tabs", name("S"));
        }
        if !sheet.annotations.is_empty() {
            entries.set("Annots", sheet.annotations);
        }
        self.doc.set_object(id, entries);
    }

    /// What lies below the text.
    pub fn behind(&mut self, sheet: &mut Sheet, page: &Page) {
        self.objects(sheet, page, true);
        sheet.fill(page.shading.iter().chain(&page.lines).map(|fill| (fill.rect, fill.color.0)));
    }

    /// The text and everything above it.
    pub fn in_front(&mut self, sheet: &mut Sheet, page: &Page) {
        self.texts(sheet, page, None);
        self.objects(sheet, page, false);
    }

    fn objects(&mut self, sheet: &mut Sheet, page: &Page, is_behind: bool) {
        for (number, object) in page.objects.iter().enumerate().filter(|(_, object)| object.is_behind() == is_behind) {
            self.object(sheet, object);
            self.texts(sheet, page, Some(number));
        }
    }

    /// The text of the page itself or in one text box, over all of its highlights.
    fn texts(&mut self, sheet: &mut Sheet, page: &Page, container: Option<usize>) {
        let texts = || page.text.iter().filter(|placed| placed.container == container);
        let marks = texts().filter(|placed| placed.block.has_highlights).flat_map(|placed| {
            let lines = placed.new_lines().flatten().map(|line| placed.block.glyphs(self.fonts, line));
            let moved = |rect: Rect| Rect { x: placed.x + rect.x, y: placed.top() + rect.y, ..rect };
            lines.flat_map(|line| line.highlights()).map(move |mark| (moved(mark.rect), mark.color))
        });
        sheet.fill(marks);
        for placed in texts() {
            if self.tags.is_some() && placed.story == Story::Body && !placed.repeated {
                self.tagged(sheet, placed);
            } else {
                self.untagged(sheet, placed);
            }
        }
    }

    /// An image, barcode, shape or field that isn't part of a line of text.
    fn object(&mut self, sheet: &mut Sheet, placed: &PlacedObject) {
        let rect = placed.rect;
        if let ObjectKind::Picture(PictureKind::Field(field)) = &placed.object.kind {
            let tag = self.tags.as_ref().and_then(|tags| tags.object(placed.index));
            self.widget(sheet, field, placed.object.caption.as_ref(), rect, tag);
            return;
        }
        let tags = self.tags.as_mut().filter(|_| placed.story == Story::Body);
        match tags.and_then(|tags| Some((tags.object(placed.index)?, tags))) {
            Some((tag, tags)) => {
                tags.set_box(tag, sheet.corners(rect), false);
                self.open_tag(sheet, tag);
            }
            None => sheet.open_artifact(placed.story, false),
        }
        match &placed.object.kind {
            ObjectKind::Picture(kind) => self.picture(sheet, kind, placed.object.caption.as_ref(), rect),
            ObjectKind::Shape { fill, border, .. } => {
                let Outline { steps, head } = placed.object.outline(rect).unwrap_or_default();
                sheet.content.push_str("q\n");
                sheet.paint(&steps, *fill, *border);
                if let Some(border) = border.filter(|_| !head.is_empty()) {
                    push_color(&mut sheet.content, border.color.0);
                    sheet.push_path(&head);
                    sheet.content.push_str("f\n");
                }
                sheet.content.push_str("Q\n");
            }
        }
        sheet.close();
    }

    fn picture(&mut self, sheet: &mut Sheet, kind: &PictureKind, caption: Option<&Caption>, rect: Rect) {
        match kind {
            PictureKind::Image(image) => {
                let Some(file) = &image.file else { return };
                let used = self.used_images.get(&mut self.doc, self.images, file);
                let Some((name, picture)) = used.zip(self.images.get(file)) else {
                    self.damaged.push(format!("The image {file} is damaged."));
                    return;
                };
                let whole = pictures::place(picture.size, rect, image.fit, image.anchor);
                let from_below = |rect: Rect| [rect.x, sheet.height - rect.bottom()];
                let ([left, bottom], corner) = (from_below(rect), from_below(whole));
                sheet.content.push_str("q ");
                if whole.width > rect.width + SLACK || whole.height > rect.height + SLACK {
                    push_numbers(&mut sheet.content, &[left, bottom, rect.width, rect.height]);
                    sheet.content.push_str("re W n ");
                }
                push_numbers(&mut sheet.content, &picture.turn.matrix(corner, [whole.width, whole.height]));
                sheet.content.push_str(&format!("cm /{name} Do Q\n"));
            }
            PictureKind::Barcode(barcode) => {
                let bars = bars(barcode, caption, rect);
                if !bars.is_empty() {
                    push_color(&mut sheet.content, barcode.color.0);
                    sheet.push_rects(&bars);
                }
                if let Some(caption) = caption {
                    let glyphs = caption.block.glyphs(self.fonts, 0);
                    let spot = Spot { block: &caption.block, left: rect.x + caption.x, top: rect.y + caption.y };
                    self.words(sheet, spot, &glyphs, &glyphs.reading_order());
                }
            }
            PictureKind::Field(field) => self.copy_of_field(sheet, field, caption, rect),
        }
    }

    /// Starts a piece of the page that belongs to a tag.
    fn open_tag(&mut self, sheet: &mut Sheet, tag: usize) {
        let (Some(tags), Some(marks)) = (&mut self.tags, &mut sheet.marks) else { return };
        let mark = marks.len() as i64;
        marks.push(tags.id(tag).into());
        tags.add_text(tag, sheet.id, mark);
        sheet.content.push_str(&format!("/{} <</MCID {mark}>> BDC\n", tags.kind(tag)));
    }

    /// Text that isn't part of what a screen reader should read out, or all of it if there are no tags.
    fn untagged(&mut self, sheet: &mut Sheet, placed: &PlacedText) {
        if placed.block.text.is_empty() && placed.label.is_none() {
            return;
        }
        sheet.open_artifact(placed.story, true);
        self.label(sheet, placed);
        for line in placed.new_lines().flatten() {
            let glyphs = placed.block.glyphs(self.fonts, line);
            let spot = Spot::of(placed);
            for pieces in glyphs.reading_order().chunk_by(|a, b| kind_of(a).1 == kind_of(b).1) {
                match kind_of(pieces[0]) {
                    (_, 0) => self.words(sheet, spot, &glyphs, pieces),
                    _ if placed.repeated => self.picture_in_text(sheet, placed, &glyphs, &pieces[0][0]),
                    _ => match field_of(placed, &glyphs, pieces[0]) {
                        Some((field, caption, rect)) => self.widget(sheet, field, caption, rect, None),
                        None => self.picture_in_text(sheet, placed, &glyphs, &pieces[0][0]),
                    },
                }
            }
        }
        sheet.close();
        if self.tags.is_none() {
            // Those in lines from an existing PDF have to be added again as well.
            for line in placed.from..placed.to {
                self.link_areas(sheet, placed, &placed.block.glyphs(self.fonts, line), line, None);
            }
        }
    }

    /// The number or bullet in front of a paragraph.
    fn label(&mut self, sheet: &mut Sheet, placed: &PlacedText) {
        if let Some(label) = &placed.label {
            let glyphs = label.block.glyphs(self.fonts, 0);
            let spot = Spot { block: &label.block, left: label.x, top: label.y };
            self.words(sheet, spot, &glyphs, &glyphs.reading_order());
        }
    }

    fn picture_in_text(&mut self, sheet: &mut Sheet, placed: &PlacedText, line: &LineGlyphs, cluster: &Cluster) {
        if let Some(picture) = placed.block.picture(cluster.brush) {
            let place = placed.picture_place(line, cluster, picture);
            self.picture(sheet, &picture.kind, picture.caption.as_ref(), place);
        }
    }

    fn tagged(&mut self, sheet: &mut Sheet, placed: &PlacedText) {
        let Some(tags) = &self.tags else { return };
        let paragraph = tags.paragraph(placed.index);
        if let Some((tag, label)) = tags.label(placed.index).zip(placed.label.as_ref()) {
            let spoken = spoken(&label.block, &label.block.glyphs(self.fonts, 0).reading_order());
            if let (Some(spoken), Some(tags)) = (spoken, &mut self.tags) {
                tags.set_spoken(tag, &spoken);
            }
            self.open_tag(sheet, tag);
            self.label(sheet, placed);
            sheet.close();
        }
        let mut open: Option<Kind> = None; // what is being written
        for line in placed.from..placed.to {
            let glyphs = placed.block.glyphs(self.fonts, line);
            for pieces in glyphs.reading_order().chunk_by(|a, b| kind_of(a) == kind_of(b)) {
                let kind = kind_of(pieces[0]);
                if let Some((field, caption, rect)) = field_of(placed, &glyphs, pieces[0]) {
                    if open.take().is_some() {
                        sheet.close();
                    }
                    let tag = self.tags.as_mut().zip(paragraph);
                    let tag = tag.map(|(tags, paragraph)| tags.add_form(&mut self.doc, paragraph));
                    self.widget(sheet, field, caption, rect, tag);
                    continue;
                }
                let spoken = spoken(&placed.block, pieces).filter(|_| kind.1 == 0);
                if open != Some(kind) || spoken.is_some() {
                    if open.is_some() {
                        sheet.close();
                    }
                    self.open_piece(sheet, placed, &glyphs, &pieces[0][0], kind, spoken.as_deref());
                    open = Some(kind);
                }
                match kind {
                    (_, 0) => self.words(sheet, Spot::of(placed), &glyphs, pieces),
                    _ => self.picture_in_text(sheet, placed, &glyphs, &pieces[0][0]),
                }
                if spoken.is_some() {
                    // The tag is only for this line.
                    sheet.close();
                    open = None;
                }
            }
            if paragraph.is_some() {
                self.link_areas(sheet, placed, &glyphs, line, paragraph);
            }
        }
        if open.is_some() {
            sheet.close();
        }
    }

    /// Starts ordinary text, a link or a picture. Each belongs to a tag of its own, and so does text that isn't written as
    /// it's read.
    fn open_piece(
        &mut self,
        sheet: &mut Sheet,
        placed: &PlacedText,
        line: &LineGlyphs,
        first: &Cluster,
        kind: Kind,
        spoken: Option<&str>,
    ) {
        let (link, picture) = kind;
        let picture = placed.block.picture(first.brush).filter(|_| picture > 0);
        let is_decorative = picture.is_some_and(|picture| picture.decorative);
        let tags = self.tags.as_mut().filter(|_| !is_decorative);
        let Some((mut tag, tags)) = tags.and_then(|tags| Some((tags.paragraph(placed.index)?, tags))) else {
            sheet.open(LAYOUT);
            return;
        };
        if link > 0 {
            tag = tags.link(&mut self.doc, tag, placed.index, link);
        }
        if let Some(picture) = picture {
            tag = tags.add_figure(&mut self.doc, tag, picture.alt.as_deref());
            let place = placed.picture_place(line, first, picture);
            tags.set_box(tag, sheet.corners(place), true);
        } else if let Some(spoken) = spoken {
            tag = tags.add_line(&mut self.doc, tag, spoken);
        }
        self.open_tag(sheet, tag);
    }

    /// Where links are on the page. In mixed directions, one link can lie in several places on the same line.
    fn link_areas(
        &mut self,
        sheet: &mut Sheet,
        placed: &PlacedText,
        glyphs: &LineGlyphs,
        line: usize,
        paragraph: Option<usize>,
    ) {
        let areas = glyphs.clusters.chunk_by(|a, b| a.brush.link == b.brush.link);
        for area in areas.filter(|area| area[0].brush.link > 0) {
            let (first, last) = (&area[0], &area[area.len() - 1]);
            let (top, bottom) = placed.extent(line);
            let rect =
                Rect { x: placed.x + first.x, y: top, width: last.x + last.width - first.x, height: bottom - top };
            let number = first.brush.link;
            let tag = match (&mut self.tags, paragraph) {
                (Some(tags), Some(paragraph)) => Some(tags.link(&mut self.doc, paragraph, placed.index, number)),
                _ => None,
            };
            // A picture stands for its description, or at least for the address.
            let link = &placed.block.links[usize::from(number) - 1];
            let mut contents = String::new();
            for piece in &placed.block.pieces {
                let (from, to) = (piece.bytes.start.max(link.bytes.start), piece.bytes.end.min(link.bytes.end));
                match &piece.picture {
                    _ if from >= to => {}
                    Some(picture) => contents.push_str(picture.alt.as_deref().unwrap_or(&link.address)),
                    None if piece.kind == PieceKind::Tab => contents.push(' '),
                    None => contents.push_str(&placed.block.text[from..to]),
                }
            }
            self.add_link(sheet, &link.address, &contents, tag, rect);
        }
    }

    /// Adds a part of the page that opens a link when it's clicked.
    pub fn add_link(&mut self, sheet: &mut Sheet, address: &str, contents: &str, tag: Option<usize>, rect: Rect) {
        let mut entries = dict([
            ("Type", name("Annot")),
            ("Subtype", name("Link")),
            ("Rect", sheet.corners(rect).map(real).to_vec().into()),
            ("F", 4.into()), // printed
            ("Border", vec![0.into(), 0.into(), 0.into()].into()),
        ]);
        if !contents.is_empty() {
            entries.set("Contents", text(contents));
        }
        if let (Some(tags), Some(tag)) = (&mut self.tags, tag) {
            entries.set("StructParent", tags.add_parent(tags.id(tag).into()));
        }
        if let Some(page) = page_link(address) {
            // It leads to the top of what the page of the existing PDF has become, if that's still there.
            let Some(file) = &sheet.file else { return };
            let Some(target) = self.copies.targets.get(&(file.clone(), page)) else { return };
            let height = self.pdfs.get(file).map_or(0.0, |pdf| pdf.pages[page].size[1]);
            entries.set("Dest", vec![(*target).into(), name("XYZ"), 0.into(), real(height), Object::Null]);
        } else {
            let address = Object::String(web_address(address).into_bytes(), StringFormat::Literal);
            entries.set("A", dict([("S", name("URI")), ("URI", address)]));
        }
        let area = self.doc.add_object(entries);
        sheet.annotations.push(area.into());
        if let (Some(tags), Some(tag)) = (&mut self.tags, tag) {
            tags.add_object(tag, sheet.id, area);
        }
    }
}

/// The field that a piece of a line is, its text, and where it is on the page.
fn field_of<'a>(
    placed: &'a PlacedText,
    line: &LineGlyphs,
    piece: &[Cluster],
) -> Option<(&'a Rc<FormField>, Option<&'a Caption>, Rect)> {
    let first = &piece[0];
    let picture = placed.block.picture(first.brush).filter(|_| first.is_picture)?;
    let PictureKind::Field(field) = &picture.kind else { return None };
    Some((field, picture.caption.as_ref(), placed.picture_place(line, first, picture)))
}

pub fn push_color(out: &mut String, color: [u8; 3]) {
    push_numbers(out, &color.map(|part| f32::from(part) / 255.0));
    out.push_str("rg\n");
}

/// Web addresses in a PDF are plain ASCII.
fn web_address(address: &str) -> String {
    let mut out = String::with_capacity(address.len());
    for byte in address.bytes() {
        match byte {
            0x21..=0x7E => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}
