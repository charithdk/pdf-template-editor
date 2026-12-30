//! What the review of a template finds.

use pdf_template_engine::engine::Engine;
use pdf_template_engine::error::Code;
use pdf_template_engine::review::{Level, Review};
use serde_json::{Value, json};
use std::collections::BTreeSet;

mod common;
use common::random::{Dice, inputs};
use common::{paragraph, simple, with_fonts};

const STANDARDS: [&str; 5] = ["PDF/A-3a", "PDF/A-4", "PDF/A-4f", "PDF/UA-1", "PDF/UA-2"];

/// Reviews a template twice: as an open one, and as one that somebody is working on.
fn review(engine: &mut Engine, template: &Value) -> Review {
    let json = template.to_string();
    let unfinished = engine.review(Some(&json)).unwrap();
    engine.open_document(json).unwrap();
    let review = engine.review(None).unwrap();
    assert_eq!(review, unfinished);
    review
}

/// Each finding in one line, such as `warning low-contrast at body[0] and body[1]`.
fn findings(review: &Review) -> Vec<String> {
    let findings = review.findings.iter().map(|finding| {
        let level = if finding.level == Level::Error { "error" } else { "warning" };
        let standards = if finding.standards.is_empty() { String::new() } else { finding.standards.join(", ") + ": " };
        let paths = [vec![finding.problem.path.clone()], finding.also_at.clone()].concat().join(" and ");
        format!("{standards}{level} {} at {paths}", finding.problem.code)
    });
    findings.collect()
}

fn messages(review: &Review) -> Vec<&str> {
    review.findings.iter().map(|finding| &*finding.problem.message).collect()
}

/// What the review of a document says that has only this in it.
fn found(body: Value) -> Vec<String> {
    findings(&review(&mut with_fonts(), &simple(body)))
}

fn image(more: Value) -> Value {
    with(json!({ "type": "image", "source": "images/logo.png", "width": 60, "height": 30 }), more)
}

/// A paragraph with one piece in it.
fn piece(piece: Value) -> Value {
    json!({ "type": "paragraph", "content": [piece] })
}

fn table(columns: usize, rows: Value) -> Value {
    json!({ "type": "table", "columns": vec![1; columns], "rows": rows })
}

fn row(cells: &[&str]) -> Value {
    json!({ "cells": cells.iter().map(|text| json!({ "content": [paragraph(text)] })).collect::<Vec<_>>() })
}

fn with(mut part: Value, more: Value) -> Value {
    part.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    part
}

/// Goes over all objects of a document, each with its path.
fn each(part: &mut Value, path: &str, run: &mut impl FnMut(&mut Value, &str)) {
    match part {
        Value::Array(parts) => {
            for (i, part) in parts.iter_mut().enumerate() {
                each(part, &format!("{path}[{i}]"), run);
            }
        }
        Value::Object(_) => {
            run(part, path);
            for (key, part) in part.as_object_mut().unwrap() {
                let inner = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                each(part, &inner, run);
            }
        }
        _ => {}
    }
}

fn is_image(part: &Value) -> bool {
    !part["width"].is_null() && (!part["source"].is_null() || part["variable"] == "photo")
}

fn is_field(part: &Value) -> bool {
    !part["name"].is_null() && !part["width"].is_null()
}

fn render(engine: &mut Engine, data: &Value, standard: Option<&str>) -> Result<Vec<u8>, Code> {
    let files = if standard == Some("PDF/A-4f") { json!([{ "name": "a.txt", "content": "" }]) } else { json!([]) };
    let standards: Vec<&str> = standard.into_iter().collect();
    let options = json!({ "date": "2026-12-25T10:00:00Z", "standards": standards, "attachments": files });
    engine.render(&data.to_string(), &options.to_string()).map_err(|error| error.code)
}

