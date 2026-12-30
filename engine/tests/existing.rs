//! Pages of existing PDFs in an editing session. The reader has its own tests, so these pages are written by hand, or come
//! from the shared templates.

use lopdf::Document;
use pdf_template_engine::editor::{Anchor, Place, Step, Story};
use pdf_template_engine::engine::Engine;
use serde_json::{Value, json};
use std::fs;

mod common;
use common::random::Dice;
use common::{every_place, page, picture, read, simple, walk, with_fonts};

const LINE: f32 = 12.0;

/// A paragraph as the reader describes it, with one line of text at a height of the page.
fn line(y: f32, text: &str) -> Value {
    let lines =
        json!([{ "from": 0, "to": text.len(), "x": 0, "y": y + 0.8 * LINE, "width": 5 * text.len(), "pieces": [0] }]);
    json!({
        "type": "paragraph", "style": "pdf", "lineHeight": LINE, "content": [{ "text": text, "size": 10 }],
        "original": { "y": y, "height": LINE, "lines": lines }
    })
}

fn frame([x, y, width, height]: [f32; 4], content: Value) -> Value {
    json!({ "x": x, "y": y, "width": width, "height": height, "content": content })
}

/// An address, next to it a picture, then a table, a total on the right and a payment address at the left edge.
fn invoice(rows: usize) -> Value {
    let cells = |y: f32, a: &str, b: &str| json!([{ "content": [line(y, a)] }, { "content": [line(y, b)] }]);
    let heading =
        json!({ "cells": cells(200.0, "Item", "Price"), "height": 16, "original": { "y": 198, "height": 16 } });
    let mut table = vec![heading];
    // Each row after the first one is new.
    for row in 0..rows {
        let mut entry = json!({ "cells": cells(216.0, "A thing", "10.00"), "height": 16 });
        if row == 0 {
            entry["original"] = json!({ "y": 214, "height": 16 });
        }
        table.push(entry);
    }
    let table = json!({
        "type": "table", "borders": "none", "cellPadding": { "x": 0, "y": 0 }, "columns": [3, 1], "headerRows": 1,
        "rows": table, "original": { "y": 198, "height": 32 }
    });
    json!({
        "type": "pdf-page", "source": "pdf/1.pdf", "page": 0, "width": 300, "height": 400, "top": 40, "bottom": 360,
        "shapes": [{ "pieces": [1], "x": 200, "y": 40, "width": 60, "height": 60, "rigid": true }],
        "frames": [
            frame([40.0, 40.0, 120.0, LINE], json!([line(40.0, "Somebody")])),
            frame([40.0, 198.0, 220.0, 32.0], json!([table])),
            frame([180.0, 250.0, 80.0, LINE], json!([line(250.0, "Total 10.00")])),
            frame([40.0, 300.0, 120.0, LINE], json!([line(300.0, "Pay to somebody")]))
        ]
    })
}

/// Opens a document with an ordinary page, one from a PDF and another ordinary page.
fn open(pdf_page: &Value) -> (Engine, usize) {
    let style = |name: &str, space: f32| json!({ "name": name, "font": "Carlito", "size": 10, "color": "#000000", "lineSpacing": 1, "spaceAfter": space });
    let paragraph = |text: &str| json!({ "type": "paragraph", "style": "normal", "content": [{ "text": text }] });
    let image = json!({ "type": "image", "source": "images/a.png", "width": 50, "height": 30, "placement": { "wrap": "square", "x": 0, "y": 10 } });
    let mut engine = with_fonts();
    let mut template = simple(json!([image, paragraph("Before"), pdf_page, paragraph("After")]));
    template["version"] = json!(3);
    template["styles"] = json!({ "normal": style("Normal", 8.0), "pdf": style("Text from a PDF", 0.0) });
    let pages = engine.editor_open(&template.to_string(), false).unwrap();
    (engine, pages)
}

