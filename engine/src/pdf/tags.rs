//! The tag tree. It tells screen readers and other programs what is a heading, a paragraph, a list, a table, an image or
//! a link, and in which order to read them.

use crate::content::{ObjectKind, PictureKind};
use crate::layout::flow::Shaped;
use crate::layout::lists;
use crate::layout::objects::ShapedObject;
use crate::layout::stack::Stack;
use crate::layout::table::{ShapedCell, ShapedTable};
use crate::layout::text::TextBlock;
use crate::pdf::objects::{dict, name, real, text};
use crate::template::{ListItem, ListKind, Role, Start};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::BTreeMap;

/// The tags of headings.
const HEADINGS: [&str; 6] = ["H1", "H2", "H3", "H4", "H5", "H6"];

pub struct Tags {
    root: ObjectId,
    /// PDF 2.0 wants every tag to say which list of tags it comes from.
    namespace: Option<ObjectId>,
    tags: Vec<Tag>,
    /// The tag of each paragraph of the body. Empty paragraphs have none.
    paragraphs: BTreeMap<usize, usize>,
    /// The tags of numbers and bullets, by paragraph.
    labels: BTreeMap<usize, usize>,
    /// The tags of fields, and of images and shapes that mean something, by their number in the body.
    objects: BTreeMap<usize, usize>,
    /// The tag of each link, by paragraph and by number within the paragraph.
    links: BTreeMap<(usize, u16), usize>,
    /// Leads from marked text and link areas back to their tags.
    parents: Vec<Object>,
    /// The levels of the headings that the next one can be inside of.
    levels: Vec<u8>,
}

struct Tag {
    id: ObjectId,
    /// What it is, such as `P`.
    kind: &'static str,
    entries: Dictionary,
    kids: Vec<Object>,
}

/// A list that the next paragraph can be a part of.
struct OpenList {
    level: u8,
    numbering: &'static str,
    list: usize,
    /// The content of its last entry.
    body: usize,
}

/// An image or shape, its number, and the number of its first paragraph.
type Numbered<'a> = (&'a ShapedObject, usize, usize);

impl Tags {
    pub fn new(doc: &mut Document, body: &[Shaped], pdf2: bool) -> Tags {
        let namespace =
            pdf2.then(|| doc.add_object(dict([("Type", name("Namespace")), ("NS", text("http://iso.org/pdf2/ssn"))])));
        let root = doc.new_object_id();
        let mut tags = Tags {
            root,
            namespace,
            tags: Vec::new(),
            paragraphs: BTreeMap::new(),
            labels: BTreeMap::new(),
            objects: BTreeMap::new(),
            links: BTreeMap::new(),
            parents: Vec::new(),
            levels: Vec::new(),
        };
        let document = tags.add(doc, "Document", root);
        let mut lists = Vec::new();
        // Objects that the text goes around are read right before the block that they belong to.
        let mut pending: Vec<Numbered> = Vec::new();
        let (mut next, mut next_object) = (0, 0);
        for block in body {
            let first = next;
            next += block.paragraphs();
            match block {
                // Files with pages of existing PDFs have no tags.
                Shaped::PageBreak | Shaped::PdfPage(_) => {}
                Shaped::Paragraph { block, label } => {
                    let parent = tags.entry(doc, &mut lists, document, first, block);
                    tags.add_objects(doc, parent, &mut pending);
                    tags.add_paragraph(doc, parent, first, block, label.is_some());
                }
                Shaped::Table(table) => {
                    lists.clear();
                    tags.add_objects(doc, document, &mut pending);
                    if table.is_layout {
                        // It's read as if there were only its texts, one after the other.
                        let cells = table.rows.iter().flat_map(|row| &row.cells);
                        cells.for_each(|cell| tags.add_stack(doc, document, first + cell.first, &cell.content));
                    } else if !table.rows.is_empty() {
                        tags.add_table(doc, document, first, table);
                    }
                }
                Shaped::Object(object) => {
                    pending.push((object, next_object, first));
                    next_object += 1;
                    if object.placement.is_none() {
                        lists.clear();
                        tags.add_objects(doc, document, &mut pending);
                    }
                }
            }
        }
        tags.add_objects(doc, document, &mut pending);
        tags
    }

    fn add(&mut self, doc: &mut Document, kind: &'static str, parent: ObjectId) -> usize {
        let id = doc.new_object_id();
        let mut entries = dict([("Type", name("StructElem")), ("S", name(kind)), ("P", parent.into())]);
        if let Some(namespace) = self.namespace {
            entries.set("NS", namespace);
        }
        self.tags.push(Tag { id, kind, entries, kids: Vec::new() });
        self.tags.len() - 1
    }

    fn add_child(&mut self, doc: &mut Document, kind: &'static str, parent: usize) -> usize {
        let child = self.add(doc, kind, self.tags[parent].id);
        let id = self.tags[child].id;
        self.tags[parent].kids.push(id.into());
        child
    }