#[test]
fn lists_exactly_the_standards_that_a_pdf_can_follow() {
    let mut dice = Dice(7);
    let mut engine = with_fonts();
    let mut accessible = 0;
    for round in 0..300 {
        println!("round {round}"); // only shown if the test fails
        let mut template = simple(json!(dice.body()));
        template["title"] = json!(if dice.roll(6) == 0 { " " } else { "A title" });
        each(&mut template["body"], "body", &mut |part, _| {
            let key = if is_field(part) { "label" } else { "alt" };
            if (is_image(part) || is_field(part)) && dice.roll(8) > 0 {
                part[key] = json!("Something");
            }
        });
        let template = serde_json::from_str(&template.to_string().replace("images/a.png", "images/logo.png")).unwrap();
        let review = review(&mut engine, &template);
        for standard in STANDARDS {
            let result = render(&mut engine, &json!({}), Some(standard));
            let is_listed = review.standards.contains(&standard);
            assert_eq!(result.is_ok(), is_listed, "{standard} {:?} {:#?}\n{template:#}", result.err(), review.findings);
        }
        accessible += usize::from(review.standards.contains(&"PDF/UA-1"));
    }
    assert!((60..240).contains(&accessible), "{accessible}");
}

#[test]
fn knows_whether_something_is_always_there() {
    let mut dice = Dice(8);
    let mut engine = with_fonts();
    let mut tried = 0;
    for round in 0..1000 {
        println!("round {round}"); // only shown if the test fails
        let body = dice.body();
        let mut body = dice.in_sections(&body, &[]);
        dice.with_inputs(&mut body, &[]);
        let mut template = simple(json!(body));
        template["inputs"] = inputs();
        let template = serde_json::from_str(&template.to_string().replace("images/a.png", "images/logo.png")).unwrap();
        let review = review(&mut engine, &template);
        if !review.standards.contains(&"PDF/UA-2") {
            continue;
        }
        let is_doubtful = review.findings.iter().any(|finding| finding.standards.contains(&"PDF/UA-2"));
        let mut failed = 0;
        for _ in 0..6 {
            let data = dice.data();
            if render(&mut engine, &data, None).is_err() {
                continue; // The text in a box is longer than a page.
            }
            let result = render(&mut engine, &data, Some("PDF/UA-2"));
            failed += usize::from(result.is_err());
            assert!(is_doubtful || result.is_ok(), "{data:#}\n{template:#}");
        }
        tried += usize::from(!is_doubtful && template.to_string().contains("photo") && failed == 0);
    }
    assert!(tried > 20, "{tried}");
}

#[test]
fn finds_every_text_that_is_hard_to_read() {
    let mut dice = Dice(9);
    let mut engine = with_fonts();
    let mut checked = 0;
    for round in 0..200 {
        println!("round {round}"); // only shown if the test fails
        let body = dice.body();
        let mut body = dice.in_sections(&body, &[]);
        dice.with_inputs(&mut body, &[]);
        let mut template = simple(json!(body));
        template["inputs"] = inputs();
        // Every piece of text gets a colour of its own.
        let mut hidden = BTreeSet::new();
        each(&mut template["body"], "body", &mut |part, path| {
            let is_paragraph = part["type"] == "paragraph";
            let content = part.get_mut("content").filter(|_| is_paragraph);
            for (i, piece) in content.and_then(Value::as_array_mut).into_iter().flatten().enumerate() {
                let is_blank = piece["text"].as_str().is_some_and(|text| text.trim().is_empty());
                if !is_blank && piece["image"].is_null() && piece["formField"].is_null() {
                    let color = format!("#FFFF{:02X}", hidden.len() % 256);
                    piece["color"] = json!(color);
                    // Without it, some of the texts are in front of an image, and nobody knows its colours.
                    piece["highlight"] = json!("#FFFFFF");
                    hidden.insert((format!("{path}.content[{i}]"), color));
                }
            }
        });
        let template: Value =
            serde_json::from_str(&template.to_string().replace("images/a.png", "images/logo.png")).unwrap();
        let review = review(&mut engine, &template);
        for finding in review.findings.iter().filter(|finding| finding.problem.code == "low-contrast") {
            let paths = [vec![finding.problem.path.clone()], finding.also_at.clone()].concat();
            for path in paths {
                let color = at(&template, &path)["color"].as_str().unwrap_or_default().to_string();
                if color.is_empty() {
                    continue; // The number of a list, which looks like its text.
                }
                assert!(hidden.remove(&(path.clone(), color)), "{path} {template:#}");
                checked += 1;
            }
        }
        assert!(hidden.is_empty(), "{hidden:?}\n{template:#}");
    }
    assert!(checked > 1000, "{checked}");
}

/// A part of a document by its path.
fn at<'a>(document: &'a Value, path: &str) -> &'a Value {
    path.split(['.', '[']).fold(document, |part, step| match step.strip_suffix(']') {
        Some(index) => &part[index.parse::<usize>().unwrap()],
        None => &part[step],
    })
}

