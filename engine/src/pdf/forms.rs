//! The fields of a form. A field has a name and a value, and there is a widget for each place where people can see it and
//! fill it in.

use crate::content::FormField;
use crate::fonts::Fonts;
use crate::layout::page::Rect;
use crate::layout::pictures::{self, Caption};
use crate::pdf::objects::{compressed, dict, name, push_number, push_numbers, real, text};
use crate::pdf::pages::{Sheet, Writer, push_color};
use crate::pdf::typing::TypingFonts;
use crate::pdf::words::Spot;
use crate::template::{Align, FieldKind};
use lopdf::{Dictionary, Document, Object, ObjectId};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// What a checkbox is called that is on. For radio buttons, that's their option.
const ON: &str = "Yes";
const OFF: &str = "Off";

#[derive(Default)]
pub struct Forms {
    /// In the order in which they are in the document.
    fields: Vec<Field>,
    by_name: BTreeMap<String, usize>,
    /// What widgets look like, by the content and the size in thousandths. Many look the same.
    looks: BTreeMap<(String, [i64; 2]), ObjectId>,
    typing: TypingFonts,
}

struct Field {
    /// As it's written where it's first. Everything that belongs to the field is the same in all other places.
    settings: Rc<FormField>,
    widgets: Vec<Widget>,
}

struct Widget {
    id: ObjectId,
    entries: Dictionary,
    /// What something looks like that can be on or off.
    states: Option<[ObjectId; 2]>,
    is_on: bool,
    option: String,
}

/// A part of the names of several fields, such as `customer` in `customer.name` and `customer.city`.
struct Group {
    id: ObjectId,
    entries: Dictionary,
    kids: Vec<Object>,
}

impl Forms {
    /// Whether a checkbox or radio button is on. Of radio buttons with the same name, that can only be one.
    fn is_on(&self, field: &FormField) -> bool {
        let group = self.by_name.get(&field.name).filter(|_| field.kind == FieldKind::Radio);
        let chosen = group.and_then(|index| self.fields[*index].widgets.iter().find(|widget| widget.is_on));
        field.is_on && chosen.is_none_or(|chosen| chosen.option == field.option)
    }

    fn add(&mut self, field: &Rc<FormField>, widget: Widget) {
        let index = *self.by_name.entry(field.name.clone()).or_insert_with(|| {
            self.fields.push(Field { settings: field.clone(), widgets: Vec::new() });
            self.fields.len() - 1
        });
        self.fields[index].widgets.push(widget);
    }

    /// Adds the fields to the file, and returns what its catalog says about them, if there are any.
    pub fn write(self, doc: &mut Document, fonts: &Fonts, language: &str) -> Option<Dictionary> {
        if self.fields.is_empty() {
            return None;
        }
        let has_signatures = self.fields.iter().any(|field| field.settings.kind == FieldKind::Signature);
        let mut roots: Vec<Object> = Vec::new();
        let mut groups: Vec<Group> = Vec::new();
        let mut by_name: BTreeMap<String, usize> = BTreeMap::new();
        for field in self.fields {
            // In the file, the parts of a name are fields inside each other.
            let settings = field.settings.clone();
            let (mut around, mut start) = (None, 0);
            for (end, _) in settings.name.match_indices('.') {
                let group = by_name.get(&settings.name[..end]).copied().unwrap_or_else(|| {
                    let id = doc.new_object_id();
                    let mut entries = dict([("T", text(&settings.name[start..end]))]);
                    let siblings = siblings(&mut groups, &mut roots, around, &mut entries);
                    siblings.push(id.into());
                    groups.push(Group { id, entries, kids: Vec::new() });
                    by_name.insert(settings.name[..end].to_string(), groups.len() - 1);
                    groups.len() - 1
                });
                (around, start) = (Some(group), end + 1);
            }
            let mut entries = dict([("T", text(&settings.name[start..]))]);
            let siblings = siblings(&mut groups, &mut roots, around, &mut entries);
            siblings.push(field.write(doc, entries).into());
        }
        for Group { id, mut entries, kids } in groups {
            entries.set("Kids", kids);
            doc.set_object(id, entries);
        }
        let mut form = dict([("Fields", roots.into())]);
        let typing = self.typing.write(doc, fonts, language);
        if !typing.is_empty() {
            form.set("DR", dict([("Font", typing.into())]));
        }
        if has_signatures {
            const SIGNATURES_EXIST: i64 = 1;
            form.set("SigFlags", SIGNATURES_EXIST);
        }
        Some(form)
    }
}

