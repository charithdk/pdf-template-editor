//! Uses the engine the way the libraries do.

use lopdf::{Document, LoadOptions, Object};
use pdf_template_engine::engine::Engine;
use pdf_template_engine::error::{Code, Error};
use serde_json::{Value, json};

mod common;
use common::{paragraph, template, with_fonts};

const DATE: &str = r#"{"date":"2026-12-22T10:00:00Z"}"#;

/// Opens a template and returns its sample data.
fn open(template: &Value) -> (Engine, String) {
    let mut engine = with_fonts();
    engine.open_document(template.to_string()).unwrap();
    let info: Value = serde_json::from_str(&engine.info().unwrap()).unwrap();
    (engine, info["sample"].to_string())
}

fn problems(error: &Error) -> Vec<String> {
    error.problems.iter().map(|p| format!("{} | {} | {}", p.path, p.code, p.message)).collect()
}

fn simple(texts: &[&str]) -> Value {
    common::simple(texts.iter().map(|text| paragraph(text)).collect())
}

#[test]
fn the_same_input_makes_the_same_file() {
    let (mut engine, sample) = open(&template("invoice"));
    let first = engine.render(&sample, DATE).unwrap();
    assert!(engine.render(&sample, DATE).unwrap() == first);
    assert!(open(&template("invoice")).0.render(&sample, DATE).unwrap() == first);
    let other = engine.render(&sample.replace("199", "198"), DATE).unwrap();
    let id = |pdf: &[u8]| Document::load_mem(pdf).unwrap().trailer.get(b"ID").unwrap().clone();
    assert_ne!(id(&other), id(&first));
}

#[test]
fn a_template_file_has_everything_it_needs() {
    let (mut engine, sample) = open(&template("languages"));
    let file = engine.save_file().unwrap();
    let mut copy = Engine::default();
    copy.open_file(&file).unwrap();
    assert_eq!(copy.document().unwrap(), engine.document().unwrap());
    assert!(copy.save_file().unwrap() == file);
    assert!(copy.render(&sample, DATE).unwrap() == engine.render(&sample, DATE).unwrap(), "both make the same PDF");

    // Fonts that nothing uses stay out: Carlito Italic isn't in the invoice.
    let small = open(&template("invoice")).0.save_file().unwrap();
    let has = |name: &[u8]| small.windows(name.len()).any(|w| w == name);
    assert!(has(b"fonts/Carlito-Bold.ttf") && !has(b"fonts/Carlito-Italic.ttf"));
}

#[test]
fn a_template_file_can_have_two_fonts_with_the_same_name() {
    // That happens with fonts from two PDFs. This is the same font for another family.
    let mut font = common::read("packages/pdf-template-editor/fonts/Carlito-Regular.ttf");
    let wide = |text: &str| text.encode_utf16().flat_map(u16::to_be_bytes).collect::<Vec<u8>>();
    let (old, new, rest) = (wide("Carlito"), wide("Carlata"), wide("-Regular"));
    for at in 0..font.len() - old.len() {
        if font[at..].starts_with(&old) && !font[at + old.len()..].starts_with(&rest) {
            font[at..at + old.len()].copy_from_slice(&new);
        }
    }
    let mut document = simple(&["One", "Two"]);
    document["body"][1]["content"][0]["font"] = json!("Carlata");
    let mut engine = with_fonts();
    engine.add_font(font).unwrap();
    engine.open_document(document.to_string()).unwrap();
    let file = engine.save_file().unwrap();
    let has = |name: &[u8]| file.windows(name.len()).any(|part| part == name);
    assert!(has(b"fonts/Carlito-Regular.ttf") && has(b"fonts/Carlito-Regular-2.ttf"));
    let mut copy = Engine::default();
    copy.open_file(&file).unwrap();
    assert!(copy.render("{}", DATE).unwrap() == engine.render("{}", DATE).unwrap(), "both make the same PDF");
}

#[test]
fn describes_the_inputs() {
    let info: Value = serde_json::from_str(&open(&template("invoice")).0.info().unwrap()).unwrap();
    assert_eq!((&info["title"], &info["language"]), (&json!("Invoice"), &json!("en-US")));
    assert_eq!(info["inputs"][3], json!({ "name": "customer.address", "type": "text", "required": false }));
    assert_eq!(info["inputs"][4]["fields"][2], json!({ "name": "price", "type": "number", "required": true }));
    assert_eq!(info["inputs"][6], json!({ "name": "paid", "type": "boolean", "required": false }));
    assert_eq!(info["sample"]["items"][1]["price"], json!(9.5));
}

#[test]
fn can_carry_its_template() {
    let (mut engine, sample) = open(&template("invoice"));
    let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/A-3a"],"includeTemplate":true}"#;
    let pdf = Document::load_mem(&engine.render(&sample, options).unwrap()).unwrap();
    let get = |dict: &lopdf::Dictionary, key: &[u8]| pdf.dereference(dict.get(key).unwrap()).unwrap().1.clone();
    let files = get(pdf.catalog().unwrap(), b"AF");
    let file = pdf.get_dictionary(files.as_array().unwrap()[0].as_reference().unwrap()).unwrap();
    assert_eq!(get(file, b"AFRelationship"), Object::Name(b"Source".to_vec()));
    let stream = get(get(file, b"EF").as_dict().unwrap(), b"F");
    let attached = stream.as_stream().unwrap().get_plain_content().unwrap();
    assert!(attached == engine.save_file().unwrap());
}

/// The text of an entry, which is there as ASCII or as UTF-16.
fn text_in(dict: &lopdf::Dictionary, key: &str) -> Option<String> {
    let bytes = dict.get(key.as_bytes()).ok()?.as_str().ok()?;
    Some(match bytes.strip_prefix(&[0xFE, 0xFF]) {
        Some(units) => {
            let units: Vec<u16> = units.chunks(2).map(|unit| u16::from_be_bytes([unit[0], unit[1]])).collect();
            String::from_utf16(&units).unwrap()
        }
        None => String::from_utf8(bytes.to_vec()).unwrap(),
    })
}

fn name_in(dict: &lopdf::Dictionary, key: &str) -> String {
    String::from_utf8(dict.get(key.as_bytes()).unwrap().as_name().unwrap().to_vec()).unwrap()
}

/// An entry of a dictionary, whether it's in it or somewhere else in the file.
fn entry(pdf: &Document, dict: &lopdf::Dictionary, key: &str) -> Object {
    pdf.dereference(dict.get(key.as_bytes()).unwrap()).unwrap().1.clone()
}