#[test]
fn wants_a_title() {
    let mut engine = with_fonts();
    let mut found = |title: &str, inputs: Value, details: Value| {
        let more = json!({ "version": 5, "title": title, "inputs": inputs, "details": { "title": details } });
        let review = review(&mut engine, &with(simple(json!([paragraph("Text")])), more));
        (review.standards.clone(), findings(&review), messages(&review).concat())
    };
    let all = STANDARDS.to_vec();
    assert_eq!(found("A title", json!([]), json!("")), (all.clone(), vec![], String::new()));
    assert_eq!(found("", json!([]), json!("Terms")).1, [""; 0], "the PDF has a title of its own");
    let (standards, findings, message) = found(" ", json!([]), json!(" "));
    assert_eq!(standards, ["PDF/A-3a", "PDF/A-4", "PDF/A-4f"]);
    assert_eq!(findings, ["PDF/UA-1, PDF/UA-2: error missing-title at title"]);
    assert_eq!(message, "An accessible PDF needs a title, and the template has none");

    let number = json!([{ "variable": "number" }, { "text": " " }]);
    let input = |more: Value| json!([with(json!({ "name": "number", "type": "text" }), more)]);
    let (standards, findings, message) = found("", input(json!({})), number.clone());
    assert_eq!((standards, findings), (all, vec!["PDF/UA-1, PDF/UA-2: warning missing-title at title".to_string()]));
    assert_eq!(message, "The title is empty if the data has no number, but an accessible PDF needs one");
    assert_eq!(found("", input(json!({ "required": true })), number).1, [""; 0]);
}

#[test]
fn wants_descriptions_and_labels() {
    // Images can be anywhere.
    let in_text = json!({ "image": { "source": "images/logo.png", "width": 9, "height": 9 } });
    let cell = json!({ "content": [paragraph("A"), piece(in_text.clone())] });
    let body = json!([
        image(json!({})),
        image(json!({ "alt": "The harbour" })),
        image(json!({ "decorative": true })),
        piece(in_text.clone()),
        table(1, json!([{ "cells": [cell] }])),
        { "type": "shape", "shape": "rectangle", "width": 90, "height": 50, "content": [piece(in_text)] },
    ]);
    let paths = [
        "body[0]",
        "body[3].content[0]",
        "body[4].rows[0].cells[0].content[1].content[0]",
        "body[5].content[0].content[0]",
    ];
    let mut engine = with_fonts();
    let review = |engine: &mut Engine, more: Value| review(engine, &with(simple(json!([])), more));
    let result = review(&mut engine, json!({ "body": body }));
    let expected = paths.map(|path| format!("PDF/UA-1, PDF/UA-2: error missing-description at {path}"));
    assert_eq!(BTreeSet::from_iter(findings(&result)), BTreeSet::from(expected));
    let message = "An accessible PDF needs a description of every image, or a note that it's decorative. images/logo.png has neither";
    assert_eq!(messages(&result)[0], message);

    // A description from the data can be missing, unless something makes sure that it isn't.
    let inputs = json!([
        { "name": "name", "type": "text", "required": true },
        { "name": "note", "type": "text" },
        { "name": "color", "type": "text" },
        { "name": "sold", "type": "boolean", "required": true },
    ]);
    let when = |parts: Value| json!({ "all": parts });
    let from = |names: &[&str]| names.iter().map(|name| json!({ "variable": name })).collect::<Vec<_>>();
    let note = image(json!({ "alt": from(&["note"]) }));
    let given = when(json!([{ "input": "note", "is": "given" }]));
    let word = json!([{ "variable": "sold", "format": { "type": "boolean", "yes": "Sold", "no": "" } }]);
    let body = json!([
        image(json!({ "alt": from(&["name"]) })),
        with(note.clone(), json!({ "when": given })),
        { "type": "table", "columns": [1], "rows": [
            { "when": given, "cells": [{ "content": [piece(json!({ "image": without_type(&note) }))] }] }
        ] },
        with(note.clone(), json!({ "when": { "any": [{ "input": "note", "is": "given" }, { "input": "sold", "is": "yes" }] } })),
        image(json!({ "alt": from(&["note", "color"]) })),
        image(json!({ "alt": word })),
    ]);
    let result = review(&mut engine, json!({ "version": 5, "inputs": inputs, "body": body }));
    let expected = ["body[3]", "body[4]", "body[5]"];
    assert_eq!(
        findings(&result),
        expected.map(|path| format!("PDF/UA-1, PDF/UA-2: warning missing-description at {path}"))
    );
    let message = "The description of images/logo.png is empty if the data has no note and no color, but an accessible PDF needs one for every image";
    assert_eq!((messages(&result)[1], &*result.standards), (message, &STANDARDS[..]));

    // Radio buttons that belong together are one field.
    let field = |kind: &str, more: Value| {
        with(json!({ "type": "form-field", "kind": kind, "name": "size", "width": 12, "height": 12 }), more)
    };
    let body = json!([
        field("radio", json!({ "option": "s" })),
        field("radio", json!({ "option": "m" })),
        field("text", json!({ "name": "town", "label": "Town" })),
        field("text", json!({ "name": "note", "label": from(&["note"]) })),
    ]);
    let result = review(&mut engine, json!({ "version": 5, "inputs": inputs, "body": body }));
    let expected = [
        "PDF/UA-1, PDF/UA-2: error missing-label at body[0] and body[1]",
        "PDF/UA-1, PDF/UA-2: warning missing-label at body[3]",
    ];
    assert_eq!(findings(&result), expected);
}