/// The fields next to one that is in this group, or in none. Its entries say where it is.
fn siblings<'a>(
    groups: &'a mut [Group],
    roots: &'a mut Vec<Object>,
    around: Option<usize>,
    entries: &mut Dictionary,
) -> &'a mut Vec<Object> {
    let Some(group) = around.map(|index| &mut groups[index]) else { return roots };
    entries.set("Parent", group.id);
    &mut group.kids
}

impl Field {
    /// `entries` has the name and the group.
    fn write(mut self, doc: &mut Document, mut entries: Dictionary) -> ObjectId {
        let field = &*self.settings;
        entries.set("FT", name(kind(field.kind)));
        if let Some(label) = &field.label {
            entries.set("TU", text(label));
        }
        let flags = flags(field);
        if flags > 0 {
            entries.set("Ff", flags);
        }
        if field.kind.has_state() {
            let names = self.names_of_states(&mut entries);
            let mut value = OFF.to_string();
            for (widget, on) in self.widgets.iter_mut().zip(names) {
                let [look_on, look_off] = widget.states.expect("there is one for each state");
                let mut looks = dict([(OFF, look_off.into())]);
                looks.set(on.as_str(), look_on);
                widget.entries.set("AP", dict([("N", looks.into())]));
                widget.entries.set("AS", name(if widget.is_on { &on } else { OFF }));
                if widget.is_on {
                    value = on;
                }
            }
            entries.set("V", name(&value));
        } else if !field.value.is_empty() {
            entries.set("V", text(&field.value));
        }
        if !field.options.is_empty() {
            let option = |choice: &crate::template::Choice| match choice.text == choice.value {
                true => text(&choice.text),
                false => vec![text(&choice.value), text(&choice.text)].into(),
            };
            entries.set("Opt", field.options.iter().map(option).collect::<Vec<Object>>());
        }
        if let Some(most) = field.max_length {
            entries.set("MaxLen", i64::from(most));
        }
        // A field that is only in one place is the same object as its widget.
        if let (true, [widget]) = (field.kind != FieldKind::Radio, &mut *self.widgets) {
            entries.extend(&widget.entries);
            doc.set_object(widget.id, entries);
            return widget.id;
        }
        let id = doc.new_object_id();
        let mut kids: Vec<Object> = Vec::with_capacity(self.widgets.len());
        for mut widget in self.widgets {
            widget.entries.set("Parent", id);
            // Firefox doesn't look for the name of a button in the field that it belongs to.
            if let Ok(description) = widget.entries.get(b"Contents").cloned() {
                widget.entries.set("TU", description);
            }
            doc.set_object(widget.id, widget.entries);
            kids.push(widget.id.into());
        }
        entries.set("Kids", kids);
        doc.set_object(id, entries);
        id
    }

    /// What each widget is called when it's on. Radio buttons are called like their options, if these can be names.
    /// Otherwise they have numbers, and the options are in a list.
    fn names_of_states(&self, entries: &mut Dictionary) -> Vec<String> {
        const LONGEST: usize = 100;
        if self.settings.kind != FieldKind::Radio {
            return vec![ON.to_string(); self.widgets.len()];
        }
        let options: Vec<&str> = self.widgets.iter().map(|widget| widget.option.as_str()).collect();
        let is_name = |option: &&str| option.is_ascii() && option.len() <= LONGEST && *option != OFF;
        let is_unique = options.iter().collect::<BTreeSet<_>>().len() == options.len();
        if is_unique && options.iter().all(is_name) {
            return options.into_iter().map(String::from).collect();
        }
        entries.set("Opt", options.iter().map(|option| text(option)).collect::<Vec<Object>>());
        (0..options.len()).map(|number| number.to_string()).collect()
    }
}

