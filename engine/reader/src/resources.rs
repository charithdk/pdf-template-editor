//! Fonts, images, colours and so on that the parts of a page use, under names that don't change when a part moves.

use crate::write::{self, Copier, Output, compressed, push, push_matrix, push_name, stream};
use hayro_interpret::hayro_syntax::object::{Dict, Object, Stream};
use hayro_interpret::hayro_syntax::page::Resources;
use hayro_interpret::kurbo::Affine;
use std::collections::HashMap;
use std::rc::Rc;

pub type Value = write::Value<'static>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Font,
    Object,
    State,
    ColorSpace,
    Pattern,
    Shading,
    Layer,
}

const KINDS: [(Kind, char, &str); 7] = [
    (Kind::Font, 'F', "Font"),
    (Kind::Object, 'X', "XObject"),
    (Kind::State, 'G', "ExtGState"),
    (Kind::ColorSpace, 'C', "ColorSpace"),
    (Kind::Pattern, 'P', "Pattern"),
    (Kind::Shading, 'S', "Shading"),
    (Kind::Layer, 'L', "Properties"),
];

/// How to write a resource.
pub enum Recipe {
    /// An object that has already been written.
    Written(usize),
    /// Just like it is.
    Plain(Value),
    /// With other values for some entries.
    Changed(Object<'static>, Vec<(&'static [u8], Change)>),
    /// An image between the instructions of a page, and its colour space if that's a resource.
    Inline(Stream<'static>, Option<Value>),
    /// Settings such as transparency, which can come from several dictionaries.
    State(Vec<(Vec<u8>, Change)>),
}

#[derive(Clone)]
pub enum Change {
    Value(Value),
    Matrix(Affine),
    Resources(Rc<Resources<'static>>),
    /// A soft mask, whose picture has to be moved because it was drawn relative to something else.
    Mask(Dict<'static>, Affine, Rc<Resources<'static>>),
}

/// The resources of one page.
#[derive(Default)]
pub struct Registry {
    entries: Vec<(Kind, String, Recipe)>,
    names: HashMap<(Kind, Vec<u8>), usize>,
}

impl Registry {
    /// The name of a resource, without the slash. The same key always gets the same name.
    pub fn name(&mut self, kind: Kind, key: Vec<u8>, recipe: impl FnOnce() -> Recipe) -> &str {
        let entries = &mut self.entries;
        let index = *self.names.entry((kind, key)).or_insert_with(|| {
            let letter = KINDS.iter().find(|(other, ..)| *other == kind).map_or('?', |(_, letter, _)| *letter);
            let number = entries.iter().filter(|(other, ..)| *other == kind).count();
            entries.push((kind, format!("{letter}{number}"), recipe()));
            entries.len() - 1
        });
        &self.entries[index].1
    }

    /// The name of something that is used just like it is.
    pub fn plain(&mut self, kind: Kind, value: &Value) -> &str {
        self.name(kind, identity(value), || Recipe::Plain(value.clone()))
    }

    /// Writes the dictionary with all resources.
    pub fn write(&self, output: &mut Output, copier: &mut Copier<'static>) -> Vec<u8> {
        self.write_some(|_| true, output, copier)
    }