fn without_type(part: &Value) -> Value {
    let mut part = part.clone();
    part.as_object_mut().unwrap().remove("type");
    part
}

#[test]
fn wants_headings() {
    let without_headings = table(2, json!([row(&["A", "1"]), row(&["B", "2"])]));
    assert_eq!(found(json!([without_headings])), ["warning missing-table-heading at body[0]"]);
    let fine = json!([
        with(without_headings.clone(), json!({ "headerRows": 1 })),
        with(without_headings.clone(), json!({ "headerColumns": 1 })),
        with(without_headings.clone(), json!({ "layout": true })),
        table(2, json!([row(&["Just next", "to each other"])])),
        table(1, json!([row(&["A"]), row(&["B"])])),
        table(2, json!([])),
    ]);
    assert_eq!(found(fine), [""; 0]);
    let list = json!([{ "name": "items", "type": "list", "fields": [{ "name": "name", "type": "text" }] }]);
    let repeating = table(2, json!([with(row(&["A", "1"]), json!({ "repeat": "items" }))]));
    let template = with(simple(json!([repeating])), json!({ "inputs": list }));
    let one_row = findings(&review(&mut with_fonts(), &template));
    assert_eq!(one_row, ["warning missing-table-heading at body[0]"], "there can be more of them");

    let new_page = json!({ "type": "page-break" });
    let text = paragraph("Text");
    assert_eq!(found(json!([text, new_page, text])), [""; 0], "two pages are short enough");
    let long = json!([text, new_page, text, new_page, text]);
    assert_eq!(found(long.clone()), ["warning missing-headings at body"]);
    let mut with_heading = long;
    with_heading[2]["style"] = json!("heading1");
    assert_eq!(found(with_heading), [""; 0]);
}