/// Puts an object of 40 × 30 points on the page and says on which page and where it comes to lie.
fn put(engine: &mut Engine, pdf_page: &Value, x: f32, y: f32, origin: &str) -> (usize, f32) {
    let mut changed = pdf_page.clone();
    let placement = json!({ "wrap": "front", "x": x, "y": y, "origin": origin });
    changed["objects"] =
        json!([{ "type": "image", "source": "images/a.png", "width": 40, "height": 30, "placement": placement }]);
    let pages = engine.editor_splice(Story::Body, 2, 1, &json!([changed]).to_string()).unwrap();
    let found = (0..pages).find_map(|number| {
        let content = page(engine, number);
        // The object of the ordinary page is number 0.
        let object = content["layers"][1]["objects"].as_array().unwrap().iter().find(|object| object["object"] == 1)?;
        Some((number, object["y"].as_f64().unwrap() as f32))
    });
    found.expect("the object is on some page")
}

#[test]
fn objects_stay_where_they_are_dropped() {
    // How many rows the table has, and where it ends then. On the page it started at 198 and ended at 230.
    for (rows, last_page, end) in [(1, 1, 230.0), (3, 1, 262.0), (14, 2, 120.0), (40, 3, 232.0)] {
        let pdf_page = invoice(rows);
        let (mut engine, pages) = open(&pdf_page);
        assert_eq!(pages, last_page + 2);
        for number in 1..=last_page {
            for (x, y) in [0.0, 60.0, 130.0, 230.0].iter().flat_map(|x| (0..8).map(move |i| (*x, 48.0 * i as f32))) {
                let place = format!("{rows} rows, page {number}, {x} {y}");
                let new = engine.editor_anchor(Story::Body, number, [x, y, 40.0, 30.0], None).unwrap();
                // On rows that weren't there in the PDF, nothing can stay in its place and still move with the text. Nor
                // can it on the lower margin, because the text goes to the next page there. The page itself can be a
                // little longer than the others.
                let is_on_table = (number > 1 || y > 230.0) && (number < last_page || y < end);
                let is_beside = x == 0.0 && last_page == 1;
                let lowest = if number == 1 { 344.0 } else { 330.0 };
                let is_possible = rows == 1 || is_beside || !is_on_table && y < lowest;
                assert_eq!(new.is_some(), is_possible, "{place}");
                if let Some(Anchor { block, y: above }) = new {
                    assert_eq!(block, 2);
                    let (found, height) = put(&mut engine, &pdf_page, x, y - above, "text");
                    assert!(found == number && (height - y).abs() < 0.2, "{place}: {found} {height}");
                    // Something that is already there doesn't get in its own way.
                    assert_eq!(engine.editor_anchor(Story::Body, number, [x, y, 40.0, 30.0], Some(1)).unwrap(), new);
                }
                if number == 1 {
                    // It can also be told to stay anywhere on the page itself.
                    assert_eq!(put(&mut engine, &pdf_page, x, y, "page"), (1, y), "{place}");
                }
                engine.editor_splice(Story::Body, 2, 1, &json!([pdf_page]).to_string()).unwrap();
            }
        }
    }
}

#[test]
fn tells_pages_from_a_pdf_from_the_others() {
    let mut pdf_page = invoice(1);
    let (engine, pages) = open(&pdf_page);
    assert_eq!(pages, 3);
    let own = (595.28, 841.89, 1, false);
    assert_eq!(engine.editor_sizes().unwrap(), [own, (300.0, 400.0, 1, true), own]);
    // They can also have the same size.
    (pdf_page["width"], pdf_page["height"]) = (json!(595.28), json!(841.89));
    assert_eq!(open(&pdf_page).0.editor_sizes().unwrap(), [own, (595.28, 841.89, 1, true), own]);
}