    /// Writes the dictionary with some kinds of resources.
    pub fn write_some(
        &self,
        is_wanted: impl Fn(Kind) -> bool,
        output: &mut Output,
        copier: &mut Copier<'static>,
    ) -> Vec<u8> {
        let mut out = b"<<".to_vec();
        for (kind, _, dictionary) in KINDS {
            if !is_wanted(kind) || !self.entries.iter().any(|(other, ..)| *other == kind) {
                continue;
            }
            push(&mut out, format_args!("/{dictionary}<<"));
            for (_, name, recipe) in self.entries.iter().filter(|(other, ..)| *other == kind) {
                push(&mut out, format_args!("/{name}"));
                write_recipe(recipe, output, copier, &mut out);
            }
            out.extend_from_slice(b">>");
        }
        out.extend_from_slice(b">>");
        out
    }
}

/// Tells values apart. Two that are written in different places count as different, even if they say the same.
pub fn identity(value: &Value) -> Vec<u8> {
    match value {
        Value::Ref(id) => format!("{} {}", id.obj_number, id.gen_number).into_bytes(),
        Value::Direct(Object::Name(name)) => [b"/", &**name].concat(),
        Value::Direct(Object::Array(array)) => format!("@{:p}", array.data()).into_bytes(),
        Value::Direct(Object::Dict(dict)) => format!("@{:p}", dict.data()).into_bytes(),
        Value::Direct(Object::Stream(stream)) => format!("@{:p}", stream.dict().data()).into_bytes(),
        Value::Direct(_) => b"?".to_vec(),
    }
}

fn write_recipe(recipe: &Recipe, output: &mut Output, copier: &mut Copier<'static>, out: &mut Vec<u8>) {
    match recipe {
        Recipe::Written(number) => push(out, format_args!(" {number} 0 R")),
        Recipe::Plain(value) => copier.push(output, out, value),
        Recipe::Changed(object, changes) => {
            let mut entries = Vec::new();
            for (name, change) in changes {
                push_name(&mut entries, name);
                write_change(change, output, copier, &mut entries);
            }
            let mut without: Vec<&[u8]> = changes.iter().map(|(name, _)| *name).collect();
            without.push(b"Length");
            let object = match object {
                Object::Stream(from) => {
                    copier.push_entries(output, &mut entries, from.dict(), &without);
                    stream(&entries, &from.raw_data())
                }
                Object::Dict(dict) => {
                    copier.push_entries(output, &mut entries, dict, &without);
                    [b"<<", &*entries, b">>"].concat()
                }
                _ => b"null".to_vec(),
            };
            let number = output.add(object);
            push(out, format_args!(" {number} 0 R"));
        }
        Recipe::Inline(image, colors) => {
            let object = inline_image(image, colors.as_ref(), output, copier);
            let number = output.add(object);
            push(out, format_args!(" {number} 0 R"));
        }
        Recipe::State(settings) => {
            let mut entries = b"<<".to_vec();
            for (name, setting) in settings {
                push_name(&mut entries, name);
                write_change(setting, output, copier, &mut entries);
            }
            entries.extend_from_slice(b">>");
            let number = output.add(entries);
            push(out, format_args!(" {number} 0 R"));
        }
    }
}

pub fn write_change(change: &Change, output: &mut Output, copier: &mut Copier<'static>, out: &mut Vec<u8>) {
    match change {
        Change::Value(value) => copier.push(output, out, value),
        Change::Matrix(matrix) => {
            out.push(b'[');
            push_matrix(out, *matrix);
            out.push(b']');
        }
        Change::Resources(resources) => {
            let parts = [
                ("Font", &resources.fonts),
                ("XObject", &resources.x_objects),
                ("ExtGState", &resources.ext_g_states),
                ("ColorSpace", &resources.color_spaces),
                ("Pattern", &resources.patterns),
                ("Shading", &resources.shadings),
                ("Properties", &resources.properties),
            ];
            out.extend_from_slice(b"<<");
            for (name, dict) in parts.into_iter().filter(|(_, dict)| !dict.is_empty()) {
                push(out, format_args!("/{name}<<"));
                copier.push_entries(output, out, dict, &[]);
                out.extend_from_slice(b">>");
            }
            out.extend_from_slice(b">>");
        }
        Change::Mask(mask, matrix, resources) => {
            out.extend_from_slice(b"<<");
            copier.push_entries(output, out, mask, &[b"G"]);
            if let Some(group) = mask.get::<Stream>(b"G") {
                out.extend_from_slice(b"/G");
                let changes = moved(&group, *matrix, resources);
                write_recipe(&Recipe::Changed(Object::Stream(group), changes), output, copier, out);
            }
            out.extend_from_slice(b">>");
        }
    }
}

/// What has to change in a form or pattern if the space around it becomes `matrix`, and to make it independent of the
/// page that it's used on.
pub fn moved(
    from: &Stream<'static>,
    matrix: Affine,
    resources: &Rc<Resources<'static>>,
) -> Vec<(&'static [u8], Change)> {
    let mut changes: Vec<(&'static [u8], Change)> = Vec::new();
    if matrix != Affine::IDENTITY {
        changes.push((b"Matrix", Change::Matrix(matrix * matrix_of(from.dict()))));
    }
    if !from.dict().contains_key(b"Resources") {
        changes.push((b"Resources", Change::Resources(resources.clone())));
    }
    changes
}

pub fn matrix_of(dict: &Dict<'static>) -> Affine {
    dict.get::<[f64; 6]>(b"Matrix").map_or(Affine::IDENTITY, Affine::new)
}

/// Writes an image that was part of the instructions as an object. There, names can be abbreviated.
fn inline_image(
    image: &Stream<'static>,
    colors: Option<&Value>,
    output: &mut Output,
    copier: &mut Copier<'static>,
) -> Vec<u8> {
    let mut entries = b"/Type/XObject/Subtype/Image".to_vec();
    for (key, value) in image.dict().entries() {
        let key: &[u8] = match &*key {
            b"BPC" => b"BitsPerComponent",
            b"CS" => b"ColorSpace",
            b"D" => b"Decode",
            b"DP" => b"DecodeParms",
            b"F" => b"Filter",
            b"H" => b"Height",
            b"IM" => b"ImageMask",
            b"I" => b"Interpolate",
            b"W" => b"Width",
            b"Type" | b"Subtype" | b"Length" | b"L" => continue,
            other => other,
        };
        push_name(&mut entries, key);
        let is_filter = key == b"Filter";
        match (value.into(), colors) {
            (_, Some(colors)) if key == b"ColorSpace" => copier.push(output, &mut entries, colors),
            (Value::Direct(Object::Name(name)), _) => push_name(&mut entries, full_name(&name, is_filter)),
            (Value::Direct(Object::Array(array)), _) => {
                entries.push(b'[');
                for part in array.raw_iter() {
                    match part.into() {
                        Value::Direct(Object::Name(name)) => push_name(&mut entries, full_name(&name, is_filter)),
                        part => copier.push(output, &mut entries, &part),
                    }
                }
                entries.push(b']');
            }
            (value, _) => copier.push(output, &mut entries, &value),
        }
    }
    let data = image.raw_data();
    if image.dict().contains_key(b"F") || image.dict().contains_key(b"Filter") {
        stream(&entries, &data)
    } else {
        compressed(&entries, &data)
    }
}

fn full_name(name: &[u8], is_filter: bool) -> &[u8] {
    match name {
        b"AHx" => b"ASCIIHexDecode",
        b"A85" => b"ASCII85Decode",
        b"LZW" => b"LZWDecode",
        b"Fl" => b"FlateDecode",
        b"RL" => b"RunLengthDecode",
        b"CCF" => b"CCITTFaxDecode",
        b"DCT" => b"DCTDecode",
        b"G" if !is_filter => b"DeviceGray",
        b"RGB" if !is_filter => b"DeviceRGB",
        b"CMYK" if !is_filter => b"DeviceCMYK",
        b"I" if !is_filter => b"Indexed",
        other => other,
    }
}