#[test]
fn knows_what_is_behind_a_text() {
    let grey = |text: &str, color: &str| piece(json!({ "text": text, "color": color }));
    let faint = |path: &str| format!("warning low-contrast at {path}");
    let shape = |kind: &str, more: Value, content: Value| {
        let shape = json!({ "type": "shape", "shape": kind, "width": 200, "height": 100, "verticalAlign": "middle", "content": content });
        with(shape, more)
    };
    let dark = json!({ "fill": "#1F2937" });
    let (white, black) = (grey("White", "#FFFFFF"), grey("Black", "#000000"));

    let result = review(&mut with_fonts(), &simple(json!([grey("Grey  words", "#999999"), grey("Fine", "#767676")])));
    assert_eq!(findings(&result), [faint("body[0].content[0]")]);
    let message = "\"Grey words\" is hard to read. Its contrast to what is behind it is 2.8 : 1, and people with weak eyesight need 4.5 : 1. The colour #767676 would do";
    assert_eq!((messages(&result)[0], &result.findings[0].style), (message, &None));
    assert_eq!(result.findings[0].suggested_color.map(|color| color.to_string()), Some("#767676".into()));

    // Large text needs less, and bold text counts as large earlier.
    let sized = |size: f32, bold: bool| json!({ "text": "Text", "color": "#949494", "size": size, "bold": bold });
    let texts = [(17.5, false), (18.0, false), (13.5, true), (14.0, true)].map(|(size, bold)| piece(sized(size, bold)));
    assert_eq!(found(json!(texts)), [faint("body[0].content[0] and body[2].content[0]")]);

    // Shapes, cells and highlights have colours of their own.
    let body = json!([
        shape("rectangle", dark.clone(), json!([white, black])),
        shape("rectangle", json!({}), json!([white, black])),
        with(
            table(
                2,
                json!([
                    { "cells": [{ "background": "#1F2937", "content": [white] }, { "background": "#1F2937", "content": [black] }] }
                ])
            ),
            json!({})
        ),
        piece(json!({ "text": "Marked", "highlight": "#FFFF00" })),
        piece(json!({ "text": "Marked", "highlight": "#101010" })),
    ]);
    let expected = [
        faint("body[0].content[1].content[0] and body[2].rows[0].cells[1].content[0].content[0]"),
        faint("body[1].content[0].content[0]"),
        faint("body[4].content[0]"),
    ];
    assert_eq!(BTreeSet::from_iter(found(body)), BTreeSet::from(expected));

    // Text in front of a shape counts where it really is. The corners of an ellipse are empty.
    let behind = |x: i32| json!({ "wrap": "behind", "x": x, "y": 0, "origin": "text" });
    let placed = |kind: &str, x: i32| shape(kind, with(dark.clone(), json!({ "placement": behind(x) })), json!([]));
    assert_eq!(found(json!([placed("rectangle", 0), white])), [""; 0]);
    assert_eq!(found(json!([placed("rectangle", 0), black])), [faint("body[1].content[0]")]);
    assert_eq!(found(json!([placed("ellipse", 0), white])), [faint("body[1].content[0]")]);
    assert_eq!(found(json!([placed("rectangle", 300), white])), [faint("body[1].content[0]")]);
    assert_eq!(found(json!([placed("line", 0), black])), [""; 0]);
    // Nobody knows whether text can be read in front of an image.
    let photo = image(json!({ "width": 400, "height": 90, "alt": "A photo", "placement": behind(0) }));
    assert_eq!(found(json!([photo, white, black])), [""; 0]);
}

#[test]
fn says_which_style_is_hard_to_read() {
    let mut template = simple(json!([
        paragraph("A note"),
        { "type": "paragraph", "list": { "type": "number", "level": 0 }, "content": [{ "text": "Another" }] },
        { "type": "paragraph", "list": { "type": "number", "level": 0 }, "content": [{ "text": "Own", "color": "#000000" }] },
    ]));
    template["styles"]["normal"]["color"] = json!("#AAAAAA");
    let mut engine = with_fonts();
    let result = review(&mut engine, &template);
    assert_eq!(findings(&result), ["warning low-contrast at body[0].content[0] and body[1] and body[1].content[0]"]);
    assert_eq!(result.findings[0].style.as_deref(), Some("normal"));
    let name = template["styles"]["normal"]["name"].as_str().unwrap();
    let message =
        format!("Text in the style \"{name}\" is hard to read. Its contrast to what is behind it is 2.3 : 1, ");
    assert!(messages(&result)[0].starts_with(&message), "{:?}", messages(&result));

    // On a dark ground, the same style is fine, so its colour can stay.
    let cell = json!({ "background": "#1F2937", "content": [paragraph("Clear")] });
    template["body"].as_array_mut().unwrap().push(table(1, json!([{ "cells": [cell] }])));
    let result = review(&mut engine, &template);
    assert_eq!(result.findings[0].style, None);
    assert!(messages(&result)[0].starts_with("\"A note\" is hard to read."), "{:?}", messages(&result));

    // The texts of headers count once, however many pages there are. A watermark doesn't count.
    let watermark = json!({
        "type": "shape", "shape": "rectangle", "width": 300, "height": 100,
        "placement": { "wrap": "behind", "x": 0, "y": 200, "origin": "page" },
        "content": [piece(json!({ "text": "Draft", "size": 60, "color": "#EEEEEE" }))]
    });
    let pages = json!([paragraph("1"), { "type": "page-break" }, paragraph("2")]);
    let header = json!([watermark, piece(json!({ "text": "Harbour", "color": "#CCCCCC" }))]);
    let template = with(simple(pages), json!({ "header": header }));
    assert_eq!(findings(&review(&mut engine, &template)), ["warning low-contrast at header[1].content[0]"]);
}

