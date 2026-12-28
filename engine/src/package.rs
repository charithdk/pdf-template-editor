//! The `.pdftemplate` file: a ZIP archive with `template.json` and the fonts, images and PDFs it needs.
//!
//! Only what such a file needs is supported. Writing the same content twice gives the same bytes.

use crate::error::{Code, Error, Result};
use flate2::{Compression, Crc, read::DeflateDecoder, write::DeflateEncoder};
use std::collections::BTreeMap;
use std::io::{Read, Write};

pub const TEMPLATE: &str = "template.json";
pub const FONTS: &str = "fonts/";
pub const IMAGES: &str = "images/";
/// PDFs that pages of the template come from.
pub const PDFS: &str = "pdf/";
/// Files that every PDF gets.
pub const ATTACHMENTS: &str = "attachments/";

/// Guards against a small file that unpacks to something enormous.
const MAX_UNPACKED: usize = 256 << 20;
const MAX_FILES: usize = 10_000;

const LOCAL_HEADER: u32 = 0x0403_4b50;
const CENTRAL_HEADER: u32 = 0x0201_4b50;
const END_OF_ARCHIVE: u32 = 0x0605_4b50;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const UTF8_NAMES: u16 = 1 << 11;
/// 1 January 1980, the earliest date ZIP can hold.
const FIXED_DATE: u16 = 0x0021;

/// File name to content, in a fixed order.
pub type Files = BTreeMap<String, Vec<u8>>;

pub fn write(files: &Files) -> Vec<u8> {
    let mut out = Vec::new();
    let mut directory = Vec::new();
    for (name, content) in files {
        let mut crc = Crc::new();
        crc.update(content);
        let packed = deflate(content);
        let (method, body) = if packed.len() < content.len() { (DEFLATED, &packed) } else { (STORED, content) };
        let offset = out.len() as u32;

        let mut common = Vec::new(); // the part that both headers share
        put16(&mut common, 20); // needs ZIP 2.0
        put16(&mut common, UTF8_NAMES);
        put16(&mut common, method);
        put16(&mut common, 0); // midnight
        put16(&mut common, FIXED_DATE);
        put32(&mut common, crc.sum());
        put32(&mut common, body.len() as u32);
        put32(&mut common, content.len() as u32);
        put16(&mut common, name.len() as u16);
        put16(&mut common, 0); // no extra fields

        put32(&mut out, LOCAL_HEADER);
        out.extend(&common);
        out.extend(name.as_bytes());
        out.extend(body);

        put32(&mut directory, CENTRAL_HEADER);
        put16(&mut directory, 20);
        directory.extend(&common);
        directory.extend([0; 10]); // no comment, first disk, no attributes
        put32(&mut directory, offset);
        directory.extend(name.as_bytes());
    }
    let start = out.len() as u32;
    out.extend(&directory);
    put32(&mut out, END_OF_ARCHIVE);
    out.extend([0; 4]); // one disk
    put16(&mut out, files.len() as u16);
    put16(&mut out, files.len() as u16);
    put32(&mut out, directory.len() as u32);
    put32(&mut out, start);
    put16(&mut out, 0); // no comment
    out
}

pub fn read(archive: &[u8]) -> Result<Files> {
    read_archive(archive).ok_or_else(|| {
        let message = match archive.starts_with(b"%PDF-") {
            true => "This is a PDF, not a .pdftemplate file. Open it in the editor to make a template from it.",
            false => "This isn't a .pdftemplate file, or it's damaged.",
        };
        Error::new(Code::InvalidTemplate, message)
    })
}

fn read_archive(archive: &[u8]) -> Option<Files> {
    // The end record is the last thing in the file, apart from an optional comment.
    let earliest = archive.len().checked_sub(22)?.saturating_sub(u16::MAX as usize);
    let end = (earliest..=archive.len() - 22).rev().find(|at| get32(archive, *at) == Some(END_OF_ARCHIVE))?;
    let count = get16(archive, end + 10)? as usize;
    let mut at = get32(archive, end + 16)? as usize;
    if count > MAX_FILES {
        return None;
    }
    let mut files = Files::new();
    let mut room = MAX_UNPACKED;
    for _ in 0..count {
        if get32(archive, at)? != CENTRAL_HEADER {
            return None;
        }
        let method = get16(archive, at + 10)?;
        let crc = get32(archive, at + 16)?;
        let packed_len = get32(archive, at + 20)? as usize;
        let len = get32(archive, at + 24)? as usize;
        let name_len = get16(archive, at + 28)? as usize;
        let extra_len = get16(archive, at + 30)? as usize;
        let comment_len = get16(archive, at + 32)? as usize;
        let local = get32(archive, at + 42)? as usize;
        let name = std::str::from_utf8(archive.get(at + 46..at + 46 + name_len)?).ok()?;
        at += 46 + name_len + extra_len + comment_len;
        if name.ends_with('/') {
            continue; // a folder
        }
        room = room.checked_sub(len)?;

        if get32(archive, local)? != LOCAL_HEADER {
            return None;
        }
        let start = local + 30 + get16(archive, local + 26)? as usize + get16(archive, local + 28)? as usize;
        let body = archive.get(start..start.checked_add(packed_len)?)?;
        let content = match method {
            STORED => body.to_vec(),
            DEFLATED => {
                let mut content = Vec::with_capacity(len.min(1 << 20));
                DeflateDecoder::new(body).take(len as u64 + 1).read_to_end(&mut content).ok()?;
                content
            }
            _ => return None,
        };
        let mut check = Crc::new();
        check.update(&content);
        if content.len() != len || check.sum() != crc {
            return None;
        }
        files.insert(name.to_string(), content);
    }
    Some(files)
}

fn deflate(content: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    encoder.write_all(content).and_then(|()| encoder.finish()).unwrap_or_default()
}

fn put16(out: &mut Vec<u8>, value: u16) {
    out.extend(value.to_le_bytes());
}

fn put32(out: &mut Vec<u8>, value: u32) {
    out.extend(value.to_le_bytes());
}

fn get16(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn get32(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_it_writes() {
        let files = Files::from([
            ("template.json".to_string(), b"{}".to_vec()),
            ("fonts/a.ttf".to_string(), vec![7; 100_000]),
            ("fonts/\u{e9}.ttf".to_string(), vec![]),
        ]);
        let archive = write(&files);
        assert!(archive.len() < 1000);
        assert_eq!(read(&archive).unwrap(), files);
        assert_eq!(write(&files), archive);
    }

    #[test]
    fn refuses_damaged_files() {
        let archive = write(&Files::from([("a".to_string(), b"hello hello hello hello".to_vec())]));
        for (damaged, message) in
            [(&archive[..archive.len() - 1], "damaged"), (b"%PDF-1.7", "is a PDF"), (b"", "isn't a")]
        {
            let error = read(damaged).unwrap_err();
            assert_eq!(error.code, Code::InvalidTemplate);
            assert!(error.message.contains(message));
        }
        // Changing any single byte either is noticed or doesn't matter, but never causes a crash.
        for i in 0..archive.len() {
            let mut damaged = archive.clone();
            damaged[i] ^= 0xFF;
            if let Ok(files) = read(&damaged) {
                assert!(files.values().all(|content| content == b"hello hello hello hello"));
            }
        }
    }
}