#[test]
fn says_what_the_document_is() {
    let mut document = simple(&["One"]);
    document["title"] = json!("Offer\u{ffff}");
    document["inputs"] = json!([{ "name": "number", "type": "number" }, { "name": "customer", "type": "text" }]);
    document["details"] = json!({
        "title": [
            { "text": " Offer " }, { "variable": "number", "format": { "type": "number", "decimals": 1 } },
            { "text": " for " }, { "variable": "customer" }
        ],
        "author": "Smith\u{b}& \u{1b}Sons\u{fffe}",
        "subject": [{ "variable": "customer" }],
        "keywords": "offer, ships"
    });
    let mut engine = open(&document).0;
    let mut details = |data: Value, options: &str| {
        let pdf = Document::load_mem(&engine.render(&data.to_string(), options).unwrap()).unwrap();
        let info = pdf.trailer.get(b"Info").ok().map(|_| {
            let info = entry(&pdf, &pdf.trailer, "Info");
            ["Title", "Author", "Subject", "Keywords"].map(|key| text_in(info.as_dict().unwrap(), key))
        });
        let metadata = entry(&pdf, pdf.catalog().unwrap(), "Metadata");
        let metadata = String::from_utf8(metadata.as_stream().unwrap().content.clone()).unwrap();
        let shown = metadata.lines().filter(|line| line.starts_with("<dc:") || line.starts_with("<pdf:K"));
        (info, shown.map(str::to_string).collect::<Vec<_>>())
    };
    let (info, metadata) = details(json!({ "number": 7, "customer": "Zoë\n<Ltd>" }), DATE);
    let expected = ["Offer 7.0 for Zoë <Ltd>", "Smith & Sons", "Zoë <Ltd>", "offer, ships"];
    assert_eq!(info.unwrap(), expected.map(|text| Some(text.to_string())));
    let expected = [
        "<dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">Offer 7.0 for Zoë &lt;Ltd&gt;</rdf:li></rdf:Alt></dc:title>",
        "<dc:description><rdf:Alt><rdf:li xml:lang=\"x-default\">Zoë &lt;Ltd&gt;</rdf:li></rdf:Alt></dc:description>",
        "<dc:creator><rdf:Seq><rdf:li>Smith &amp; Sons</rdf:li></rdf:Seq></dc:creator>",
        "<pdf:Keywords>offer, ships</pdf:Keywords>",
    ];
    assert_eq!(metadata, expected);
    // PDF 2.0 only has the metadata.
    let options = r#"{"date":"2026-12-22T10:00:00Z","version":"2.0"}"#;
    assert_eq!(details(json!({ "number": 7, "customer": "Zoë\n<Ltd>" }), options), (None, metadata));

    // Without a title for the PDF, it has that of the template.
    document["details"] = json!({ "title": [{ "variable": "customer" }] });
    let mut engine = open(&document).0;
    let pdf = load(&engine.render("{}", r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/UA-1"]}"#).unwrap());
    let info = entry(&pdf, &pdf.trailer, "Info");
    assert_eq!(text_in(info.as_dict().unwrap(), "Title").as_deref(), Some("Offer"));
    assert!(!info.as_dict().unwrap().has(b"Author"));

    document["details"] = json!({ "title": [{ "variable": "cusomer" }], "author": [{}] });
    let error = with_fonts().open_document(document.to_string()).unwrap_err();
    assert_eq!(
        problems(&error),
        [
            "details.title[0] | unknown-input | The text uses cusomer, which isn't in the list of inputs",
            "details.author[0] | bad-content | Each piece needs either \"text\" or \"variable\"",
        ]
    );
}

/// The bookmarks with their level, the number of their page and the height of their place on it.
fn bookmarks_of(pdf: &Document) -> Vec<String> {
    fn collect(pdf: &Document, parent: &lopdf::Dictionary, level: usize, found: &mut Vec<String>) -> i64 {
        let mut count = 0;
        let mut next = parent.get(b"First").ok().map(|first| first.as_reference().unwrap());
        let mut before = None;
        while let Some(id) = next {
            let bookmark = pdf.get_dictionary(id).unwrap();
            assert_eq!(bookmark.get(b"Prev").ok().map(|id| id.as_reference().unwrap()), before);
            let action = bookmark.get(b"A").ok().map(|action| action.as_dict().unwrap());
            let place = |target: &Object| {
                let target = target.as_array().unwrap();
                (target[0].as_reference().unwrap(), target[3].as_float().unwrap().round())
            };
            let (page, top) = place(action.map_or_else(|| bookmark.get(b"Dest"), |action| action.get(b"D")).unwrap());
            let page = *pdf.get_pages().iter().find(|(_, id)| **id == page).unwrap().0;
            let title = text_in(bookmark, "Title").unwrap();
            // The heading itself, if the bookmark leads to it.
            let tag = action.map(|action| place(action.get(b"SD").unwrap()).0);
            let tag = tag.map(|tag| name_in(pdf.get_dictionary(tag).unwrap(), "S"));
            found.push(format!("{}{title} ({page}, {top}){}", "  ".repeat(level), tag.unwrap_or_default()));
            count += 1 + collect(pdf, bookmark, level + 1, found);
            before = Some(id);
            next = bookmark.get(b"Next").ok().map(|next| next.as_reference().unwrap());
        }
        assert_eq!(parent.get(b"Last").ok().map(|last| last.as_reference().unwrap()), before);
        assert_eq!(parent.get(b"Count").map_or(0, |count| count.as_i64().unwrap()), count);
        count
    }
    let mut found = Vec::new();
    if let Ok(root) = pdf.catalog().unwrap().get(b"Outlines") {
        collect(pdf, pdf.get_dictionary(root.as_reference().unwrap()).unwrap(), 0, &mut found);
    }
    found
}

#[test]
fn pdf_programs_know_the_numbers_of_pages() {
    // For each label the page where it starts, its style, the first number and what stands before it.
    let labels = |numbers: Value, pages: usize| {
        let next = json!({ "type": "page-break" });
        let mut document = simple(&["One"]);
        document["body"] =
            json!((1..pages).fold(vec![paragraph("a")], |body, _| [body, vec![next.clone(), paragraph("a")]].concat()));
        document["pageNumbers"] = numbers;
        let pdf = Document::load_mem(&open(&document).0.render("{}", DATE).unwrap()).unwrap();
        assert_eq!(pdf.get_pages().len(), pages);
        let labels = pdf.catalog().unwrap().get(b"PageLabels").ok()?.as_dict().unwrap();
        let labels = labels.get(b"Nums").unwrap().as_array().unwrap().chunks(2).map(|pair| {
            let label = pair[1].as_dict().unwrap();
            let style = if label.has(b"S") { name_in(label, "S") } else { Default::default() };
            let start = label.get(b"St").map_or(0, |start| start.as_i64().unwrap());
            format!("{} {style}{start}{}", pair[0].as_i64().unwrap(), text_in(label, "P").unwrap_or_default())
        });
        Some(labels.collect::<Vec<_>>())
    };
    assert_eq!(labels(json!({}), 2), None);
    assert_eq!(labels(json!({ "format": "1", "start": 1 }), 2), None);
    assert_eq!(labels(json!({ "format": "i" }), 3).unwrap(), ["0 r1"]);
    assert_eq!(labels(json!({ "format": "I", "start": 4 }), 1).unwrap(), ["0 R4"]);
    assert_eq!(labels(json!({ "format": "A" }), 1).unwrap(), ["0 A1"]);
    // Labels can't count from 0, and letters end at some point.
    assert_eq!(labels(json!({ "start": 0 }), 3).unwrap(), ["0 00", "1 D1"]);
    assert_eq!(labels(json!({ "format": "a", "start": 259 }), 4).unwrap(), ["0 a259", "2 D261"]);
}

#[test]
fn headings_become_bookmarks() {
    let mut document = simple(&[]);
    document["fallbackFonts"] = json!(["Tajawal"]);
    for level in 1..=3 {
        let mut style = document["styles"]["normal"].clone();
        style["role"] = json!(format!("heading{level}"));
        document["styles"][format!("h{level}")] = style;
    }
    document["inputs"] = json!([{ "name": "items", "type": "list", "fields": [{ "name": "name", "type": "text" }] }]);
    let heading = |level: u8, text: &str| json!({ "type": "paragraph", "style": format!("h{level}"), "content": [{ "text": text }] });
    let mut numbered = heading(1, "Numbered");
    numbered["list"] = json!({ "type": "number", "level": 0, "start": 4 });
    let mut picture = heading(2, "With ");
    let code = json!({ "kind": "qr", "content": "x", "width": 10, "height": 10, "alt": "a  code" });
    picture["content"].as_array_mut().unwrap().push(json!({ "barcode": code }));
    document["header"] = json!([heading(1, "Not in the text")]);
    document["body"] = json!([
        heading(2, "Starts low"),
        heading(1, "One\nmore"),
        { "type": "table", "columns": [100], "headerRows": 1, "rows": [
            { "cells": [{ "content": [heading(3, "In a table")] }] },
            { "repeat": "items", "cells": [{ "content": [{ "type": "paragraph", "style": "h2", "content": [{ "variable": "items.name" }] }] }] }
        ] },
        heading(2, "  "),
        { "type": "page-break" },
        paragraph("Text"),
        numbered,
        picture,
        heading(3, &"very ".repeat(60)),
        { "type": "shape", "shape": "rectangle", "width": 100, "height": 40, "content": [heading(1, "حساب")] }
    ]);
    let data = json!({ "items": [{ "name": "First" }, {}, { "name": "Second" }] }).to_string();
    let long = "very ".repeat(40).trim_end().to_string() + "…";
    let line = format!("    {long}");
    let expected = [
        ("Starts low", 1, "H1"),
        ("One more", 1, "H1"),
        ("  In a table", 1, "H2"),
        ("  First", 1, "H2"),
        ("  Second", 1, "H2"),
        ("4. Numbered", 2, "H1"),
        ("  With a code", 2, "H2"),
        (&line, 2, "H3"),
        ("حساب", 2, "H1"),
    ];
    let mut engine = open(&document).0;
    let mut found = |options: &str| {
        let pdf = Document::load_mem(&engine.render(&data, options).unwrap()).unwrap();
        let found = bookmarks_of(&pdf);
        let tops =
            found.iter().map(|line| line.rsplit_once(", ").unwrap().1.split_once(')').unwrap().0.parse().unwrap());
        let tops: Vec<f32> = tops.collect();
        // The text starts 92 points below the top edge, and the bookmark leads to a place a little higher.
        assert_eq!((tops[0], tops[5] < tops[0]), (842.0 - 92.0 + 8.0, true));
        assert!(tops[..5].is_sorted_by(|a, b| a > b) && tops[5..].is_sorted_by(|a, b| a > b), "{tops:?}");
        let without_tops = |line: &String| {
            let (start, rest) = line.rsplit_once(", ").unwrap();
            format!("{start}){}", rest.split_once(')').unwrap().1)
        };
        (found.iter().map(without_tops).collect::<Vec<_>>(), pdf.catalog().unwrap().has(b"PageMode"))
    };
    let lines = |with_tags: bool| {
        expected.map(|(title, page, tag)| format!("{title} ({page}){}", if with_tags { tag } else { "" })).to_vec()
    };
    assert_eq!(found(DATE), (lines(false), false));
    assert_eq!(found(r#"{"date":"2026-12-22T10:00:00Z","version":"2.0"}"#), (lines(true), false));

    for (choice, count, is_shown) in [("headings", 9, false), ("shown", 9, true), ("none", 0, false)] {
        document["bookmarks"] = json!(choice);
        let pdf = Document::load_mem(&open(&document).0.render(&data, DATE).unwrap()).unwrap();
        assert_eq!((bookmarks_of(&pdf).len(), pdf.catalog().unwrap().has(b"PageMode")), (count, is_shown), "{choice}");
    }
    // Without a heading, there's nothing to show.
    let mut plain = simple(&["One"]);
    plain["bookmarks"] = json!("shown");
    let pdf = Document::load_mem(&open(&plain).0.render("{}", DATE).unwrap()).unwrap();
    assert!(!pdf.catalog().unwrap().has(b"Outlines") && !pdf.catalog().unwrap().has(b"PageMode"));
}

#[test]
fn carries_files_along() {
    let mut document = simple(&["One"]);
    document["attachments"] = json!([
        { "file": "attachments/terms.txt" },
        { "file": "attachments/2.bin", "name": "Ünits.csv", "description": "All units", "relationship": "supplement" },
        { "file": "attachments/2.bin", "name": "again", "type": "x/y" }
    ]);
    let mut engine = with_fonts();
    let error = engine.open_document(document.to_string()).unwrap_err();
    assert_eq!(error.message, "The template needs the attachment attachments/terms.txt, which isn't included.");
    let error = engine.add_attachment("images/a.txt".into(), vec![]).unwrap_err();
    assert_eq!(
        error.message,
        "The name of an attachment must start with \"attachments/\", but it is \"images/a.txt\"."
    );
    engine.add_attachment("attachments/terms.txt".into(), b"Pay soon".to_vec()).unwrap();
    engine.add_attachment("attachments/2.bin".into(), vec![0, 1, 2]).unwrap();
    engine.add_attachment("attachments/unused.txt".into(), b"nobody needs this".to_vec()).unwrap();
    engine.open_document(document.to_string()).unwrap();

    // They come along in the template file.
    let file = engine.save_file().unwrap();
    let mut copy = Engine::default();
    copy.open_file(&file).unwrap();
    assert_eq!(copy.attachment("attachments/2.bin").unwrap(), [0, 1, 2]);
    assert_eq!(
        copy.attachment("attachments/unused.txt").unwrap_err().message,
        "There is no attachment called attachments/unused.txt."
    );

    let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/A-4f"],"attachments":[
        {"name":"invoice.xml","content":"PGEvPg==","relationship":"alternative","description":"The same as data"}
    ]}"#;
    let made = copy.render("{}", options).unwrap();
    assert!(engine.render("{}", options).unwrap() == made, "both make the same PDF");
    let pdf = Document::load_mem(&made).unwrap();
    let catalog = pdf.catalog().unwrap();
    let describe = |file: &Object| {
        let file = pdf.dereference(file).unwrap().1.as_dict().unwrap();
        assert_eq!((text_in(file, "F"), name_in(file, "Type")), (text_in(file, "UF"), "Filespec".into()));
        let stream = entry(&pdf, entry(&pdf, file, "EF").as_dict().unwrap(), "F");
        let stream = stream.as_stream().unwrap();
        let content = stream.get_plain_content().unwrap();
        let size = entry(&pdf, &stream.dict, "Params").as_dict().unwrap().get(b"Size").unwrap().as_i64().unwrap();
        assert_eq!(size, content.len() as i64);
        let (title, description) = (text_in(file, "UF").unwrap(), text_in(file, "Desc").unwrap());
        let kind = name_in(&stream.dict, "Subtype");
        format!("{title} | {description} | {} | {kind} | {content:?}", name_in(file, "AFRelationship"))
    };
    let expected = [
        "terms.txt | terms.txt | Unspecified | text/plain | [80, 97, 121, 32, 115, 111, 111, 110]",
        "Ünits.csv | All units | Supplement | text/csv | [0, 1, 2]",
        "again | again | Unspecified | x/y | [0, 1, 2]",
        "invoice.xml | The same as data | Alternative | text/xml | [60, 97, 47, 62]",
    ];
    let files = entry(&pdf, catalog, "AF");
    assert_eq!(files.as_array().unwrap().iter().map(describe).collect::<Vec<_>>(), expected);
    // PDF programs search the names, so they are in the order of their bytes, and all of them written in the same way.
    let names = entry(&pdf, entry(&pdf, catalog, "Names").as_dict().unwrap(), "EmbeddedFiles");
    let names = entry(&pdf, names.as_dict().unwrap(), "Names");
    let names: Vec<_> = names.as_array().unwrap().chunks(2).map(|pair| (pair[0].as_str().unwrap(), &pair[1])).collect();
    assert!(names.is_sorted_by_key(|(name, _)| *name));
    assert!(names.iter().all(|(name, _)| name.starts_with(b"\xFE\xFF")));
    let sorted: Vec<String> = names.iter().map(|(_, file)| describe(file)).collect();
    assert_eq!(sorted, [2, 3, 0, 1].map(|i| expected[i]));

    // One standard allows no attachments, and every name can only be there once.
    let mut fails = |options: Value| {
        let error = copy.render("{}", &options.to_string()).unwrap_err();
        assert_eq!(error.code, Code::InvalidOptions);
        error.message
    };
    let date = "2026-12-22T10:00:00Z";
    let message = "PDF/A-4 doesn't allow attachments. Use PDF/A-4f.";
    assert_eq!(fails(json!({ "date": date, "standards": ["PDF/A-4"] })), message);
    let same = json!([{ "name": "Ünits.csv", "content": "" }]);
    assert_eq!(fails(json!({ "date": date, "attachments": same })), "There are two attachments called Ünits.csv.");
}

#[test]
fn locks_pdfs() {
    // 32 bytes in Base64.
    let random = |letter: &str| letter.repeat(43) + "=";
    let options = |change: Value| {
        let mut options = json!({ "date": "2026-12-22T10:00:00Z", "includeTemplate": true, "random": random("A") });
        options.as_object_mut().unwrap().extend(change.as_object().unwrap().clone());
        options.to_string()
    };
    let unlock = |pdf: &[u8], password| Document::load_mem_with_options(pdf, LoadOptions::with_password(password));
    let (mut engine, sample) = open(&template("invoice"));
    let with_template = r#"{"date":"2026-12-22T10:00:00Z","includeTemplate":true}"#;
    let open = Document::load_mem(&engine.render(&sample, with_template).unwrap()).unwrap();
    let locked = engine.render(&sample, &options(json!({ "password": "secret" }))).unwrap();
    assert!(engine.render(&sample, &options(json!({ "password": "secret" }))).unwrap() == locked);

    // With the password, everything is as in the PDF without one.
    assert!(unlock(&locked, "Secret").is_err());
    let unlocked = unlock(&locked, "secret").unwrap();
    for (id, object) in &open.objects {
        // Streams of these two kinds only say where the other objects are.
        let is_list = |stream: &lopdf::Stream| stream.dict.has_type(b"XRef") || stream.dict.has_type(b"ObjStm");
        if object.as_stream().is_ok_and(is_list) {
            continue;
        }
        let mut same = unlocked.get_object(*id).unwrap().clone();
        if let Ok(stream) = object.as_stream() {
            let content = same.as_stream().unwrap().get_plain_content().unwrap();
            assert!(content == stream.get_plain_content().unwrap(), "{id:?}");
        } else {
            // The catalog says that this isn't something that every PDF 1.7 can have.
            if let Some(extensions) = same.as_dict_mut().ok().and_then(|dict| dict.remove(b"Extensions")) {
                assert_eq!(format!("{extensions:?}"), "<</ADBE <</BaseVersion /1.7/ExtensionLevel 8>>>>");
            }
            assert_eq!(same, *object, "{id:?}");
        }
    }

    // Other random numbers change everything that is locked.
    let other = engine.render(&sample, &options(json!({ "password": "secret", "random": random("E") }))).unwrap();
    let raw = |pdf: &[u8]| {
        let pdf = Document::load_mem(pdf).unwrap();
        let entries = pdf.get_encrypted().unwrap();
        ["U", "UE", "O", "OE", "Perms"].map(|key| entry(&pdf, entries, key).as_str().unwrap().to_vec())
    };
    assert!(raw(&locked).iter().zip(raw(&other)).all(|(one, other)| *one != other));

    // What people can do depends on the password.
    let mut rights = |change: Value| {
        let pdf = engine.render(&sample, &options(change)).unwrap();
        let bits = |password| {
            let pdf = unlock(&pdf, password).ok()?;
            Some(pdf.encryption_state.unwrap().permissions().bits() as i32)
        };
        (bits(""), bits("secret"), bits("boss"))
    };
    let all = -4;
    assert_eq!(rights(json!({ "password": "secret" })), (None, Some(all), None));
    for (permission, bits) in [
        ("print", 1 << 2 | 1 << 11),
        ("print-draft", 1 << 2),
        ("copy", 1 << 4),
        ("change", 1 << 3 | 1 << 5 | 1 << 8 | 1 << 10),
        ("comment", 1 << 5 | 1 << 8),
        ("fill-in", 1 << 8),
        ("arrange-pages", 1 << 10),
    ] {
        // Screen readers can always read the text.
        let some = Some(bits | 1 << 9 | !0xF3F);
        // Here nobody needs a password, so lopdf accepts any.
        assert_eq!(rights(json!({ "permissions": [permission] })), (some, some, some), "{permission}");
        let both = json!({ "password": "secret", "ownerPassword": "boss", "permissions": [permission] });
        assert_eq!(rights(both), (None, some, some), "{permission}");
    }

    let mut fails = |change: Value| {
        let error = engine.render(&sample, &options(change)).unwrap_err();
        assert_eq!(error.code, Code::InvalidOptions);
        error.message
    };
    assert_eq!(fails(json!({ "password": "" })), "The password is empty.");
    assert_eq!(
        fails(json!({ "password": "a", "ownerPassword": "a\u{301}" })),
        "The owner password has a character that doesn't work in every PDF program: \"\\u{301}\". Latin, Greek and Cyrillic \
         letters, digits and the usual signs do."
    );
    assert_eq!(
        fails(json!({ "password": "a".repeat(128) })),
        "The password is too long. It can have 127 letters at most, or half as many if they aren't from A to Z."
    );
    assert_eq!(
        fails(json!({ "ownerPassword": "boss" })),
        "An owner password alone protects nothing. Add a password, or permissions that say what others can do."
    );
    assert_eq!(
        fails(json!({ "password": "a", "ownerPassword": "a", "permissions": [] })),
        "With the same password for the owner and everybody else, the permissions would have no effect."
    );
    assert_eq!(
        fails(json!({ "permissions": [], "standards": ["PDF/A-4"] })),
        "PDF/A allows no passwords and no permissions, because everybody has to be able to use the file."
    );
    assert_eq!(fails(json!({ "password": "a", "random": "AAAA" })), "Locking a PDF needs 32 random bytes.");
}

#[test]
fn refuses_what_would_make_a_wrong_pdf() {
    let (mut engine, sample) = open(&template("invoice"));
    let error = engine.render("{}", DATE).unwrap_err();
    assert_eq!(error.code, Code::InvalidData);
    assert_eq!(error.problems.len(), 5);
    assert_eq!(engine.render(&sample, "{}").unwrap_err().code, Code::InvalidOptions);

    // A letter that no font has. The message says where it is in the data.
    let mut data: Value = serde_json::from_str(&sample).unwrap();
    data["items"][1]["description"] = json!("Poster 漢");
    let error = engine.render(&data.to_string(), DATE).unwrap_err();
    assert_eq!(error.code, Code::InvalidData);
    assert_eq!(
        problems(&error),
        [
            "items[1].description | missing-letter | items[1].description contains \"漢\" (U+6F22), which none of the template's fonts has"
        ]
    );
    let error = open(&simple(&["漢", "漢"])).0.render("{}", DATE).unwrap_err();
    assert_eq!(error.code, Code::InvalidTemplate);
    assert_eq!(
        problems(&error),
        [" | missing-letter | The template's text contains \"漢\" (U+6F22), which none of the template's fonts has"]
    );

    let mut unknown_font = simple(&["a"]);
    unknown_font["styles"]["normal"]["font"] = json!("Comic Sans MS");
    let error = with_fonts().open_document(unknown_font.to_string()).unwrap_err();
    assert_eq!(error.message, "The template needs the font Comic Sans MS, which isn't included.");
    assert_eq!(Engine::default().render("{}", DATE).unwrap_err().message, "No template is open.");
}

#[test]
fn claims_only_standards_that_the_document_meets() {
    let mut t = simple(&["One"]);
    t["title"] = json!(" ");
    let mut engine = open(&t).0;
    let render = |engine: &mut Engine, standard: &str| {
        engine.render("{}", &json!({ "date": "2026-12-22T10:00:00Z", "standards": [standard] }).to_string())
    };
    let error = render(&mut engine, "PDF/UA-2").unwrap_err();
    assert_eq!(
        problems(&error),
        ["title | missing-title | An accessible PDF needs a title, and the template has none"]
    );
    assert!(render(&mut engine, "PDF/A-3a").is_ok());
}

/// All tags and what they are inside of, such as `Document(H1 P)`.
fn tags_of(pdf: &Document) -> String {
    fn describe(pdf: &Document, object: &Object) -> Vec<String> {
        match pdf.dereference(object).unwrap().1 {
            Object::Array(kids) => kids.iter().flat_map(|kid| describe(pdf, kid)).collect(),
            Object::Dictionary(tag) if tag.has(b"S") => {
                let kids = tag.get(b"K").map(|kids| describe(pdf, kids).join(" ")).unwrap_or_default();
                let name = name_in(tag, "S");
                vec![if kids.is_empty() { name } else { format!("{name}({kids})") }]
            }
            _ => Vec::new(), // text on a page
        }
    }
    let root = entry(pdf, pdf.catalog().unwrap(), "StructTreeRoot");
    describe(pdf, root.as_dict().unwrap().get(b"K").unwrap()).join(" ")
}

#[test]
fn tags_follow_the_rules() {
    let tags = |t: &Value, data: &str| {
        let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/UA-1"]}"#;
        tags_of(&load(&open(t).0.render(data, options).unwrap()))
    };
    // Headings never skip a level, as PDF/UA-1 demands.
    let mut t = simple(&["One", "Two", "Text", "Three", "Four", "Five", "Six"]);
    let mut lower = t["styles"]["heading2"].clone();
    lower["role"] = json!("heading5");
    t["styles"]["heading5"] = lower;
    for (block, style) in [(0, "heading2"), (1, "heading5"), (3, "heading1"), (4, "heading5"), (5, "heading2")] {
        t["body"][block]["style"] = json!(style);
    }
    assert_eq!(tags(&t, "{}"), "Document(H1 H2 P H1 H2 H2 P)");

    // Tables that only put things next to each other are read like the texts in them.
    let cell = |text: &str| json!({ "content": [paragraph(text)] });
    let row = json!({ "cells": [cell("A"), cell("B")] });
    let mut t = simple(&["Text"]);
    t["body"].as_array_mut().unwrap().push(json!({ "type": "table", "columns": [1, 1], "rows": [row] }));
    assert_eq!(tags(&t, "{}"), "Document(P P P)");
    t["body"][1]["headerColumns"] = json!(1);
    assert_eq!(tags(&t, "{}"), "Document(P Table(TR(TH(P) TD(P))))");
    t["body"][1]["layout"] = json!(true);
    t["body"][1]["rows"] = json!([row, row]);
    assert_eq!(tags(&t, "{}"), "Document(P P P P P)");
    t["body"][1]["layout"] = json!(false);
    t["body"][1]["headerColumns"] = json!(0);
    assert_eq!(tags(&t, "{}"), "Document(P Table(TR(TD(P) TD(P)) TR(TD(P) TD(P))))");

    // A table can be empty, but its tag can't.
    t["inputs"] = json!([{ "name": "items", "type": "list", "fields": [{ "name": "name", "type": "text" }] }]);
    t["body"][1]["rows"] = json!([{ "repeat": "items", "cells": [cell("A"), cell("B")] }]);
    assert_eq!(tags(&t, "{}"), "Document(P)");
    assert_eq!(tags(&t, r#"{ "items": [{}] }"#), "Document(P P P)");
    assert_eq!(tags(&t, r#"{ "items": [{}, {}] }"#), "Document(P Table(TR(TD(P) TD(P)) TR(TD(P) TD(P))))");
}

#[test]
fn signs_of_icon_fonts_are_not_read() {
    let pdf = load(&open(&simple(&["A \u{f8ff} B"])).0.render("{}", DATE).unwrap());
    let page = pdf.get_pages()[&1];
    let content = String::from_utf8(pdf.get_page_content(page)).unwrap();
    let marked: Vec<&str> = content.split("/Span <</ActualText ()>> BDC").collect();
    assert_eq!(marked.len(), 2, "{content}");
    // Nothing but the sign is in there.
    let sign = marked[1].split("EMC").next().unwrap();
    assert_eq!(sign.matches("Tj").count() + sign.matches("TJ").count(), 1, "{sign}");
}

/// Everything in a PDF that has a certain entry, such as `/Type /Font`.
fn all_with(pdf: &Document, key: &str, value: &str) -> Vec<lopdf::Dictionary> {
    let dicts = pdf.objects.values().filter_map(|object| match object {
        Object::Dictionary(dict) => Some(dict),
        Object::Stream(stream) => Some(&stream.dict),
        _ => None,
    });
    let is_match = |dict: &&lopdf::Dictionary| {
        dict.get(key.as_bytes()).and_then(Object::as_name).is_ok_and(|n| n == value.as_bytes())
    };
    dicts.filter(is_match).cloned().collect()
}

fn load(pdf: &[u8]) -> Document {
    Document::load_mem(pdf).unwrap()
}

#[test]
fn a_template_file_brings_its_images() {
    let (mut engine, sample) = open(&template("features"));
    let file = engine.save_file().unwrap();
    let mut copy = Engine::default();
    copy.open_file(&file).unwrap();
    assert!(copy.image("images/logo.png").unwrap() == common::read("parity/images/logo.png"));
    let pdf = copy.render(&sample, DATE).unwrap();
    assert!(pdf == engine.render(&sample, DATE).unwrap());
    // Each image is there once, however often it's used, and its transparency is one of its own.
    let images = all_with(&load(&pdf), "Subtype", "Image");
    let has = |key: &str| images.iter().filter(|image| image.has(key.as_bytes())).count();
    assert_eq!((images.len(), has("SMask")), (3, 1));

    let mut t = simple(&["a"]);
    t["body"][0]["content"] = json!([{ "image": { "source": "images/gone.png", "width": 10, "height": 10 } }]);
    let error = with_fonts().open_document(t.to_string()).unwrap_err();
    assert_eq!(error.message, "The template needs the image images/gone.png, which isn't included.");
    assert_eq!(with_fonts().image("images/gone.png").unwrap_err().code, Code::InvalidImage);
}

#[test]
fn says_which_image_is_damaged_or_has_no_description() {
    let mut t = simple(&["a"]);
    t["body"][0]["content"] = json!([{ "image": { "source": "images/half.png", "width": 10, "height": 10 } }]);
    let mut engine = with_fonts();
    let logo = common::read("parity/images/logo.png");
    engine.add_image(Some("images/half.png".into()), logo[..logo.len() / 2].to_vec()).unwrap();
    engine.open_document(t.to_string()).unwrap();
    let error = engine.render("{}", DATE).unwrap_err();
    assert_eq!(error.code, Code::InvalidTemplate);
    assert_eq!(error.message, "The image images/half.png is damaged.");

    t["body"][0]["content"][0]["image"]["source"] = json!("images/logo.png");
    let mut engine = open(&t).0;
    let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/UA-1"]}"#;
    let error = engine.render("{}", options).unwrap_err();
    assert_eq!(error.problems[0].code, "missing-description");
    assert!(engine.render("{}", DATE).is_ok());
}

#[test]
fn takes_images_from_the_data() {
    let mut t = simple(&["a"]);
    t["inputs"] = json!([
        { "name": "logo", "type": "image", "required": true },
        { "name": "items", "type": "list", "fields": [{ "name": "photo", "type": "image" }] }
    ]);
    t["sample"] = json!({ "logo": "images/logo.png" });
    let image = json!({ "type": "image", "variable": "logo", "width": 20, "height": 10 });
    let photo = json!({ "type": "image", "variable": "items.photo", "width": 20, "height": 10, "fit": "cover" });
    t["body"] = json!([image, { "type": "section", "repeat": "items", "content": [photo] }]);
    let (mut engine, _) = open(&t);
    let content = |path: &str| {
        let letters = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let encode = |part: &[u8]| {
            let bits = part.iter().fold(0u32, |bits, byte| bits << 8 | u32::from(*byte)) << (8 * (3 - part.len()));
            (0..=part.len()).map(|i| letters[(bits >> (18 - 6 * i)) as usize & 63] as char).collect::<String>()
        };
        common::read(path).chunks(3).map(encode).collect::<String>()
    };
    let (logo, photo) = (content("parity/images/logo.png"), content("parity/images/hills.jpg"));
    let with_type = format!("data:image/jpeg;base64,{photo}");
    let items = json!([{ "photo": photo }, {}, { "photo": with_type }, { "photo": "images/logo.png" }]);
    let data = json!({ "logo": logo, "items": items });
    let pdf = engine.render(&data.to_string(), DATE).unwrap();
    // The photo is in the PDF once. The logo is there twice, because one of them is the template's own.
    assert_eq!(all_with(&load(&pdf), "Subtype", "Image").iter().filter(|image| !image.has(b"SMask")).count(), 3);
    assert!(engine.check_data(&data.to_string()).unwrap().is_empty());
    // The next PDF has nothing left of it.
    let smaller = engine.render(r#"{ "logo": "images/logo.png" }"#, DATE).unwrap();
    assert_eq!(all_with(&load(&smaller), "Subtype", "Image").iter().filter(|image| image.has(b"SMask")).count(), 1);
    let error = engine.render(r#"{ "logo": "images/other.png" }"#, DATE).unwrap_err();
    let text =
        "logo | wrong-type | logo must be the content of a PNG, JPEG or SVG image, but it is \"images/other.png\"";
    assert_eq!(problems(&error), [text]);

    // A description is needed for an accessible PDF, but not where there's no image.
    let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/UA-1"]}"#;
    let error = engine.render(&data.to_string(), options).unwrap_err();
    let paths: Vec<&str> = error.problems.iter().map(|problem| problem.message.as_str()).collect();
    assert_eq!(paths.len(), 2);
    assert!(paths[0].ends_with(". logo has neither") && paths[1].ends_with(". items.photo has neither"), "{paths:?}");
}

#[test]
fn draws_svg_images_as_shapes() {
    let mut t = simple(&["a"]);
    t["inputs"] = json!([{ "name": "months", "type": "list", "fields": [{ "name": "chart", "type": "image" }] }]);
    t["sample"] = json!({ "months": [{ "chart": "images/chart.svg" }] });
    let chart = json!({ "type": "image", "variable": "months.chart", "width": 60, "height": 30 });
    t["body"] = json!([{ "type": "section", "repeat": "months", "content": [chart] }]);
    let mut engine = with_fonts();
    let sample = br##"<svg viewBox="0 0 20 10"><path d="M0 9h20" stroke="#257de0"/><text y="5">Sample</text></svg>"##;
    engine.add_image(Some("images/chart.svg".into()), sample.to_vec()).unwrap();
    engine.open_document(t.to_string()).unwrap();
    let chart = |text: &str| json!({ "chart": format!("<svg viewBox='0 0 20 10'><text y='5'>{text}</text></svg>") });
    let of_the_template = json!({ "chart": "images/chart.svg" });
    let data = json!({ "months": [chart("Ab"), chart("Cd"), chart("Ab"), of_the_template] }).to_string();
    let pdf = engine.render(&data, DATE).unwrap();
    // Each one is in the PDF once, and neither has pixels nor needs a font.
    let drawn = load(&pdf);
    assert_eq!(all_with(&drawn, "Subtype", "Form").len(), 3);
    assert!(all_with(&drawn, "Subtype", "Image").is_empty() && all_with(&drawn, "Type", "Font").is_empty());

    // The file has the image as it will be printed, so its text looks the same where this font is missing.
    let mut copy = Engine::default();
    copy.open_file(&engine.save_file().unwrap()).unwrap();
    let ready = copy.image("images/chart.svg").unwrap().to_vec();
    assert!(ready == engine.image("images/chart.svg").unwrap() && !ready.windows(5).any(|part| part == b"<text"));
    assert!(copy.render(&data, DATE).unwrap() == pdf);

    let lost = json!({ "months": [chart("Ab"), chart("漢"), { "chart": "<svg><rect/>" }] }).to_string();
    let expected = ["months[1].chart | missing-letter | ", "months[2].chart | bad-image | "];
    let found = problems(&engine.render(&lost, DATE).unwrap_err());
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(expected.iter().zip(&found).all(|(expected, found)| found.starts_with(expected)), "{found:?}");
}

#[test]
fn checks_data_without_making_a_pdf() {
    let mut t = simple(&["a"]);
    t["inputs"] = json!([
        { "name": "due", "type": "date", "required": true },
        { "name": "items", "type": "list", "fields": [{ "name": "ean", "type": "text" }, { "name": "price", "type": "number" }] }
    ]);
    let barcode = json!({ "kind": "ean-8", "content": [{ "variable": "items.ean" }], "width": 60, "height": 30 });
    t["body"] = json!([{ "type": "section", "repeat": "items", "content": [
        { "type": "paragraph", "content": [{ "barcode": barcode }, { "variable": "items.price" }] }
    ] }]);
    let (mut engine, _) = open(&t);
    let mut check = |data: &str| -> Vec<String> {
        let problems = engine.check_data(data).unwrap();
        problems.iter().map(|p| format!("{} | {} | {}", p.path, p.code, p.message)).collect()
    };
    assert_eq!(check(r#"{ "due": "2026-12-24", "items": [{ "ean": "96385074", "price": 1.50 }] }"#), [""; 0]);
    assert_eq!(
        check(r#"{ "due": "24.12.2026", "items": [{ "price": "1,50" }, 5] }"#),
        [
            "due | wrong-type | due must be a date like 2026-12-24, but it is \"24.12.2026\"",
            "items[0].price | wrong-type | items[0].price must be a number, but it is \"1,50\"",
            "items[1] | wrong-type | items[1] must be an object with a value for each field, but it is the number 5",
        ]
    );
    assert_eq!(
        check(r#"{ "due": "2026-12-24", "items": [{ "ean": "123" }, { "ean": "96385075" }] }"#).len(),
        2,
        "what a barcode can't hold is found, too"
    );
    assert_eq!(check("[]"), [" | invalid-data | The data must be an object with a value for each input"]);
    assert!(check("{")[0].starts_with(" | invalid-data | The data isn't valid JSON: "));
    assert_eq!(check("{}"), ["due | missing | due is missing"]);
}

#[test]
fn finds_what_would_only_show_up_on_the_pages() {
    let mut t = simple(&["a"]);
    t["inputs"] = json!([{ "name": "note", "type": "text" }]);
    let note = json!([{ "type": "paragraph", "content": [{ "variable": "note" }] }]);
    let text_box = json!({ "type": "shape", "shape": "rectangle", "width": 60, "height": 30, "content": note });
    t["body"] = json!([{ "type": "paragraph", "content": [{ "variable": "note" }] }, text_box]);
    let (mut engine, _) = open(&t);
    let data = |note: &str| json!({ "note": note }).to_string();
    let letter = "note | missing-letter | note contains \"日\" (U+65E5), which none of the template's fonts has";
    let too_long = " | too-long | The text in the text box at body[1] is longer than a page";
    for (note, found) in [
        ("fine", vec![]),
        ("日", vec![letter]),
        (&"long ".repeat(400), vec![too_long]),
        (&format!("日 {}", "long ".repeat(400)), vec![too_long, letter]),
    ] {
        let list = engine.check_data(&data(note)).unwrap();
        let shown: Vec<String> = list.iter().map(|p| format!("{} | {} | {}", p.path, p.code, p.message)).collect();
        assert_eq!(shown, found);
        // Making the PDF fails for the same reasons.
        match engine.render(&data(note), DATE) {
            Ok(_) => assert!(list.is_empty()),
            Err(error) => assert_eq!(error.problems, list),
        }
    }

    // No data can make up for a mistake in the template.
    t["body"] = json!([{ "type": "paragraph", "content": [{ "text": "日" }] }]);
    let error = open(&t).0.check_data("{}").unwrap_err();
    assert_eq!((error.code, problems(&error).len()), (Code::InvalidTemplate, 1));
}

#[test]
fn shows_what_a_format_does() {
    let engine = Engine::default();
    let print = |value: Value, format: Value| {
        let printed = engine.print_value(&value.to_string(), &format.to_string(), "de").unwrap();
        serde_json::to_value(printed).unwrap()
    };
    let money = json!({ "type": "number", "decimals": 2, "decimalMark": ",", "groupMark": ".", "suffix": " €" });
    assert_eq!(print(json!(-1234.5), money), json!({ "text": "-1.234,50 €" }));
    let date = |pattern: &str| json!({ "type": "date", "pattern": pattern });
    assert_eq!(print(json!("2026-12-24"), date("EEEE, d. MMMM y")), json!({ "text": "Donnerstag, 24. Dezember 2026" }));
    assert_eq!(print(json!("soon"), date("y")), json!({}));
    let problem = print(json!("2026-12-24"), date("dd.MM.jjjj"))["problem"].as_str().unwrap().to_string();
    assert!(problem.contains("jjjj"), "{problem}");
    assert!(engine.print_value("1", r#"{ "type": "money" }"#, "en").is_err());
}

#[test]
fn says_which_barcodes_cannot_be_made() {
    let barcode = json!({ "kind": "ean-8", "content": [{ "variable": "items.ean" }], "width": 60, "height": 30 });
    let cell = json!({ "content": [{ "type": "paragraph", "content": [{ "barcode": barcode }] }] });
    let mut t = simple(&[]);
    t["inputs"] = json!([{ "name": "items", "type": "list", "fields": [{ "name": "ean", "type": "text" }] }]);
    t["body"] = json!([{ "type": "table", "columns": [1], "rows": [{ "repeat": "items", "cells": [cell] }] }]);
    let mut engine = open(&t).0;
    let data = |codes: &[&str]| json!({ "items": codes.iter().map(|ean| json!({ "ean": ean })).collect::<Vec<_>>() });
    let error = engine.render(&data(&["20000004", "20000005", "", "7"]).to_string(), DATE).unwrap_err();
    assert_eq!(error.code, Code::InvalidData);
    assert_eq!(
        problems(&error),
        [
            "items[1].ean | bad-barcode | The EAN-8 barcode with items[1].ean has the wrong check digit: \"20000005\" should end with 4",
            "items[3].ean | bad-barcode | The EAN-8 barcode with items[3].ean must have 8 digits, not \"7\"",
        ]
    );
    assert_eq!(engine.check_barcode("qr", "7").unwrap(), None);
    assert_eq!(engine.check_barcode("ean-8", "7").unwrap().unwrap(), "The EAN-8 barcode must have 8 digits, not \"7\"");
    assert!(engine.check_barcode("aztec", "7").unwrap_err().message.contains("unknown variant `aztec`"));
    let standards = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/UA-1"]}"#;
    t["title"] = json!("Codes");
    let pdf = open(&t).0.render(&data(&["20000004", ""]).to_string(), standards).unwrap();
    let figures = all_with(&load(&pdf), "S", "Figure");
    assert_eq!(figures.len(), 1, "an empty one isn't there");
    assert_eq!(figures[0].get(b"Alt").unwrap().as_str().unwrap(), b"Barcode: 20000004");
}

/// The fields of a form, by their whole names, and how many places they have.
fn fields_of(pdf: &Document) -> std::collections::BTreeMap<String, (lopdf::Dictionary, usize)> {
    fn collect(
        pdf: &Document,
        fields: &Object,
        around: &str,
        out: &mut std::collections::BTreeMap<String, (lopdf::Dictionary, usize)>,
    ) {
        for field in fields.as_array().unwrap() {
            let id = field.as_reference().unwrap();
            let field = pdf.get_dictionary(id).unwrap();
            let name = lopdf::decode_text_string(field.get(b"T").unwrap()).unwrap();
            let name = if around.is_empty() { name } else { format!("{around}.{name}") };
            let kids = field.get(b"Kids").and_then(Object::as_array).map(Vec::as_slice).unwrap_or_default();
            let kid = |kid: &Object| pdf.get_dictionary(kid.as_reference().unwrap()).unwrap().clone();
            assert!(kids.iter().all(|k| kid(k).get(b"Parent").unwrap().as_reference().unwrap() == id));
            if field.has(b"FT") {
                out.insert(name, (field.clone(), kids.len().max(1)));
            } else {
                collect(pdf, field.get(b"Kids").unwrap(), &name, out);
            }
        }
    }
    let mut fields = Default::default();
    let form = pdf.catalog().unwrap().get(b"AcroForm").unwrap();
    let form = pdf.dereference(form).unwrap().1.as_dict().unwrap();
    collect(pdf, form.get(b"Fields").unwrap(), "", &mut fields);
    fields
}

#[test]
fn makes_forms_that_people_can_fill_in() {
    let field = |kind: &str, name: &str, more: Value| {
        let mut field = json!({ "kind": kind, "name": name, "label": name, "width": 60, "height": 15 });
        field.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        json!({ "formField": field })
    };
    let line = |content: Value| json!({ "type": "paragraph", "content": content });
    let radio = |option: &str, on: bool| {
        field("radio", "plan", json!({ "label": "Which plan?", "option": option, "checked": on }))
    };
    let size = field("radio", "size", json!({ "option": "S" }));
    let mut t = simple(&[]);
    (t["version"], t["title"], t["language"]) = (json!(5), json!("Form"), json!("pl"));
    t["inputs"] = json!([
        { "name": "name", "type": "text" },
        { "name": "items", "type": "list", "fields": [{ "name": "what", "type": "text" }] }
    ]);
    let head = field("text", "all.note", json!({ "value": "n" }));
    let row = field("text", "all.item", json!({ "value": [{ "variable": "items.what" }], "maxLength": 9 }));
    let options = json!(["x", { "text": "Y", "value": "y" }]);
    t["body"] = json!([
        line(json!([field("text", "all.name", json!({ "value": [{ "variable": "name" }], "required": true })), field("text", "all.name", json!({ "value": [{ "variable": "name" }], "required": true }))])),
        line(json!([radio("one", true), radio("dwa ł", true), size, field("checkbox", "tick", json!({ "checked": true, "readOnly": true }))])),
        line(json!([field("dropdown", "choice", json!({ "options": options, "value": "Y", "textAlign": "center" })), field("signature", "sign", json!({}))])),
        { "type": "table", "columns": [1], "headerRows": 1, "rows": [
            { "cells": [{ "content": [line(json!([head]))] }] },
            { "repeat": "items", "height": 200, "cells": [{ "content": [line(json!([row]))] }] }
        ] }
    ]);
    let mut engine = open(&t).0;
    let data = json!({ "name": "Ada", "items": [{ "what": "a" }, { "what": "b" }, { "what": "c" }, { "what": "d" }] });
    let standards = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/A-3a","PDF/UA-1"]}"#;
    let pdf = load(&engine.render(&data.to_string(), standards).unwrap());
    assert!(pdf.get_pages().len() > 1);
    let fields = fields_of(&pdf);
    let places: Vec<(&str, usize)> = fields.iter().map(|(name, (_, places))| (name.as_str(), *places)).collect();
    // The heading of the table is there again on the next page, but its field only once.
    let items = [1, 2, 3, 4].map(|number| format!("all.item.{number}"));
    let mut expected: Vec<(&str, usize)> = items.iter().map(|name| (name.as_str(), 1)).collect();
    expected.extend([
        ("all.name", 2),
        ("all.note", 1),
        ("choice", 1),
        ("plan", 2),
        ("sign", 1),
        ("size", 1),
        ("tick", 1),
    ]);
    assert_eq!(places, expected);
    let entry = |name: &str, key: &str| fields[name].0.get(key.as_bytes()).unwrap().clone();
    let words = |name: &str, key: &str| lopdf::decode_text_string(&entry(name, key)).unwrap();
    assert_eq!((words("all.name", "V"), words("all.item.3", "V")), ("Ada".into(), "c".into()));
    assert_eq!((words("choice", "V"), entry("choice", "Q")), ("y".into(), Object::Integer(1)));
    assert_eq!(entry("tick", "AS"), Object::Name(b"Yes".to_vec()));
    // Of the radio buttons, only the first one is on. Their options can't be names, so they have numbers.
    assert_eq!(entry("plan", "V"), Object::Name(b"0".to_vec()));
    let options: Vec<String> =
        entry("plan", "Opt").as_array().unwrap().iter().map(|o| lopdf::decode_text_string(o).unwrap()).collect();
    assert_eq!(options, ["one", "dwa ł"]);
    let flags = ["all.name", "tick", "plan", "choice"].map(|name| entry(name, "Ff").as_i64().unwrap());
    assert_eq!(flags, [2, 1, 1 << 14 | 1 << 15, 1 << 17]);
    let widgets = all_with(&pdf, "Subtype", "Widget");
    assert_eq!((widgets.len(), all_with(&pdf, "S", "Form").len()), (13, 13));
    assert!(widgets.iter().all(|widget| widget.has(b"StructParent")));
    // Every button says what it stands for, also to programs that only look at the button itself.
    let texts = |key: &str| -> Vec<String> {
        widgets.iter().map(|widget| lopdf::decode_text_string(widget.get(key.as_bytes()).unwrap()).unwrap()).collect()
    };
    let descriptions = texts("Contents");
    assert_eq!(descriptions, texts("TU"));
    let buttons = ["Which plan? one", "Which plan? dwa ł", "size: S"];
    assert!(buttons.iter().all(|button| descriptions.iter().any(|text| text == button)), "{descriptions:?}");

    // PDF programs can write Polish letters with the font of the form.
    let fonts = all_with(&pdf, "Subtype", "TrueType");
    let [font] = &fonts[..] else { panic!("{}", fonts.len()) };
    let names = font.get(b"Encoding").unwrap().as_dict().unwrap().get(b"Differences").unwrap().as_array().unwrap();
    assert!(names.contains(&Object::Name(b"Lslash".to_vec())));
    assert_eq!(font.get(b"Widths").unwrap().as_array().unwrap().len(), 256 - 32);

    // Mistakes are found as anywhere else.
    let error = engine.render(r#"{ "items": [{ "what": "日" }] }"#, DATE).unwrap_err();
    let letter = "items[0].what contains \"日\" (U+65E5), which none of the template's fonts has";
    assert_eq!(problems(&error), [format!("items[0].what | missing-letter | {letter}")]);
    let error = engine.render(r#"{ "items": [{}, { "what": "0123456789" }] }"#, DATE).unwrap_err();
    let long = "The text for the field all.item is 10 characters long, but it can only have 9";
    assert_eq!(problems(&error), [format!("items[1].what | bad-value | {long}")]);
    t["body"] = json!([line(json!([field("checkbox", "tick", json!({ "label": "" }))]))]);
    let error = open(&t).0.render("{}", standards).unwrap_err();
    let label = "An accessible PDF needs a label for every field, which says what to fill in. tick has none";
    assert_eq!(problems(&error), [format!("body | missing-label | {label}")]);
    assert!(open(&t).0.render("{}", DATE).is_ok());
}

#[test]
fn tables_can_have_headings_at_the_side() {
    let cell = |text: &str| json!({ "content": [paragraph(text)] });
    let mut t = simple(&[]);
    t["version"] = json!(5);
    let rows = json!([{ "cells": [cell(""), cell("2025"), cell("2026")] }, { "cells": [cell("Sales"), cell("1"), cell("2")] }]);
    t["body"] = json!([{ "type": "table", "columns": [1, 1, 1], "headerRows": 1, "headerColumns": 1, "rows": rows }]);
    let pdf = load(&open(&t).0.render("{}", DATE).unwrap());
    let scopes: Vec<String> = all_with(&pdf, "S", "TH")
        .iter()
        .map(|cell| cell.get(b"A").unwrap().as_dict().unwrap().get(b"Scope").unwrap().as_name().unwrap().to_vec())
        .map(|scope| String::from_utf8(scope).unwrap())
        .collect();
    assert_eq!(scopes, ["Column", "Column", "Column", "Row"]);
    assert_eq!(all_with(&pdf, "S", "TD").len(), 2);
}

#[test]
fn uses_opentype_fonts_with_postscript_outlines() {
    let mut t = simple(&["µ and μ"]);
    t["styles"]["normal"]["font"] = json!("Source Sans Pro");
    let (mut engine, _) = open(&t);
    let file = engine.save_file().unwrap();
    assert!(file.windows(31).any(|part| part == b"fonts/SourceSansPro-Regular.otf"));
    let pdf = load(&engine.render("{}", DATE).unwrap());
    assert_eq!(all_with(&pdf, "Subtype", "CIDFontType0C").len(), 1);
    // Both letters have the same shape in this font, so the font in the PDF has it twice. Some programs don't understand
    // a list from letters to shapes.
    let fonts = all_with(&pdf, "Subtype", "Type0");
    assert!(fonts.len() == 1 && fonts[0].get(b"Encoding").unwrap().as_name().unwrap() == b"Identity-H");
    assert_eq!(pdf.extract_text(&[1]).unwrap().trim(), "µ and μ");
}

/// A character on a page, and where it is, in thousandths of the font size from the start of its line.
#[derive(Debug, Clone)]
struct Letter {
    text: String,
    left: f32,
    right: f32,
}

/// The characters of a page in the order in which they are written.
fn letters_of(pdf: &Document) -> Vec<Letter> {
    let page = pdf.get_pages()[&1];
    let mut maps = std::collections::BTreeMap::new();
    for (name, font) in pdf.get_page_fonts(page).unwrap() {
        let below = font.get(b"DescendantFonts").unwrap().as_array().unwrap()[0].as_reference().unwrap();
        let widths = pdf.get_dictionary(below).unwrap().get(b"W").unwrap().as_array().unwrap()[1].as_array().unwrap();
        let width = |code: u16| widths[usize::from(code)].as_float().unwrap();
        let map = pdf.get_object(font.get(b"ToUnicode").unwrap().as_reference().unwrap()).unwrap();
        let map = String::from_utf8(map.as_stream().unwrap().decompressed_content().unwrap()).unwrap();
        let hex = |text: &str| {
            let digits: Vec<char> = text.chars().filter(char::is_ascii_hexdigit).collect();
            let unit = |four: &[char]| u16::from_str_radix(&four.iter().collect::<String>(), 16).unwrap();
            digits.chunks(4).map(unit).collect::<Vec<u16>>()
        };
        let entries = map.lines().filter(|line| line.starts_with('<') && line.matches('<').count() == 2);
        let letters = entries.filter_map(|line| line.split_once("> <"));
        let letters: std::collections::BTreeMap<u16, (String, f32)> = letters
            .filter(|(code, _)| hex(code).len() == 1)
            .map(|(code, letters)| (hex(code)[0], (String::from_utf16(&hex(letters)).unwrap(), width(hex(code)[0]))))
            .collect();
        maps.insert(name, letters);
    }
    let content = lopdf::content::Content::decode(&pdf.get_page_content(page)).unwrap();
    let (mut out, mut font, mut pen) = (Vec::new(), Vec::new(), 0.0);
    for operation in content.operations {
        match &*operation.operator {
            "Tf" => font = operation.operands[0].as_name().unwrap().to_vec(),
            "Tm" => pen = 0.0,
            "TJ" => {
                for part in operation.operands[0].as_array().unwrap() {
                    pen -= part.as_float().unwrap_or(0.0);
                    for code in part.as_str().unwrap_or_default().chunks(2) {
                        let (text, width) = maps[&font][&u16::from_be_bytes([code[0], code[1]])].clone();
                        out.push(Letter { text, left: pen, right: pen + width });
                        pen += width;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[test]
fn marks_are_characters_without_a_look() {
    let written = |text: &str, font: &str| {
        let mut t = simple(&[text]);
        t["styles"]["normal"]["font"] = json!(font);
        let (mut engine, _) = open(&t);
        let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/A-3a","PDF/UA-1"]}"#;
        let pdf = load(&engine.render("{}", options).unwrap());
        let spoken = all_with(&pdf, "S", "Span");
        let spoken = spoken.iter().filter_map(|tag| tag.get(b"ActualText").ok());
        let spoken: Vec<String> = spoken.map(|text| lopdf::decode_text_string(text).unwrap()).collect();
        // Marks have almost no width.
        let is_mark = |letter: &Letter| letter.right - letter.left < 5.0;
        let name = |letter: Letter| if is_mark(&letter) { format!("+{}", letter.text) } else { letter.text };
        (letters_of(&pdf).into_iter().map(name).collect::<Vec<_>>().join("|"), spoken)
    };
    // The letter in front of them has the look of all. In both kinds of fonts.
    let none = Vec::<String>::new();
    assert_eq!(written("कृपया", "Noto Sans Devanagari"), ("क|+\u{943}|प|या".into(), none.clone()));
    assert_eq!(written("aq\u{303}b", "Source Sans Pro"), ("a|q|+\u{303}|b".into(), none.clone()));
    // Letters in one ligature share its width.
    assert_eq!(written("त्रिक", "Noto Sans Devanagari"), ("त|+\u{94d}|रि|क".into(), none));
    // Arabic text is written from left to right, so the marks come first. The two letters of a ligature can be marked one
    // by one. The tag has the text as it's read.
    let (lam, alef, beh, shadda, fatha) = ('\u{644}', '\u{627}', '\u{628}', '\u{651}', '\u{64e}');
    let text = format!("{beh}{shadda}{fatha}{lam}{alef} 12");
    let expected = format!("1|2| |{alef}|{lam}|+{shadda}{fatha}|{beh}");
    assert_eq!(written(&text, "Tajawal"), (expected, vec![text]));
    // An invisible sign keeps the mark apart from a full stop.
    let text = format!("{beh}{fatha}.");
    assert_eq!(written(&text, "Tajawal"), (format!(".|\u{61c}|+{fatha}|{beh}"), vec![text]));
    // Signs that nobody can see are written in the same way. Only Firefox leaves them out.
    let text = format!("{beh}\u{200c}{lam}");
    assert_eq!(written(&text, "Tajawal"), (format!("{lam}|+\u{200c}|{beh}"), vec![text]));
    // Two equal letters with such a sign read the same from both sides.
    let text = format!("{lam}{beh}\u{200c}{beh}{lam}");
    assert_eq!(written(&text, "Tajawal"), (format!("{lam}|{beh}\u{200c}{beh}|{lam}"), vec![text]));
    assert_eq!(written("Auf\u{200c}lage", "Source Sans Pro").0, "A|u|f|+\u{200c}|l|a|g|e");
    assert_eq!(written("एन्\u{200c}ग", "Noto Sans Devanagari").0, "ए|न|+\u{94d}\u{200c}|ग");
}

#[test]
fn marks_come_right_after_something_else() {
    // Each word has one letter with a mark, which is the first one from the left.
    let (beh, kasra, dal) = ('\u{628}', '\u{650}', '\u{62f}');
    let word = format!("{dal}{beh}{kasra}");
    let written = |content: Value| {
        let mut t = simple(&[""]);
        t["body"][0]["content"] = content;
        letters_of(&load(&open(&t).0.render("{}", DATE).unwrap()))
    };
    let own = |text: &str| json!([{ "text": text, "font": "Tajawal" }]);
    let names = |letters: &[Letter]| {
        let name = |letter: &Letter| letter.text.replace(beh, "B").replace(dal, "D").replace(kasra, "i");
        letters.iter().map(name).collect::<Vec<_>>().join("|")
    };
    let is_near = |a: f32, b: f32| (a - b).abs() < 0.1;
    // A line starts with a sign that nobody can see.
    let end = "\u{61c} ";
    let one = written(own(&word));
    assert_eq!(names(&one), format!("{end}|i|B|D"));
    assert!(is_near(one[1].left, 50.0));
    // Most of the space between two words belongs to the letter with the mark, which has the same place as ever.
    let two = written(own(&format!("{word} {word}")));
    assert_eq!(names(&two), format!("{end}|i|B|D| |i|B|D"));
    let [space, mark, letter] = [4, 5, 6].map(|index| two[index].clone());
    assert!(is_near(space.left, one[3].right) && (50.0..100.0).contains(&(mark.left - space.left)), "{two:?}");
    assert!(is_near(letter.left, mark.right) && is_near(letter.right, space.right + one[2].right - 50.0), "{two:?}");
    // On a line that goes on below, the sign takes the place of the space or line break.
    let lines = names(&written(own(&format!("{word}\n{}", vec![&*word; 100].join(" ")))));
    let lines: Vec<&str> = lines.split(end).collect();
    assert!(lines.len() > 4 && lines[0].is_empty() && lines[1] == "|i|B|D|", "{lines:?}");
    assert!(lines[2..].iter().all(|line| line.trim_matches('|').split("| |").all(|word| word == "i|B|D")));
    // Where something else stands to the left, a mark stays in the same character as its letter.
    let mut colorful = own(&word);
    colorful.as_array_mut().unwrap().push(json!({ "text": word, "font": "Tajawal", "color": "#FF0000" }));
    assert_eq!(names(&written(colorful)), format!("iB|D|{end}|i|B|D"));
}

#[test]
fn tabs_are_spaces_to_those_who_copy_the_text() {
    let mut t = simple(&[]);
    t["version"] = json!(6);
    let line = |content: Value| json!({ "type": "paragraph", "content": content });
    let written = |t: &Value, content: Value| {
        let mut t = t.clone();
        t["body"] = json!([line(content)]);
        let pdf = load(&open(&t).0.render("{}", DATE).unwrap());
        letters_of(&pdf).into_iter().map(|letter| letter.text).collect::<String>()
    };
    // There's one where it keeps two words apart, and none at the start of a line or next to another one.
    assert_eq!(written(&t, json!([{ "text": "\tone\ttwo \t\tthree\n\tfour\t" }])), "one two three four ");
    // A piece of text with a look of its own doesn't change that.
    let bold = json!([{ "text": "one" }, { "text": "\t", "bold": true }, { "text": "\ttwo", "underline": true }]);
    assert_eq!(written(&t, bold), "one two");
    // The words keep their order if one of them runs the other way.
    t["fallbackFonts"] = json!(["Tajawal"]);
    let (written, spoken) = {
        t["body"] = json!([line(json!([{ "text": "one\tحساب\tعنوان" }]))]);
        let options = r#"{"date":"2026-12-22T10:00:00Z","standards":["PDF/A-3a","PDF/UA-1"]}"#;
        let pdf = load(&open(&t).0.render("{}", options).unwrap());
        let tags = all_with(&pdf, "S", "Span");
        let texts = tags.iter().filter_map(|tag| tag.get(b"ActualText").ok()).map(lopdf::decode_text_string);
        (
            letters_of(&pdf).into_iter().map(|letter| letter.text).collect::<String>(),
            texts.map(Result::unwrap).collect::<Vec<_>>(),
        )
    };
    assert_eq!((written.as_str(), spoken), ("one باسح ناونع", vec!["one حساب عنوان".to_string()]));

    // The same goes for what bookmarks and links say.
    let mut style = t["styles"]["normal"].clone();
    style["role"] = json!("heading1");
    t["styles"]["h1"] = style;
    t["body"] = json!([
        { "type": "paragraph", "style": "h1", "content": [{ "text": "1\tStart" }] },
        line(json!([{ "text": "Page\t2", "link": "https://example.com" }]))
    ]);
    let pdf = load(&open(&t).0.render("{}", DATE).unwrap());
    assert!(bookmarks_of(&pdf)[0].starts_with("1 Start ("), "{:?}", bookmarks_of(&pdf));
    let links = all_with(&pdf, "Subtype", "Link");
    assert!(!links.is_empty() && links.iter().all(|link| text_in(link, "Contents").unwrap() == "Page 2"));
}

#[test]
fn refuses_text_boxes_that_are_longer_than_a_page() {
    let mut t = simple(&["a"]);
    t["inputs"] = json!([{ "name": "text", "type": "text" }]);
    let content = json!([{ "type": "paragraph", "content": [{ "variable": "text" }] }]);
    t["body"] = json!([paragraph("a"), { "type": "shape", "shape": "rectangle", "width": 100, "height": 50, "content": content }]);
    let mut engine = open(&t).0;
    assert!(engine.render(r#"{"text":"short"}"#, DATE).is_ok());
    let error = engine.render(&json!({ "text": "long ".repeat(1000) }).to_string(), DATE).unwrap_err();
    assert_eq!(error.code, Code::InvalidData);
    assert_eq!(problems(&error), [" | too-long | The text in the text box at body[1] is longer than a page"]);
}
