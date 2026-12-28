//! Where everything is in a template. The layout only counts paragraphs and objects.

use crate::conditions::Condition;
use crate::template::{Block, FormField, Image, Inline, Paragraph, Table};

/// A part of a template.
pub struct Place<'a, T> {
    pub item: &'a T,
    /// Such as `body[3].rows[1].cells[0].content[0]`.
    pub path: String,
    /// All that have to be met so that it's there.
    pub conditions: Vec<&'a Condition>,
}

/// The parts of one of the separate texts of a document, each in the order in which the layout counts them.
#[derive(Default)]
pub struct Places<'a> {
    pub paragraphs: Vec<Place<'a, Paragraph>>,
    /// Images, barcodes, shapes and fields that aren't in a line of text.
    pub objects: Vec<Place<'a, Block>>,
    pub tables: Vec<Place<'a, Table>>,
}

impl<'a> Places<'a> {
    pub fn of(blocks: &'a [Block], path: &str) -> Places<'a> {
        let mut places = Places::default();
        places.add(blocks, path, &[]);
        places
    }

    fn add(&mut self, blocks: &'a [Block], path: &str, around: &[&'a Condition]) {
        for (i, block) in blocks.iter().enumerate() {
            let path = format!("{path}[{i}]");
            let conditions = with(around, block.when());
            match block {
                Block::Paragraph(item) => self.paragraphs.push(Place { item, path, conditions }),
                Block::Table(item) => {
                    for (r, row) in item.rows.iter().enumerate() {
                        let conditions = with(&conditions, row.when.as_ref());
                        for (c, cell) in row.cells.iter().enumerate() {
                            self.add_texts(&cell.content, &format!("{path}.rows[{r}].cells[{c}]"), &conditions);
                        }
                    }
                    self.tables.push(Place { item, path, conditions });
                }
                Block::Image(..) | Block::Barcode(..) | Block::FormField(..) => {
                    self.objects.push(Place { item: block, path, conditions });
                }
                Block::Shape(shape, _) => {
                    self.add_texts(&shape.content, &path, &conditions);
                    self.objects.push(Place { item: block, path, conditions });
                }
                Block::PdfPage(page) => {
                    for (f, frame) in page.frames.iter().flatten().enumerate() {
                        self.add(&frame.content, &format!("{path}.frames[{f}].content"), &conditions);
                    }
                    self.add(&page.objects, &format!("{path}.objects"), &conditions);
                }
                Block::Section(section) => self.add(&section.content, &format!("{path}.content"), &conditions),
                Block::PageBreak(_) => {}
            }
        }
    }

    /// All images, also those in a line of text.
    pub fn images(&self) -> Vec<Place<'a, Image>> {
        let object = |block: &'a Block| match block {
            Block::Image(image, _) => Some(image),
            _ => None,
        };
        self.all(object, |piece| piece.image.as_ref())
    }

    /// All fields, also those in a line of text.
    pub fn fields(&self) -> Vec<Place<'a, FormField>> {
        let object = |block: &'a Block| match block {
            Block::FormField(field, _, _) => Some(field),
            _ => None,
        };
        self.all(object, |piece| piece.form_field.as_ref())
    }

    fn all<T>(
        &self,
        object: impl Fn(&'a Block) -> Option<&'a T>,
        in_text: impl Fn(&'a Inline) -> Option<&'a T>,
    ) -> Vec<Place<'a, T>> {
        let mut found = Vec::new();
        for place in &self.objects {
            if let Some(item) = object(place.item) {
                found.push(Place { item, path: place.path.clone(), conditions: place.conditions.clone() });
            }
        }
        for place in &self.paragraphs {
            for (i, piece) in place.item.content.iter().enumerate() {
                if let Some(item) = in_text(piece) {
                    let path = format!("{}.content[{i}]", place.path);
                    found.push(Place { item, path, conditions: with(&place.conditions, piece.when.as_ref()) });
                }
            }
        }
        found
    }

    /// Cells and text boxes only have paragraphs in them.
    fn add_texts(&mut self, blocks: &'a [Block], path: &str, around: &[&'a Condition]) {
        for (i, block) in blocks.iter().enumerate() {
            if let Block::Paragraph(item) = block {
                let path = format!("{path}.content[{i}]");
                self.paragraphs.push(Place { item, path, conditions: with(around, item.when.as_ref()) });
            }
        }
    }
}

fn with<'a>(conditions: &[&'a Condition], other: Option<&'a Condition>) -> Vec<&'a Condition> {
    conditions.iter().copied().chain(other).collect()
}