#[test]
fn looks_at_headers_that_the_sample_is_too_short_for() {
    let faint = |text: &str| json!([piece(json!({ "text": text, "color": "#CCCCCC" }))]);
    let next = json!({ "type": "page-break" });
    let everything = json!({
        "header": faint("One"), "footer": faint("Two"),
        "firstPage": { "header": faint("Three"), "footer": [] },
        "evenPages": { "header": faint("Four"), "footer": faint("Five") }
    });
    let mut engine = with_fonts();
    // The same mistake in several places is one finding.
    let mut found = |body: Value, more: &Value| {
        let found = findings(&review(&mut engine, &with(simple(body), more.clone())));
        let paths = found.iter().filter_map(|line| line.strip_prefix("warning low-contrast at "));
        let paths: BTreeSet<String> = paths.flat_map(|paths| paths.split(" and ").map(str::to_string)).collect();
        paths.into_iter().collect::<Vec<_>>()
    };
    let all = ["evenPages.footer[0]", "evenPages.header[0]", "firstPage.header[0]", "footer[0]", "header[0]"];
    let all = all.map(|path| format!("{path}.content[0]"));
    // It makes no difference how many pages there are.
    for pages in 1..=4 {
        let body = (1..pages).fold(vec![paragraph("a")], |body, _| [body, vec![next.clone(), paragraph("a")]].concat());
        assert_eq!(found(json!(body), &everything), all, "{pages} pages");
    }
    // Without others on the first page or on even pages, one page has all there is.
    let usual = json!({ "header": faint("One"), "footer": faint("Two") });
    assert_eq!(found(json!([paragraph("a")]), &usual), ["footer[0].content[0]", "header[0].content[0]"]);
}

#[test]
fn wants_barcodes_that_scanners_can_read() {
    let barcode = |kind: &str, more: Value| {
        let barcode =
            json!({ "type": "barcode", "kind": kind, "width": 90, "height": 90, "content": [{ "text": "AB 12" }] });
        with(barcode, more)
    };
    let red = json!({ "color": "#D01010" });
    let body = json!([
        barcode("qr", red.clone()),
        barcode("code-128", red),
        barcode("qr", json!({ "color": "#C0C0C0", "showText": true })),
        table(
            1,
            json!([{ "cells": [{ "background": "#000000", "content": [
            piece(json!({ "barcode": without_type(&barcode("qr", json!({ "color": "#FFFFFF" }))) }))
        ] }] }])
        ),
        barcode("qr", json!({ "content": [] })),
    ]);
    let mut engine = with_fonts();
    let result = review(&mut engine, &simple(body));
    let expected = [
        "warning hard-to-scan at body[1]",
        "warning hard-to-scan at body[2]",
        "warning bad-barcode at body[4]",
        "warning hard-to-scan at body[3].rows[0].cells[0].content[0].content[0]",
    ];
    assert_eq!(BTreeSet::from_iter(findings(&result)), BTreeSet::from(expected.map(String::from)));
    assert!(messages(&result).contains(&"The QR code has no content"));

    let inputs = json!([{ "name": "ean", "type": "text" }, { "name": "place", "type": "text" }]);
    let from_data = barcode("ean-13", json!({ "content": [{ "variable": "ean" }] }));
    let choice = json!({
        "type": "form-field", "kind": "dropdown", "name": "place", "label": "Place", "width": 90, "height": 20,
        "options": ["Deck"], "value": [{ "variable": "place" }]
    });
    let more = |sample: Value| json!({ "version": 5, "inputs": inputs, "sample": sample });
    let mut found = |sample: Value| {
        let review = review(&mut engine, &with(simple(json!([from_data, choice])), more(sample)));
        (findings(&review), messages(&review).join("\n"))
    };
    assert_eq!(found(json!({})).0, [""; 0]);
    let (findings, messages) = found(json!({ "ean": "12", "place": "Cellar" }));
    assert_eq!(findings, ["warning bad-barcode at body[0]", "warning bad-value at body[1]"]);
    let expected = "The EAN-13 barcode must have 13 digits, not \"12\". That is because of the sample data\n\"Cellar\" isn't one of the options of the field place. That is because of the sample data";
    assert_eq!(messages, expected);
}

