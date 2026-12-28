//! What the caller of `render` can choose, and which standards go together.

use super::lock::{Lock, Permission, Wanted};
use crate::attachments::{self, Relationship};
use crate::data;
use crate::error::{Code, Error, Result};
use crate::json;
use serde::Deserialize;

/// Everything that PDFs can claim to follow.
pub const STANDARDS: [&str; 5] = ["PDF/A-3a", "PDF/A-4", "PDF/A-4f", "PDF/UA-1", "PDF/UA-2"];

#[derive(Debug, Clone)]
pub struct Options {
    pub date: Date,
    pub pdf2: bool,
    pub archive: Option<Archive>,
    pub accessible: bool,
    pub include_template: bool,
    pub attachments: Vec<Attachment>,
    pub lock: Option<Lock>,
}

/// A file that only this PDF gets, such as the data of an invoice as XML.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Attachment {
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub relationship: Relationship,
    #[serde(default, rename = "type")]
    kind: Option<String>,
    /// The bytes of the file as base64.
    #[serde(rename = "content")]
    encoded: String,
    #[serde(skip)]
    pub content: Vec<u8>,
}

impl Attachment {
    pub fn kind(&self) -> &str {
        self.kind.as_deref().unwrap_or_else(|| attachments::kind_of(&self.name))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Archive {
    /// PDF/A-3a
    A3a,
    /// PDF/A-4, or PDF/A-4f if something is attached.
    A4,
    A4f,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Given {
    date: String,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    standards: Vec<String>,
    #[serde(default)]
    include_template: bool,
    #[serde(default)]
    attachments: Vec<Attachment>,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    owner_password: Option<String>,
    #[serde(default)]
    permissions: Option<Vec<Permission>>,
    #[serde(default)]
    random: Option<String>,
}

impl Options {
    pub fn parse(json: &str) -> Result<Options> {
        let wrong = |message: String| Error::new(Code::InvalidOptions, message);
        let given: Given = json::read(json).map_err(|e| wrong(format!("The options can't be read: {e}.")))?;
        let date = Date::parse(&given.date)
            .ok_or_else(|| wrong(format!("\"{}\" is not a date like 2026-12-31T23:59:59Z.", given.date)))?;
        let Given { password, owner_password, permissions, random, .. } = given;
        let mut options = Options {
            date,
            pdf2: false,
            archive: None,
            accessible: false,
            include_template: given.include_template,
            attachments: given.attachments,
            lock: Lock::new(Wanted { password, owner_password, permissions, random })?,
        };
        for attachment in &mut options.attachments {
            if let Some(problem) = attachments::problem(&attachment.name, attachment.kind.as_deref()) {
                return Err(wrong(problem + "."));
            }
            let unreadable = || wrong(format!("The content of {} isn't valid base64.", attachment.name));
            attachment.content = data::base64(&attachment.encoded).ok_or_else(unreadable)?;
            attachment.encoded.clear();
        }
        // The PDF version that something asks for, and what asked.
        let mut version: Option<(bool, &str)> = None;
        let mut require = |pdf2: bool, by| match version {
            Some((other, first)) if other != pdf2 => {
                Err(wrong(format!("{first} and {by} can't be combined, because they need different versions of PDF.")))
            }
            _ => {
                version = Some((pdf2, by));
                Ok(pdf2)
            }
        };
        match given.version.as_deref() {
            None => {}
            Some("1.7") => options.pdf2 = require(false, "PDF 1.7")?,
            Some("2.0") => options.pdf2 = require(true, "PDF 2.0")?,
            Some(other) => return Err(wrong(format!("PDF version \"{other}\" isn't supported. Use 1.7 or 2.0."))),
        }
        for standard in &given.standards {
            let mut archive = |kind| match options.archive.replace(kind) {
                Some(other) if other != kind => Err(wrong("Only one PDF/A standard can be used at a time.".into())),
                _ => Ok(()),
            };
            match standard.as_str() {
                "PDF/A-3a" => {
                    archive(Archive::A3a)?;
                    options.pdf2 = require(false, "PDF/A-3a")?;
                }
                "PDF/A-4" => {
                    archive(Archive::A4)?;
                    options.pdf2 = require(true, "PDF/A-4")?;
                }
                "PDF/A-4f" => {
                    archive(Archive::A4f)?;
                    options.pdf2 = require(true, "PDF/A-4f")?;
                }
                "PDF/UA-1" => {
                    options.accessible = true;
                    options.pdf2 = require(false, "PDF/UA-1")?;
                }
                "PDF/UA-2" => {
                    options.accessible = true;
                    options.pdf2 = require(true, "PDF/UA-2")?;
                }
                other => {
                    let [first @ .., last] = STANDARDS;
                    let known = format!("{} and {last}", first.join(", "));
                    return Err(wrong(format!("\"{other}\" isn't a supported standard. Supported are {known}.")));
                }
            }
        }
        if options.archive.is_some() && options.lock.is_some() {
            return Err(wrong(
                "PDF/A allows no passwords and no permissions, because everybody has to be able to use the file."
                    .into(),
            ));
        }
        Ok(options)
    }

    /// One of the standards is only for files with attachments, and one only for files without.
    pub fn check_attachments(&self, has_attachments: bool) -> Result<()> {
        let message = match (self.archive, has_attachments) {
            (Some(Archive::A4), true) => "PDF/A-4 doesn't allow attachments. Use PDF/A-4f.",
            (Some(Archive::A4f), false) => {
                "PDF/A-4f is for files with attachments. Attach something, for example the template, or use PDF/A-4."
            }
            _ => return Ok(()),
        };
        Err(Error::new(Code::InvalidOptions, message))
    }
}

/// A moment in UTC, to the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Date([u32; 6]);

impl Date {
    fn parse(text: &str) -> Option<Date> {
        let bytes = text.as_bytes();
        if bytes.len() != 20 || !text.is_ascii() {
            return None;
        }
        let pattern = b"0000-00-00T00:00:00Z";
        if bytes.iter().zip(pattern).any(|(b, p)| if *p == b'0' { !b.is_ascii_digit() } else { b != p }) {
            return None;
        }
        let number = |from: usize, to: usize| text[from..to].parse::<u32>().ok();
        let date = [number(0, 4)?, number(5, 7)?, number(8, 10)?, number(11, 13)?, number(14, 16)?, number(17, 19)?];
        let [year, month, day, hour, minute, second] = date;
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            2 => 28 + u32::from(leap),
            4 | 6 | 9 | 11 => 30,
            1..=12 => 31,
            _ => return None,
        };
        (year > 0 && (1..=days).contains(&day) && hour < 24 && minute < 60 && second < 60).then_some(Date(date))
    }

    pub fn iso(&self) -> String {
        let [year, month, day, hour, minute, second] = self.0;
        format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
    }

    pub fn pdf(&self) -> String {
        let [year, month, day, hour, minute, second] = self.0;
        format!("D:{year:04}{month:02}{day:02}{hour:02}{minute:02}{second:02}Z")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(rest: &str) -> std::result::Result<Options, String> {
        Options::parse(&format!(r#"{{"date":"2026-12-31T23:59:59Z"{rest}}}"#)).map_err(|e| e.message)
    }

    #[test]
    fn understands_standards() {
        let plain = parse("").unwrap();
        assert!(!plain.pdf2 && plain.archive.is_none() && !plain.accessible);
        assert_eq!(plain.date.pdf(), "D:20261231235959Z");
        let both = parse(r#","standards":["PDF/A-3a","PDF/UA-1"]"#).unwrap();
        assert!(!both.pdf2 && both.archive == Some(Archive::A3a) && both.accessible);
        let new = parse(r#","standards":["PDF/A-4f","PDF/UA-2"],"includeTemplate":true"#).unwrap();
        assert!(new.pdf2 && new.archive == Some(Archive::A4f) && new.accessible);
        assert!(parse(r#","version":"2.0""#).unwrap().pdf2);
    }

    #[test]
    fn explains_what_does_not_go_together() {
        let error = |rest| parse(rest).unwrap_err();
        assert_eq!(
            error(r#","standards":["PDF/A-3a","PDF/UA-2"]"#),
            "PDF/A-3a and PDF/UA-2 can't be combined, because they need different versions of PDF."
        );
        assert_eq!(
            error(r#","version":"2.0","standards":["PDF/UA-1"]"#),
            "PDF 2.0 and PDF/UA-1 can't be combined, because they need different versions of PDF."
        );
        assert_eq!(error(r#","standards":["PDF/A-4","PDF/A-4f"]"#), "Only one PDF/A standard can be used at a time.");
        let attached = |standard: &str, has_attachments| {
            let options = parse(&format!(r#","standards":["{standard}"]"#)).unwrap();
            options.check_attachments(has_attachments).map_err(|error| error.message)
        };
        assert_eq!(attached("PDF/A-4", true).unwrap_err(), "PDF/A-4 doesn't allow attachments. Use PDF/A-4f.");
        assert_eq!(
            attached("PDF/A-4f", false).unwrap_err(),
            "PDF/A-4f is for files with attachments. Attach something, for example the template, or use PDF/A-4."
        );
        for (standard, has_attachments) in [("PDF/A-4", false), ("PDF/A-4f", true), ("PDF/A-3a", true)] {
            assert_eq!(attached(standard, has_attachments), Ok(()));
        }
        assert!(error(r#","standards":["PDF/X-4"]"#).starts_with("\"PDF/X-4\" isn't a supported standard."));
        assert!(error(r#","colour":true"#).starts_with("The options can't be read: unknown field `colour`"));
    }

    #[test]
    fn reads_attachments() {
        let options = parse(
            r#","attachments":[
                {"name":"invoice.xml","content":"PGEvPg==","relationship":"alternative","description":"The same"},
                {"name":"Größe.dat","content":"","type":"application/x-size"}
            ]"#,
        )
        .unwrap();
        let [invoice, size] = &options.attachments[..] else { panic!("not two") };
        assert_eq!((&*invoice.content, invoice.kind()), (&b"<a/>"[..], "text/xml"));
        assert_eq!(
            (invoice.relationship, invoice.description.as_deref()),
            (Relationship::Alternative, Some("The same"))
        );
        assert_eq!((&*size.content, size.kind()), (&b""[..], "application/x-size"));
        assert_eq!((size.relationship, &size.description), (Relationship::Unspecified, &None));
        for (attachment, message) in [
            (r#""name":"a.xml","content":"<a/>""#, "The content of a.xml isn't valid base64."),
            (r#""name":" ","content":"""#, "\" \" can't be the name of an attachment."),
            (r#""name":"a/b.xml","content":"""#, "\"a/b.xml\" can't be the name of an attachment."),
            (
                r#""name":"a.xml","content":"","type":"xml""#,
                "\"xml\" can't be the type of an attachment. A type is written like application/pdf.",
            ),
            (r#""name":"a.xml""#, "The options can't be read: missing field `content`"),
            (
                r#""name":"a.xml","content":"","relationship":"cousin""#,
                "The options can't be read: unknown variant `cousin`, expected one of `unspecified`",
            ),
        ] {
            let error = parse(&format!(r#","attachments":[{{{attachment}}}]"#)).unwrap_err();
            assert!(error.starts_with(message), "{error}");
        }
    }

    #[test]
    fn refuses_impossible_dates() {
        for date in [
            "2026-02-29T00:00:00Z",
            "2026-13-01T00:00:00Z",
            "2026-1-1T00:00:00Z",
            "2026-12-31",
            "2026-12-31T24:00:00Z",
            "",
        ] {
            assert_eq!(Date::parse(date), None, "{date}");
        }
        assert!(Date::parse("2028-02-29T00:00:00Z").is_some());
    }
}