    /// Adds the entry of a list, if the paragraph is one, and returns the tag that the paragraph goes in.
    fn entry(
        &mut self,
        doc: &mut Document,
        lists: &mut Vec<OpenList>,
        around: usize,
        index: usize,
        block: &TextBlock,
    ) -> usize {
        // Headings stay headings, even if they have a number.
        let Some(item) = block.format.list.as_ref().filter(|_| block.format.role == Role::Paragraph) else {
            lists.clear();
            return around;
        };
        let pdf2 = self.namespace.is_some();
        let (level, numbering) = (item.level, numbering(item, pdf2));
        if item.kind == ListKind::Plain {
            lists.retain(|open| open.level <= level);
            return lists.last().map_or(around, |open| open.body);
        }
        let starts_anew = matches!(item.start, Some(Start::At(_)));
        lists.retain(|open| open.level < level || open.level == level && open.numbering == numbering && !starts_anew);
        let list = match lists.last() {
            Some(open) if open.level == level => open.list,
            open => {
                let parent = open.map_or(around, |open| open.body);
                let list = self.add_child(doc, "L", parent);
                let mut attributes = dict([("O", name("List")), ("ListNumbering", name(numbering))]);
                if pdf2 && item.start == Some(Start::Continue) {
                    attributes.set("ContinuedList", true);
                }
                self.tags[list].entries.set("A", attributes);
                list
            }
        };
        let entry = self.add_child(doc, "LI", list);
        let label = self.add_child(doc, "Lbl", entry);
        self.labels.insert(index, label);
        let body = self.add_child(doc, "LBody", entry);
        lists.retain(|open| open.level < level);
        lists.push(OpenList { level, numbering, list, body });
        body
    }

    fn add_paragraph(&mut self, doc: &mut Document, parent: usize, index: usize, block: &TextBlock, has_label: bool) {
        let needs_label = has_label && !self.labels.contains_key(&index);
        if block.is_meaningful() || needs_label {
            let kind = match block.format.role {
                Role::Paragraph => "P",
                role => self.heading(role.level()),
            };
            let tag = self.add_child(doc, kind, parent);
            self.paragraphs.insert(index, tag);
            if needs_label {
                let label = self.add_child(doc, "Lbl", tag);
                self.labels.insert(index, label);
            }
        }
    }