/// What people are asked for in one place. Of a radio button, that's the question and its answer.
fn describe(label: Option<&str>, option: Option<&str>) -> Option<String> {
    let (Some(label), Some(option)) = (label, option) else { return label.or(option).map(String::from) };
    let is_done = label.trim_end().ends_with(['?', '!', '.', ':', ';', '…', '؟', '？', '！', '：']);
    Some(format!("{}{} {option}", label.trim_end(), if is_done { "" } else { ":" }))
}

fn kind(kind: FieldKind) -> &'static str {
    match kind {
        FieldKind::Text => "Tx",
        FieldKind::Checkbox | FieldKind::Radio => "Btn",
        FieldKind::Dropdown => "Ch",
        FieldKind::Signature => "Sig",
    }
}

/// The settings that a PDF has as bits of one number, counted from 1.
fn flags(field: &FormField) -> i64 {
    let (is_radio, is_dropdown) = (field.kind == FieldKind::Radio, field.kind == FieldKind::Dropdown);
    let bits = [
        (field.read_only, 1),
        (field.required, 2),
        (field.multiline, 13),
        // Once somebody has chosen, one of the buttons is always on.
        (is_radio, 15),
        (is_radio, 16),
        (is_dropdown, 18),
        (is_dropdown && field.editable, 19),
    ];
    bits.iter().filter(|(is_set, _)| *is_set).map(|(_, bit)| 1 << (bit - 1)).sum()
}