#[test]
fn clicks_and_arrows_go_to_the_closest_letters_where_texts_share_their_room() {
    // Names and their values, each with room up to the right margin.
    let names = frame([40.0, 40.0, 220.0, 24.0], json!([line(40.0, "Number"), line(52.0, "Date")]));
    let values = frame([100.0, 40.0, 160.0, 24.0], json!([line(40.0, "1234"), line(52.0, "1 May")]));
    let mut pdf_page = invoice(1);
    pdf_page["frames"] = json!([names, values]);
    let (mut engine, _) = open(&pdf_page);
    let mut hit = |x: f32, y: f32| engine.editor_hit(Story::Body, 1, x, y, None).unwrap().unwrap().place.paragraph - 1;
    let [number, date, number_value, date_value] = [0, 1, 2, 3];
    for (x, y, expected) in [
        (50.0, 46.0, number),
        (50.0, 58.0, date),
        (75.0, 46.0, number),
        (110.0, 46.0, number_value),
        (110.0, 58.0, date_value),
        (200.0, 46.0, number_value),
        (200.0, 58.0, date_value),
    ] {
        assert_eq!(hit(x, y), expected, "{x} {y}");
    }
    let place = |paragraph: usize| Place { paragraph: paragraph + 1, offset: 1, trailing: false };
    let mut step = |from: usize, step: Step| {
        engine.editor_step(Story::Body, 1, place(from), step, None).unwrap().unwrap().place.paragraph - 1
    };
    assert_eq!(step(number, Step::Down), date);
    assert_eq!(step(date, Step::Up), number);
    assert_eq!(step(number_value, Step::Down), date_value);
    assert_eq!(step(date_value, Step::Up), number_value);
}

#[test]
fn the_cursor_is_between_the_letters_that_the_page_shows() {
    // Headings can have wide spaces between their letters, and other fonts can be narrower than ours.
    for width in [200.0, 25.0] {
        let mut heading = line(40.0, "nnnnnnnnnn");
        heading["original"]["lines"][0]["width"] = json!(width);
        let mut pdf_page = invoice(1);
        pdf_page["frames"] = json!([frame([40.0, 40.0, 220.0, LINE], json!([heading]))]);
        let (mut engine, _) = open(&pdf_page);
        for letter in 0..=10 {
            let place = Place { paragraph: 1, offset: letter, trailing: false };
            let caret = engine.editor_caret(Story::Body, 1, place).unwrap().unwrap();
            let expected = 40.0 + width / 10.0 * letter as f32;
            assert!((caret.x - expected).abs() < 0.1, "{width}: {} instead of {expected}", caret.x);
            let hit = engine.editor_hit(Story::Body, 1, expected + 0.1 * width / 10.0, 46.0, None).unwrap().unwrap();
            assert_eq!(hit.place.offset, letter);
        }
        let [from, to] = [2, 7].map(|offset| Place { paragraph: 1, offset, trailing: false });
        let selected = engine.editor_selection(Story::Body, 1, from, to).unwrap();
        let [x, _, selected_width, _] = selected[0];
        assert!((x - 40.0 - 0.2 * width).abs() < 0.1 && (selected_width - 0.5 * width).abs() < 0.1, "{selected:?}");
    }
}

/// One of the shared templates that were made from a PDF, and an engine with everything it needs.
fn from_pdf(name: &str) -> (Engine, Value) {
    let folder = format!("parity/templates/{name}");
    let mut engine = with_fonts();
    for font in ["LiberationSans-Regular", "LiberationSans-Bold"] {
        engine.add_font(read(&format!("packages/pdf-template-editor/fonts/{font}.ttf"))).unwrap();
    }
    engine.add_image(Some("images/a.png".into()), read("parity/images/logo.png")).unwrap();
    for kind in ["fonts", "pdf"] {
        let Ok(files) = fs::read_dir(format!("{}/../{folder}/{kind}", env!("CARGO_MANIFEST_DIR"))) else { continue };
        for file in files {
            let path = format!("{kind}/{}", file.unwrap().file_name().to_str().unwrap());
            let content = read(&format!("{folder}/{path}"));
            match kind {
                "pdf" => engine.add_pdf(path, content).unwrap(),
                _ => drop(engine.add_font(content).unwrap()),
            }
        }
    }
    (engine, serde_json::from_slice(&read(&format!("{folder}/template.json"))).unwrap())
}