#[test]
fn wants_a_font_for_every_letter() {
    let mut engine = with_fonts();
    let inputs = json!([{ "name": "town", "type": "text" }, { "name": "code", "type": "text" }]);
    let barcode = json!({ "type": "barcode", "kind": "qr", "width": 90, "height": 90, "showText": true, "content": [{ "variable": "code" }] });
    let body = json!([
        paragraph("Fine"),
        paragraph("\u{6f22}\u{5b57}, \u{6f22}"),
        { "type": "paragraph", "list": { "type": "bullet", "level": 0 }, "content": [{ "text": "\u{4e00}\u{4e8c}" }] },
        piece(json!({ "variable": "town" })),
        barcode,
    ]);
    let more = json!({ "inputs": inputs, "sample": { "town": "\u{6771}\u{4eac}", "code": "\u{6771}" } });
    let result = review(&mut engine, &with(simple(body.clone()), more));
    let expected = [
        "error missing-letter at body[1].content[0] and body[2].content[0]",
        "warning missing-letter at body[3].content[0] and body[4]",
    ];
    assert_eq!((findings(&result), &*result.standards), (expected.map(String::from).to_vec(), &[""; 0][..]));
    let expected = [
        "The template's text contains \"\u{6f22}\" (U+6F22), \"\u{5b57}\" (U+5B57), \"\u{4e00}\" (U+4E00) and \"\u{4e8c}\" (U+4E8C), which none of the template's fonts has",
        "The sample data contains \"\u{6771}\" (U+6771) and \"\u{4eac}\" (U+4EAC), which none of the template's fonts has",
    ];
    assert_eq!(messages(&result), expected);

    let many: String = ('\u{4e00}'..'\u{4e20}').collect();
    let result = review(&mut engine, &simple(json!([paragraph(&many)])));
    assert!(messages(&result)[0].contains("\u{4e04}\" (U+4E04) and 27 others, which none"), "{:?}", messages(&result));

    // Icons mean nothing to somebody who can't see them.
    let result = review(&mut engine, &simple(json!([paragraph("\u{f8ff} Harbour")])));
    assert_eq!(findings(&result), ["warning private-sign at body[0].content[0]"]);
    assert!(messages(&result)[0].starts_with("Signs such as U+F8FF mean nothing without the font Carlito, "));
}

#[test]
fn finds_what_no_pdf_can_be_made_with() {
    let mut engine = with_fonts();
    let mut logo = common::read("parity/images/logo.png");
    logo.truncate(logo.len() / 2);
    engine.add_image(Some("images/broken.png".into()), logo).unwrap();
    let broken = image(json!({ "source": "images/broken.png", "alt": "A logo" }));
    let words = "Many words. ".repeat(400);
    let note =
        json!({ "type": "shape", "shape": "rectangle", "width": 60, "height": 20, "content": [paragraph(&words)] });
    let result = review(&mut engine, &simple(json!([broken, paragraph("Text"), broken, note])));
    assert_eq!(findings(&result), ["error bad-image at body[0] and body[2]", "error too-long at body[3]"]);
    assert_eq!(messages(&result)[0], "The image images/broken.png is damaged");
    assert!(result.standards.is_empty());

    // A document that somebody is working on can have mistakes that keep it from being opened.
    let body = json!([
        { "type": "paragraph", "style": "missing", "content": [{ "variable": "nothing" }] },
        { "type": "image", "source": "images/lost.png", "width": 60, "height": 30 },
        { "type": "barcode", "kind": "ean-13", "width": 90, "height": 40, "content": [{ "text": "12" }] },
    ]);
    let result = engine.review(Some(&simple(body).to_string())).unwrap();
    let expected = [
        "error unknown-style at body[0]",
        "error unknown-input at body[0].content[0]",
        "error bad-barcode at body[2]",
        "error missing-file at ",
        "PDF/UA-1, PDF/UA-2: error missing-description at body[1]",
    ];
    assert_eq!((findings(&result), &*result.standards), (expected.map(String::from).to_vec(), &[""; 0][..]));
    assert_eq!(messages(&result)[3], "The template needs the image images/lost.png, which isn't included");
    let page = json!([{ "type": "pdf-page", "source": "pdf/1.pdf", "page": 0, "width": 595, "height": 842 }]);
    let result = engine.review(Some(&simple(page).to_string())).unwrap();
    assert_eq!(result.findings.len(), 1, "the editor has its PDFs elsewhere");
    assert_eq!(result.findings[0].problem.code, "existing-pages");
    assert!(engine.review(Some("{}")).is_err(), "that isn't a document at all");
    assert_eq!(Engine::default().review(None).unwrap_err().message, "No template is open.");
}