    /// The tag of the next heading. PDF/UA-1 doesn't allow skipping a level, as it happens when a heading isn't there
    /// because its condition isn't met. So what counts is how many other headings this one is inside of.
    fn heading(&mut self, level: u8) -> &'static str {
        self.levels.retain(|other| *other < level);
        self.levels.push(level);
        HEADINGS[self.levels.len() - 1]
    }

    fn add_stack(&mut self, doc: &mut Document, parent: usize, first: usize, stack: &Stack) {
        let mut lists = Vec::new();
        for (index, item) in (first..).zip(&stack.items) {
            let parent = self.entry(doc, &mut lists, parent, index, &item.block);
            self.add_paragraph(doc, parent, index, &item.block, item.label.is_some());
        }
    }

    fn add_objects(&mut self, doc: &mut Document, parent: usize, objects: &mut Vec<Numbered>) {
        for (object, index, first) in objects.drain(..) {
            if !object.decorative {
                let is_field = matches!(object.kind, ObjectKind::Picture(PictureKind::Field(_)));
                let tag = match is_field {
                    true => self.add_form(doc, parent),
                    false => self.add_figure(doc, parent, object.alt.as_deref()),
                };
                self.objects.insert(index, tag);
            }
            if object.text.items.iter().any(|item| item.block.is_meaningful() || item.label.is_some()) {
                let group = self.add_child(doc, "Div", parent);
                self.add_stack(doc, group, first, &object.text);
            }
        }
    }

    fn add_table(&mut self, doc: &mut Document, parent: usize, first: usize, table: &ShapedTable) {
        let parent = self.add_child(doc, "Table", parent);
        for (r, row) in table.rows.iter().enumerate() {
            let row_tag = self.add_child(doc, "TR", parent);
            for cell in &row.cells {
                let is_above = r < table.header_rows;
                let is_beside = cell.columns.start < table.header_columns;
                let scope = is_above.then_some("Column").or(is_beside.then_some("Row"));
                let tag = self.add_child(doc, if scope.is_some() { "TH" } else { "TD" }, row_tag);
                if let Some(attributes) = cell_attributes(cell, scope) {
                    self.tags[tag].entries.set("A", attributes);
                }
                self.add_stack(doc, tag, first + cell.first, &cell.content);
            }
        }
    }

    /// An image or a drawing, with a description for people who can't see it.
    pub fn add_figure(&mut self, doc: &mut Document, parent: usize, alt: Option<&str>) -> usize {
        let tag = self.add_child(doc, "Figure", parent);
        if let Some(alt) = alt {
            self.tags[tag].entries.set("Alt", text(alt));
        }
        tag
    }

    /// A field that somebody can fill in. The field itself says what it's for.
    pub fn add_form(&mut self, doc: &mut Document, parent: usize) -> usize {
        self.add_child(doc, "Form", parent)
    }

    /// A line or a part of it that is written in another order than it's read. Its tag has the text as it's read. The
    /// letters are in another tag inside that one: some programs, such as MuPDF, look for the text only in the tag right
    /// around the letters, take it for something in the order of the page, and turn it around.
    pub fn add_line(&mut self, doc: &mut Document, parent: usize, spoken: &str) -> usize {
        let line = self.add_child(doc, "Span", parent);
        self.set_spoken(line, spoken);
        self.add_child(doc, "Span", line)
    }

    /// Says how the text of a tag is read.
    pub fn set_spoken(&mut self, tag: usize, spoken: &str) {
        self.tags[tag].entries.set("ActualText", text(spoken));
    }

    /// Says where an image or shape is on the page, as left, bottom, right and top.
    pub fn set_box(&mut self, tag: usize, corners: [f32; 4], is_in_text: bool) {
        let placement = name(if is_in_text { "Inline" } else { "Block" });
        let corners = corners.map(real).to_vec();
        let attributes = dict([("O", name("Layout")), ("BBox", corners.into()), ("Placement", placement)]);
        self.tags[tag].entries.set("A", attributes);
    }

    pub fn id(&self, tag: usize) -> ObjectId {
        self.tags[tag].id
    }

    pub fn kind(&self, tag: usize) -> &'static str {
        self.tags[tag].kind
    }

    pub fn paragraph(&self, index: usize) -> Option<usize> {
        self.paragraphs.get(&index).copied()
    }

    pub fn label(&self, index: usize) -> Option<usize> {
        self.labels.get(&index).copied()
    }

    pub fn object(&self, index: usize) -> Option<usize> {
        self.objects.get(&index).copied()
    }

    /// The tag of a link. A link that is broken over lines or pages has one tag.
    pub fn link(&mut self, doc: &mut Document, paragraph: usize, index: usize, link: u16) -> usize {
        if let Some(tag) = self.links.get(&(index, link)) {
            return *tag;
        }
        let tag = self.add_child(doc, "Link", paragraph);
        self.links.insert((index, link), tag);
        tag
    }

    pub fn add_text(&mut self, tag: usize, page: ObjectId, mark: i64) {
        let text = dict([("Type", name("MCR")), ("Pg", page.into()), ("MCID", mark.into())]);
        self.tags[tag].kids.push(text.into());
    }

    pub fn add_object(&mut self, tag: usize, page: ObjectId, object: ObjectId) {
        let object = dict([("Type", name("OBJR")), ("Pg", page.into()), ("Obj", object.into())]);
        self.tags[tag].kids.push(object.into());
    }

    /// Registers what a page or link area belongs to, and returns the key to find it by.
    pub fn add_parent(&mut self, parent: Object) -> i64 {
        self.parents.push(parent);
        self.parents.len() as i64 - 1
    }

    pub fn write(self, doc: &mut Document) -> ObjectId {
        let document = self.tags[0].id;
        for mut tag in self.tags {
            if !tag.kids.is_empty() {
                tag.entries.set("K", tag.kids);
            }
            doc.set_object(tag.id, tag.entries);
        }
        let next_key = self.parents.len() as i64;
        let parents: Vec<Object> = self
            .parents
            .into_iter()
            .enumerate()
            .flat_map(|(key, parent)| [Object::Integer(key as i64), parent])
            .collect();
        let parents = doc.add_object(dict([("Nums", parents.into())]));
        let mut root = dict([
            ("Type", name("StructTreeRoot")),
            ("K", vec![Object::Reference(document)].into()),
            ("ParentTree", parents.into()),
            ("ParentTreeNextKey", next_key.into()),
        ]);
        if let Some(namespace) = self.namespace {
            root.set("Namespaces", vec![Object::Reference(namespace)]);
        }
        doc.set_object(self.root, root);
        self.root
    }
}

/// What kind of numbers or bullets a list has.
fn numbering(item: &ListItem, pdf2: bool) -> &'static str {
    let pattern = lists::pattern(item);
    match item.kind {
        ListKind::Bullet => match pattern {
            "•" | "●" => "Disc",
            "◦" | "○" | "o" => "Circle",
            "▪" | "■" => "Square",
            _ if pdf2 => "Unordered",
            _ => "Disc",
        },
        _ => match pattern.chars().find(|c| c.is_alphanumeric()) {
            Some('a') => "LowerAlpha",
            Some('A') => "UpperAlpha",
            Some('i') => "LowerRoman",
            Some('I') => "UpperRoman",
            _ => "Decimal",
        },
    }
}

/// `scope` says what a heading belongs to.
fn cell_attributes(cell: &ShapedCell, scope: Option<&str>) -> Option<Dictionary> {
    let mut attributes = dict([("O", name("Table"))]);
    if let Some(scope) = scope {
        attributes.set("Scope", name(scope));
    }
    for (key, span) in [("ColSpan", cell.columns.len()), ("RowSpan", cell.rowspan)] {
        if span > 1 {
            attributes.set(key, span as i64);
        }
    }
    (attributes.len() > 1).then_some(attributes)
}