#[test]
fn a_page_whose_content_is_damaged_is_an_error() {
    let (mut engine, template) = from_pdf("invoice-from-pdf");
    let name = template["body"][0]["source"].as_str().unwrap().to_owned();
    let mut file = engine.pdf(&name).unwrap().to_vec();
    let pdf = Document::load_mem(&file).unwrap();
    let (number, _) = pdf.get_page_contents(pdf.get_pages()[&1])[0];
    let find = |from: usize, text: &str| {
        from + file[from..].windows(text.len()).position(|part| part == text.as_bytes()).unwrap() + text.len()
    };
    let start = find(find(0, &format!("\n{number} 0 obj")), "stream\n");
    file[start] ^= 0xFF;
    engine.add_pdf(name.clone(), file).unwrap();
    engine.open_document(template.to_string()).unwrap();
    let options = r#"{"date":"2026-12-24T09:00:00Z"}"#;
    let error = engine.render(&template["sample"].to_string(), options).unwrap_err();
    assert_eq!(error.message, format!("The file {name} in the template can't be read."));
}

/// A paragraph that wasn't in the PDF. What is on several pages has no fields.
fn new_paragraph(dice: &mut Dice, is_repeated: bool) -> Value {
    let mut paragraph = dice.paragraph(30);
    paragraph["style"] = json!("pdf");
    paragraph["content"].as_array_mut().unwrap().retain(|piece| !is_repeated || piece["formField"].is_null());
    paragraph
}

/// Adds something to the last line of a paragraph. Those above it stay the ones of the PDF.
fn go_on(dice: &mut Dice, paragraph: &mut Value) {
    if let Some(lines) = paragraph.pointer_mut("/original/lines") {
        lines.as_array_mut().unwrap().pop();
    }
    let more = "more words ".repeat(dice.roll(30) as usize);
    paragraph["content"].as_array_mut().unwrap().push(json!({ "text": more }));
}

/// Changes something on a page of a PDF, the way people do in the editor.
fn change(dice: &mut Dice, pdf_page: &mut Value) {
    if dice.roll(4) == 0 {
        let mut object = dice.object();
        let wrap = ["front", "behind"][dice.roll(2) as usize];
        let origin = ["text", "page"][dice.roll(2) as usize];
        object["placement"] = json!({ "wrap": wrap, "x": dice.roll(500), "y": dice.roll(900), "origin": origin });
        pdf_page["objects"] = json!([object]);
        return;
    }
    let frames = pdf_page["frames"].as_array_mut().unwrap();
    let number = dice.roll(frames.len() as u64) as usize;
    if frames.len() > 4 && dice.roll(8) == 0 {
        frames.remove(number);
        return;
    }
    let is_repeated = frames[number]["repeat"] == true;
    let content = frames[number]["content"].as_array_mut().unwrap();
    let Some(Value::Array(rows)) = content[0].get_mut("rows") else {
        let at = dice.roll(content.len() as u64) as usize;
        match dice.roll(4) {
            0 if content.len() > 1 => drop(content.remove(at)),
            1 | 2 => content.insert(at, new_paragraph(dice, is_repeated)),
            _ => go_on(dice, &mut content[at]),
        }
        return;
    };
    let at = 1 + dice.roll(rows.len() as u64 - 1) as usize;
    match dice.roll(4) {
        0 if rows.len() > 2 => drop(rows.remove(at)),
        1 => {
            let mut new = vec![rows[at].clone(); 1 + dice.roll(20) as usize];
            for row in &mut new {
                row.as_object_mut().unwrap().remove("original");
                for cell in row["cells"].as_array_mut().unwrap() {
                    cell["content"] = json!([new_paragraph(dice, is_repeated)]);
                }
            }
            rows.splice(at..at, new);
        }
        _ => {
            let cells = rows[at]["cells"].as_array_mut().unwrap();
            let cell = dice.roll(cells.len() as u64) as usize;
            go_on(dice, &mut cells[cell]["content"][0]);
        }
    }
}

/// The numbers of the paragraphs in text blocks. Those in text boxes on the page come after them.
fn paragraphs_in_blocks(body: &Value) -> Vec<usize> {
    let list = |value: &Value, key: &str| value[key].as_array().cloned().unwrap_or_default();
    let mut next = 0;
    let mut found = Vec::new();
    for page in body.as_array().unwrap() {
        for block in list(page, "frames").iter().flat_map(|frame| list(frame, "content")) {
            let cells = list(&block, "rows").iter().flat_map(|row| list(row, "cells")).collect::<Vec<_>>();
            let count = cells.iter().map(|cell| list(cell, "content").len().max(1)).sum::<usize>().max(1);
            found.extend(next..next + count);
            next += count;
        }
        next += list(page, "objects").iter().map(|object| list(object, "content").len()).sum::<usize>();
    }
    found
}

