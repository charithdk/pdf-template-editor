//! Puts files into a PDF.

use crate::attachments::Relationship;
use crate::pdf::objects::{compressed, dict, name, text, wide_text};
use crate::pdf::options::Date;
use lopdf::{Dictionary, Document, Object};

pub struct Attached<'a> {
    pub name: &'a str,
    pub description: Option<&'a str>,
    pub relationship: Relationship,
    /// Such as `text/xml`.
    pub kind: &'a str,
    pub content: &'a [u8],
}

/// Writes the files and lists them in the catalog.
pub fn write(doc: &mut Document, catalog: &mut Dictionary, files: &[Attached], date: Date) {
    if files.is_empty() {
        return;
    }
    // PDF programs look for a name as in a dictionary. Their order is only clear if all of them are written in one way.
    let key = if files.iter().all(|file| file.name.is_ascii()) { text } else { wide_text };
    let mut names: Vec<(Object, Object)> = Vec::with_capacity(files.len());
    let mut all: Vec<Object> = Vec::with_capacity(files.len());
    for file in files {
        let parameters = dict([("Size", (file.content.len() as i64).into()), ("ModDate", text(&date.pdf()))]);
        let stream =
            dict([("Type", name("EmbeddedFile")), ("Subtype", name(file.kind)), ("Params", parameters.into())]);
        let stream = doc.add_object(compressed(stream, file.content.to_vec()));
        let title = text(file.name);
        let specification = doc.add_object(dict([
            ("Type", name("Filespec")),
            ("F", title.clone()),
            ("UF", title),
            // PDF/UA-2 wants a description of every file.
            ("Desc", text(file.description.unwrap_or(file.name))),
            ("AFRelationship", name(file.relationship.name())),
            ("EF", dict([("F", stream.into()), ("UF", stream.into())]).into()),
        ]));
        names.push((key(file.name), specification.into()));
        all.push(specification.into());
    }
    names.sort_by(|a, b| a.0.as_str().unwrap_or_default().cmp(b.0.as_str().unwrap_or_default()));
    let names: Vec<Object> = names.into_iter().flat_map(|(key, file)| [key, file]).collect();
    let files = dict([("Names", names.into())]);
    catalog.set("Names", dict([("EmbeddedFiles", files.into())]));
    catalog.set("AF", all);
}