impl Writer<'_> {
    /// Adds a place where people can fill in a field. What it looks like isn't written on the page itself, because PDF
    /// programs replace it.
    pub fn widget(
        &mut self,
        sheet: &mut Sheet,
        field: &Rc<FormField>,
        caption: Option<&Caption>,
        rect: Rect,
        tag: Option<usize>,
    ) {
        let id = self.doc.new_object_id();
        let mut entries = dict([
            ("Type", name("Annot")),
            ("Subtype", name("Widget")),
            ("Rect", sheet.corners(rect).map(real).to_vec().into()),
            ("F", 4.into()), // printed
            ("P", sheet.id.into()),
        ]);
        let option = (field.kind == FieldKind::Radio).then_some(field.option.as_str());
        if let Some(description) = describe(field.label.as_deref(), option) {
            entries.set("Contents", text(&description));
        }
        if let (Some(tags), Some(tag)) = (&mut self.tags, tag) {
            entries.set("StructParent", tags.add_parent(tags.id(tag).into()));
            tags.add_object(tag, sheet.id, id);
        }

        // PDF programs draw the field with this when somebody has changed it.
        let color = |color: [u8; 3]| Object::from(color.map(|part| real(f32::from(part) / 255.0)).to_vec());
        let mut style = Dictionary::new();
        // Around a round button, Firefox would draw this as a square.
        if let Some(border) = field.border.filter(|_| field.kind != FieldKind::Radio) {
            style.set("BC", color(border.color.0));
        }
        if let Some(fill) = field.fill {
            style.set("BG", color(fill.0));
        }
        if field.kind.has_state() {
            let (tick, dot) = ("4", "l"); // in the font Zapf Dingbats
            style.set("CA", text(if field.kind == FieldKind::Radio { dot } else { tick }));
        }
        if !style.is_empty() {
            entries.set("MK", style);
        }
        entries.set("BS", dict([("W", real(pictures::whole_border(field))), ("S", name("S"))]));
        if field.kind.has_text() {
            let look = &field.look;
            // The font was already looked up for the text.
            let mut typing = String::new();
            if let Some(face) = self.fonts.find(&look.font, look.bold, look.italic) {
                typing.push_str(&format!("/{} ", self.forms.typing.name(&mut self.doc, face)));
                push_number(&mut typing, look.size);
                typing.push_str(" Tf ");
            }
            push_color(&mut typing, look.color.0);
            entries.set("DA", text(typing.trim_end()));
            let is_right = (field.align == Align::End) != field.is_rtl;
            let side = if field.align == Align::Center { 1 } else { 2 * i64::from(is_right) };
            if side > 0 {
                entries.set("Q", side);
            }
        }

        let is_on = self.forms.is_on(field);
        let states = field.kind.has_state().then(|| [true, false].map(|is_on| self.look(field, None, rect, is_on)));
        if states.is_none() {
            let look = self.look(field, caption, rect, false);
            entries.set("AP", dict([("N", look.into())]));
        }
        self.forms.add(field, Widget { id, entries, states, is_on, option: field.option.clone() });
        sheet.annotations.push(id.into());
    }

    /// What a field looks like, as an object of its own.
    fn look(&mut self, field: &FormField, caption: Option<&Caption>, rect: Rect, is_on: bool) -> ObjectId {
        let Rect { width, height, .. } = rect;
        let area = Rect { x: 0.0, y: 0.0, width, height };
        let mut sheet = Sheet::new((0, 0), height, None);
        self.ground(&mut sheet, field, area);
        if field.kind.has_text() {
            // What is between these marks is replaced.
            sheet.content.push_str("/Tx BMC\n");
            self.inside(&mut sheet, field, caption, area, is_on);
            sheet.content.push_str("EMC\n");
        } else {
            self.inside(&mut sheet, field, caption, area, is_on);
        }
        let size = [width, height].map(|size| (f64::from(size) * 1000.0).round() as i64);
        let key = (sheet.content, size);
        if let Some(known) = self.forms.looks.get(&key) {
            return *known;
        }
        let entries = dict([
            ("Type", name("XObject")),
            ("Subtype", name("Form")),
            ("BBox", [0.0, 0.0, width, height].map(real).to_vec().into()),
            ("Resources", self.resources.into()),
        ]);
        let id = self.doc.add_object(compressed(entries, key.0.clone().into_bytes()));
        self.forms.looks.insert(key, id);
        id
    }

    /// Draws a field where nobody can fill it in, such as in the heading that a table has again on its next page.
    pub fn copy_of_field(&mut self, sheet: &mut Sheet, field: &FormField, caption: Option<&Caption>, rect: Rect) {
        let is_on = self.forms.is_on(field);
        self.ground(sheet, field, rect);
        self.inside(sheet, field, caption, rect, is_on);
    }

    fn ground(&mut self, sheet: &mut Sheet, field: &FormField, rect: Rect) {
        if field.fill.is_some() || field.border.is_some() {
            sheet.content.push_str("q\n");
            sheet.paint(&pictures::edges(field, rect), field.fill, field.border);
            sheet.content.push_str("Q\n");
        }
    }

    fn inside(&mut self, sheet: &mut Sheet, field: &FormField, caption: Option<&Caption>, rect: Rect, is_on: bool) {
        if is_on {
            let (steps, line) = pictures::tick(field.kind, rect);
            sheet.content.push_str("q\n");
            let color = field.look.color.0.map(|part| f32::from(part) / 255.0);
            push_numbers(&mut sheet.content, &color);
            if let Some(width) = line {
                sheet.content.push_str("RG ");
                push_number(&mut sheet.content, width);
                sheet.content.push_str(" w 1 J 1 j\n");
            } else {
                sheet.content.push_str("rg\n");
            }
            sheet.push_path(&steps);
            sheet.content.push_str(if line.is_some() { "S\nQ\n" } else { "f\nQ\n" });
        }
        if let Some(caption) = caption {
            let border = field.border.map_or(0.0, |border| border.width);
            let (left, top) = (rect.x + border, rect.y + border);
            let (width, height) = ((rect.width - 2.0 * border).max(0.0), (rect.height - 2.0 * border).max(0.0));
            sheet.content.push_str("q ");
            push_numbers(&mut sheet.content, &[left, sheet.height - top - height, width, height]);
            sheet.content.push_str("re W n\n");
            for line in 0..caption.block.lines.len() {
                let glyphs = caption.block.glyphs(self.fonts, line);
                let spot = Spot { block: &caption.block, left: rect.x + caption.x, top: rect.y + caption.y };
                self.words(sheet, spot, &glyphs, &glyphs.reading_order());
            }
            sheet.content.push_str("Q\n");
        }
    }
}
