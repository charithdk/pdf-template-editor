//! Files that a PDF carries along, without showing them on its pages.

use crate::error::{Code, Error, Result};
use crate::package::ATTACHMENTS;
use serde::Deserialize;
use std::collections::BTreeMap;

/// What a file has to do with the document that it's in.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Relationship {
    #[default]
    Unspecified,
    /// The document was made from it.
    Source,
    /// It has the data that the document shows, such as the numbers behind a diagram.
    Data,
    /// It says the same in another form, such as an electronic invoice.
    Alternative,
    /// It adds something to the document.
    Supplement,
}

impl Relationship {
    /// What it's called in a PDF.
    pub fn name(self) -> &'static str {
        match self {
            Relationship::Unspecified => "Unspecified",
            Relationship::Source => "Source",
            Relationship::Data => "Data",
            Relationship::Alternative => "Alternative",
            Relationship::Supplement => "Supplement",
        }
    }
}

/// The files that belong to a template.
#[derive(Default)]
pub struct Attachments(BTreeMap<String, Vec<u8>>);

impl Attachments {
    pub fn add(&mut self, name: String, content: Vec<u8>) -> Result<()> {
        if name.strip_prefix(ATTACHMENTS).is_none_or(str::is_empty) {
            let message = format!("The name of an attachment must start with \"{ATTACHMENTS}\", but it is \"{name}\".");
            return Err(Error::new(Code::InvalidTemplate, message));
        }
        self.0.insert(name, content);
        Ok(())
    }

    pub fn get(&self, name: &str) -> Option<&Vec<u8>> {
        self.0.get(name)
    }
}

/// What's wrong with the name or the type of a file in a PDF, as a sentence without the full stop.
pub fn problem(name: &str, kind: Option<&str>) -> Option<String> {
    if name.trim().is_empty() || name.contains(|c: char| c.is_control() || matches!(c, '/' | '\\')) {
        return Some(format!("\"{name}\" can't be the name of an attachment"));
    }
    let is_part =
        |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_alphanumeric() || b"!#$&-^_.+".contains(&b));
    let kind =
        kind.filter(|kind| !kind.split_once('/').is_some_and(|(group, kind)| is_part(group) && is_part(kind)))?;
    Some(format!("\"{kind}\" can't be the type of an attachment. A type is written like application/pdf"))
}

/// The type of a file, judging by its name.
pub fn kind_of(name: &str) -> &'static str {
    let ending = name.rsplit_once('.').map(|(_, ending)| ending.to_ascii_lowercase()).unwrap_or_default();
    match ending.as_str() {
        "csv" => "text/csv",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "htm" | "html" => "text/html",
        "jpg" | "jpeg" => "image/jpeg",
        "json" => "application/json",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odt" => "application/vnd.oasis.opendocument.text",
        "pdf" => "application/pdf",
        "png" => "image/png",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "svg" => "image/svg+xml",
        "txt" => "text/plain",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xml" => "text/xml",
        "zip" => "application/zip",
        _ => "application/octet-stream",
    }
}