/// What the lines on a page are called. The editor draws those with a new name again.
fn names(engine: &mut Engine, number: usize) -> Vec<(u64, u64)> {
    let view = page(engine, number);
    let lines = view["layers"].as_array().unwrap().iter().flat_map(|layer| layer["text"].as_array().unwrap());
    lines.map(|line| (line["id"].as_u64().unwrap(), line["line"].as_u64().unwrap())).collect()
}

#[test]
fn only_the_line_that_somebody_types_in_is_drawn_again() {
    let (mut engine, mut t) = from_pdf("statement-from-pdf");
    // With more pages, the numbers of the PDF are no longer right, so there are new ones.
    let more = t["body"].as_array().unwrap().clone();
    t["body"].as_array_mut().unwrap().extend(more);
    let pages = engine.editor_open(&t.to_string(), false).unwrap();
    let mut before: Vec<_> = (0..pages).map(|number| names(&mut engine, number)).collect();
    for letters in ["a", "ab"] {
        let cell = &mut t["body"][0]["frames"][3]["content"][0]["rows"][1]["cells"][1];
        cell["content"] = json!([{ "type": "paragraph", "style": "pdf", "content": [{ "text": letters }] }]);
        engine.editor_splice(Story::Body, 0, 1, &json!([t["body"][0]]).to_string()).unwrap();
        let after: Vec<_> = (0..pages).map(|number| names(&mut engine, number)).collect();
        let changed = after.iter().zip(&before).map(|(new, old)| new.iter().filter(|name| !old.contains(name)).count());
        assert_eq!(changed.collect::<Vec<_>>(), [&[1][..], &vec![0; pages - 1]].concat(), "{letters}");
        before = after;
    }
}

/// Whatever somebody changes, the editor shows what opening the result shows, and it can always become a PDF.
#[test]
fn any_change_can_be_shown_and_printed() {
    for (name, seed) in [("invoice-from-pdf", 1), ("statement-from-pdf", 2)] {
        let mut dice = Dice(seed);
        let (mut engine, original) = from_pdf(name);
        let (mut fresh, _) = from_pdf(name);
        for round in 0..20 {
            let mut t = original.clone();
            engine.editor_open(&t.to_string(), false).unwrap();
            for step in 0..6 {
                println!("{name}, round {round}, step {step}"); // only shown if the test fails
                let body = t["body"].as_array_mut().unwrap();
                let at = dice.roll(body.len() as u64) as usize;
                change(&mut dice, &mut body[at]);
                let blocks = json!([body[at]]).to_string();
                let pages = engine.editor_splice(Story::Body, at, 1, &blocks).unwrap();
                assert_eq!(pages, fresh.editor_open(&t.to_string(), false).unwrap());
                assert!(picture(&mut engine, pages) == picture(&mut fresh, pages));
                fresh.open_document(t.to_string()).unwrap();
                let mut data = t["sample"].clone();
                if let Some(items) = data.get_mut("items") {
                    // The editor shows a repeating row once.
                    items.as_array_mut().unwrap().truncate(1);
                }
                let pdf = fresh.render(&data.to_string(), r#"{"date":"2026-12-24T09:00:00Z"}"#).unwrap();
                assert_eq!(Document::load_mem(&pdf).unwrap().get_pages().len(), pages);
            }
            // The arrow keys go through all text blocks, and end somewhere.
            let start = Place { paragraph: 0, offset: 0, trailing: false };
            let mut reached: Vec<usize> = every_place(&mut engine, start).iter().map(|s| s.place.paragraph).collect();
            reached.dedup();
            assert_eq!(reached, paragraphs_in_blocks(&t["body"]));
            walk(&mut engine, start, 0, Step::Down);
        }
    }
}
