//! Edits documents the way the editor in the browser does.

use pdf_template_engine::editor::{Anchor, Caret, Hit, Lines, Place, Step, Stepped, Story};
use pdf_template_engine::engine::Engine;
use serde_json::{Value, json};
use std::collections::BTreeSet;

mod common;
use common::random::{Dice, inputs};
use common::{STORIES, caret, every_place, line, page, paragraph, picture, simple, template, walk, with_fonts};

const START: Place = Place { paragraph: 0, offset: 0, trailing: false };

fn at(paragraph: usize, offset: usize) -> Place {
    Place { paragraph, offset, trailing: false }
}

fn open(template: &Value) -> (Engine, usize) {
    let mut engine = with_fonts();
    let pages = engine.editor_open(&template.to_string(), false).unwrap();
    (engine, pages)
}

fn hit(engine: &mut Engine, page: usize, x: f32, y: f32) -> Hit {
    engine.editor_hit(Story::Body, page, x, y, None).unwrap().unwrap()
}

/// All objects and paragraphs of a page by the numbers of their stories.
fn numbers(content: &Value, layer: usize, what: &str, number: &str) -> Vec<(u64, u64)> {
    let items = content["layers"][layer][what].as_array().unwrap();
    items.iter().map(|item| (item["story"].as_u64().unwrap(), item[number].as_u64().unwrap())).collect()
}

#[test]
fn draws_a_page() {
    let (mut engine, pages) = open(&template("invoice"));
    assert_eq!(pages, 1);
    let content = page(&mut engine, 0);
    let body = &content["layers"][1];
    assert_eq!(body["shading"].as_array().unwrap().len(), 1); // the heading row
    assert_eq!(body["shading"][0][1], "#1F3A5F");
    assert_eq!(body["lines"].as_array().unwrap().len(), 2); // under two rows, because the sample isn't repeated
    let text = body["text"].as_array().unwrap();
    let title = line(&mut engine, 0, &text[0]);
    assert_eq!(title["runs"].as_array().unwrap().len(), 1);
    assert_eq!(title["runs"][0]["glyphs"].as_array().unwrap().len(), 3 * "Invoice 2026-0142".len());
    assert_eq!(title["chips"].as_array().unwrap().len(), 1);
    assert_eq!(title["chips"][0][1], "variable");
    let mut below = content["layers"][0]["text"].as_array().unwrap().iter();
    let footer = below.find(|line| line["story"] == 2).unwrap();
    assert_eq!(line(&mut engine, 0, footer)["chips"][1][1], "field");
    assert!(engine.editor_outline(0, 40).starts_with(r#"{"unitsPerEm":2048,"path":"m"#));
    assert_eq!(engine.editor_page(1, false).unwrap(), "null");
}

#[test]
fn knows_how_far_paragraphs_reach() {
    let cell = json!({ "content": [paragraph("a"), paragraph("")] });
    let table = json!({ "type": "table", "columns": [1, 1], "rows": [{ "cells": [cell, cell] }] });
    let long = paragraph(&"word ".repeat(1200));
    let (mut engine, _) = open(&simple(json!([paragraph(""), table, long])));
    let mut look = |page: usize| -> Value {
        let mut view: Value = serde_json::from_str(&engine.editor_page(page, true).unwrap()).unwrap();
        json!([view["top"], view["layers"][1]["paragraphs"].take()])
    };
    let first = look(0);
    let numbers = |name: &str| -> Vec<f64> {
        first[1].as_array().unwrap().iter().map(|paragraph| paragraph[name].as_f64().unwrap()).collect()
    };
    let (x, top, bottom) = (numbers("x"), numbers("top"), numbers("bottom"));
    assert_eq!(numbers("paragraph"), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
    // Also empty ones have a height, and those in the second column start further to the right.
    assert!((0..6).all(|i| bottom[i] - top[i] > 5.0));
    assert!(x[3] > x[1] + 100.0 && x[1] >= x[0] && x[5] == x[0]);
    assert!(top[1] >= bottom[0] && top[2] >= bottom[1] && top[3] == top[1] && top[5] >= bottom[4]);
    // Of a paragraph that goes on on the next page, only the part there counts.
    let second = look(1);
    assert_eq!(second[1].as_array().unwrap().len(), 1);
    assert_eq!(second[1][0]["top"], second[0]);
    assert!(second[1][0]["bottom"].as_f64().unwrap() > second[0].as_f64().unwrap() + 100.0);
}

#[test]
fn shows_text_whose_font_is_not_there_yet() {
    let mut pictures = Vec::new();
    for font in ["Carlito", "Still loading"] {
        let mut t = simple(json!([paragraph("Hello")]));
        t["styles"]["normal"]["font"] = json!(font);
        let (mut engine, _) = open(&t);
        let view = page(&mut engine, 0);
        pictures.push(line(&mut engine, 0, &view["layers"][1]["text"][0])["runs"].clone());
    }
    assert_eq!(pictures[0], pictures[1]);
}

#[test]
fn marks_variables_that_do_not_work() {
    let mut t = template("invoice");
    t["body"][0]["content"] =
        json!([{ "variable": "total" }, { "variable": "nothing" }, { "variable": "items.price" }]);
    let (mut engine, _) = open(&t);
    let content = page(&mut engine, 0);
    let kinds = |line: Value| {
        line["chips"].as_array().unwrap().iter().map(|c| c[1].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    let title = line(&mut engine, 0, &content["layers"][1]["text"][0]);
    assert_eq!(kinds(title), ["variable", "problem", "problem"]);
}

#[test]
fn walks_through_the_whole_text() {
    for name in ["invoice", "report"] {
        let (mut engine, _) = open(&template(name));
        let right = walk(&mut engine, START, 0, Step::Right);
        let end = right[right.len() - 1];
        let mut left = walk(&mut engine, end.place, end.page, Step::Left);
        left.reverse();
        let places =
            |walked: &[Stepped]| walked.iter().map(|s| (s.place.paragraph, s.place.offset)).collect::<Vec<_>>();
        let mut there = places(&right);
        assert!(there.is_sorted(), "{name}: always forward");
        there.dedup(); // the end of a line and the start of the next are the same place
        let mut back = places(&left);
        back.dedup();
        assert_eq!(there, back, "{name}: the same way back");
        // No paragraph is left out.
        let mut paragraphs: Vec<usize> = there.iter().map(|p| p.0).collect();
        paragraphs.dedup();
        assert_eq!(paragraphs, (0..=end.place.paragraph).collect::<Vec<_>>());
    }
}

#[test]
fn moves_over_letters_and_variables_as_a_whole() {
    let mut t = simple(json!([]));
    t["inputs"] = json!([{ "name": "name", "type": "text" }]);
    t["body"] = json!([{ "type": "paragraph", "content": [{ "text": "e\u{301}👨‍👩‍👧" }, { "variable": "name" }, { "text": "ffi\nb" }] }]);
    let (mut engine, _) = open(&t);
    let offsets: Vec<usize> = walk(&mut engine, START, 0, Step::Right).iter().map(|s| s.place.offset).collect();
    assert_eq!(offsets, [0, 2, 10, 11, 12, 13, 14, 15, 16]);
}

#[test]
fn clicking_on_the_cursor_finds_the_same_place() {
    for name in ["invoice", "languages", "report", "features"] {
        let (mut engine, _) = open(&template(name));
        for Stepped { place, page, .. } in every_place(&mut engine, START) {
            check_click(&mut engine, name, page, place);
        }
    }
}

/// A click on the cursor doesn't move it, even if something lies on top of the text.
fn check_click(engine: &mut Engine, name: &str, page: usize, place: Place) {
    let shown = caret(engine, page, place);
    let y = shown.y + shown.height / 2.0;
    let hit = engine.editor_hit(Story::Body, page, shown.x, y, Some(place.paragraph)).unwrap().unwrap().place;
    let again = caret(engine, page, hit);
    let near = (again.x - shown.x).abs() < 0.1 && (again.y - shown.y).abs() < 8.0 && again.page == shown.page;
    assert!(near, "{name}: {place:?} at {shown:?} became {hit:?} at {again:?}");
}

#[test]
fn up_and_down_reach_every_line_and_keep_the_column() {
    let (mut engine, _) = open(&template("report"));
    let down = walk(&mut engine, START, 0, Step::Down);
    let height = |engine: &mut Engine, s: &Stepped| (s.page, caret(engine, s.page, s.place).y);
    let heights: Vec<(usize, f32)> = down.iter().map(|s| height(&mut engine, s)).collect();
    assert!(heights.is_sorted_by(|a, b| a < b), "always further down");
    // Lines in the left column of the table and everything outside of it.
    let lines: usize = (0..heights[heights.len() - 1].0 + 1)
        .map(|p| {
            let content = page(&mut engine, p);
            let right_column = |x: f64| x > 72.0 + 468.0 / 4.0;
            let lines = content["layers"][1]["text"].as_array().unwrap();
            lines.iter().filter(|line| !right_column(line["x"].as_f64().unwrap())).count()
        })
        .sum();
    let empty = [7, 14, 21, 28, 30].len(); // empty paragraphs have no text to draw, but the cursor stops there
    assert!(down.len() >= lines && down.len() <= lines + empty + 2, "{} steps for {lines} lines", down.len());

    let end = down[down.len() - 1];
    let up = walk(&mut engine, end.place, end.page, Step::Up);
    assert_eq!(up.len(), down.len());

    // From the total of the invoice up through the column of amounts to the date.
    let (mut engine, _) = open(&template("invoice"));
    let total = 15;
    let up = walk(&mut engine, at(total, 1), 0, Step::Up);
    assert_eq!(up.iter().map(|s| s.place.paragraph).collect::<Vec<_>>(), [15, 13, 9, 5, 4, 0]);
}

#[test]
fn home_and_end_stay_on_the_line() {
    let long = "word ".repeat(60);
    let (mut engine, _) = open(&simple(json!([paragraph(&long), paragraph("a\nbc")])));
    let mut go =
        |place: Place, step: Step| engine.editor_step(Story::Body, 0, place, step, None).unwrap().unwrap().place;
    let end = go(START, Step::LineEnd);
    assert!(end.trailing && end.offset > 50 && end.offset < 200, "{end:?}");
    assert_eq!(go(end, Step::LineStart), START);
    let second = go(Place { trailing: false, ..end }, Step::LineEnd);
    assert!(second.offset > end.offset);
    assert_eq!(go(second, Step::LineStart).offset, end.offset);
    assert_eq!(go(at(1, 0), Step::LineEnd).offset, 1);
    assert_eq!(go(at(1, 3), Step::LineStart).offset, 2);
    assert_eq!([go(at(0, 2), Step::WordRight).offset, go(at(0, 7), Step::WordLeft).offset], [5, 5]);
    assert_eq!(
        [go(at(1, 2), Step::WordRight), go(at(1, 0), Step::WordLeft)],
        [at(1, 4), Place { trailing: true, ..at(0, 300) }]
    );
}

#[test]
fn arrows_follow_the_page_in_arabic() {
    let (mut engine, _) = open(&simple(json!([
        { "type": "paragraph", "content": [{ "text": "سلام", "font": "Tajawal" }] },
        { "type": "paragraph", "content": [{ "text": "لا بلا", "font": "Tajawal" }] }
    ])));
    let left = walk(&mut engine, START, 0, Step::Left);
    let end = left[left.len() - 1].place;
    assert_eq!((end.paragraph, end.offset), (1, 6), "left is forward");
    let x: Vec<f32> =
        left.iter().filter(|s| s.place.paragraph == 0).map(|s| caret(&mut engine, 0, s.place).x).collect();
    assert!(x.is_sorted_by(|a, b| a > b), "{x:?}");
}

/// In a paragraph from right to left, the way from the end of a line goes to the start of the next one, on the right.
#[test]
fn arrows_go_from_line_to_line_in_arabic() {
    let text = "هذا نص طويل Lantern Print يمتد على أكثر من سطر واحد 1234 لكي نرى ".repeat(4);
    let (mut engine, _) =
        open(&simple(json!([{ "type": "paragraph", "content": [{ "text": text, "font": "Tajawal" }] }])));
    let left = walk(&mut engine, START, 0, Step::Left);
    let shown: Vec<Caret> = left.iter().map(|s| caret(&mut engine, 0, s.place)).collect();
    let mut lines = 1;
    for (a, b) in shown.iter().zip(&shown[1..]) {
        if (a.y - b.y).abs() < 8.0 {
            assert!(b.x < a.x, "always to the left: {a:?} {b:?}");
        } else {
            assert!(b.y > a.y && b.x > 500.0, "down to the right edge: {a:?} {b:?}");
            lines += 1;
        }
    }
    assert_eq!(lines, 3);
    assert_eq!(left[left.len() - 1].place.offset, text.encode_utf16().count());
    let mut right = walk(&mut engine, left[left.len() - 1].place, 0, Step::Right);
    right.reverse();
    let there: Vec<Caret> = right.iter().map(|s| caret(&mut engine, 0, s.place)).collect();
    assert_eq!(there.len(), shown.len());
    assert!(there.iter().zip(&shown).all(|(a, b)| (a.x - b.x).abs() < 0.1), "the same way back");
}

#[test]
fn knows_where_the_lines_of_a_paragraph_start() {
    let long = "word ".repeat(700);
    let entry =
        json!({ "type": "paragraph", "list": { "type": "number", "level": 1 }, "content": [{ "text": "one" }] });
    let mut t = simple(json!([paragraph(&long), paragraph("a\nbc"), paragraph(""), entry]));
    t["header"] = json!([paragraph("top")]);
    t["inputs"] = json!([{ "name": "terms", "type": "text" }]);
    t["sample"] = json!({ "terms": "Payment within fourteen days. ".repeat(15) });
    let terms = json!({ "type": "paragraph", "content": [{ "text": "Terms: " }, { "variable": "terms" }, { "text": " Thank you." }] });
    t["body"].as_array_mut().unwrap().push(terms);
    let (mut engine, pages) = open(&t);
    assert_eq!(pages, 2);
    let mut lines = |story, paragraph| engine.editor_lines(story, 0, paragraph).unwrap();
    let starts = lines(Story::Body, 0).unwrap().starts;
    let mut others = |paragraph| lines(Story::Body, paragraph).map(|Lines { starts, label }| (starts, label));
    assert_eq!([others(1), others(2)], [Some((vec![0, 2], None)), Some((vec![0], None))]);
    assert_eq!(others(3), Some((vec![0], Some("a.".into()))));
    // The cursor can only be in front of the variable or behind it.
    assert_eq!(others(4), Some((vec![0, 8], None)));
    assert_eq!(others(5), None);
    assert_eq!(lines(Story::Header, 0), Some(Lines { starts: vec![0], label: None }));
    // The first line on the second page is one of them, too.
    let mut place = START;
    for start in &starts {
        assert_eq!(place.offset, *start);
        place = engine.editor_step(Story::Body, 0, place, Step::LineEnd, None).unwrap().unwrap().place;
        place.trailing = false;
    }
    assert_eq!(place.offset, long.len());
}

#[test]
fn gets_past_variables_that_are_longer_than_a_line() {
    let mut t = simple(json!([]));
    t["inputs"] = json!([{ "name": "terms", "type": "text" }]);
    t["sample"] = json!({ "terms": "Payment within fourteen days. ".repeat(15) });
    t["body"] = json!([{ "type": "paragraph", "content": [{ "text": "Terms: " }, { "variable": "terms" }, { "text": " Thank you." }] }]);
    let (mut engine, _) = open(&t);
    let down = walk(&mut engine, at(0, 3), 0, Step::Down);
    assert!(down.len() == 2 && down[1].place.offset >= 8, "{down:?}");
    let up = walk(&mut engine, down[1].place, 0, Step::Up);
    assert!(up.len() == 2 && up[1].place.offset <= 7, "{up:?}");
    let offsets: Vec<usize> = walk(&mut engine, at(0, 6), 0, Step::Right).iter().map(|s| s.place.offset).collect();
    assert_eq!(offsets, (6..=19).collect::<Vec<_>>());
    let last = *walk(&mut engine, at(0, 6), 0, Step::Right).last().unwrap();
    assert_eq!(walk(&mut engine, last.place, 0, Step::Left).len(), 20);
}

#[test]
fn selects_lines_cells_and_paragraph_ends() {
    let (mut engine, _) = open(&simple(json!([paragraph("one"), paragraph(""), paragraph("two")])));
    let parts = engine.editor_selection(Story::Body, 0, at(0, 1), at(2, 2)).unwrap();
    // The rest of the first line with its end, the empty line, and the start of the last.
    assert_eq!(parts.len(), 3);
    let [from, end, to] = [at(0, 1), at(0, 3), at(2, 2)].map(|place| caret(&mut engine, 0, place).x);
    let close = |a: f32, b: f32| (a - b).abs() < 0.01;
    assert!(close(parts[0][0], from) && close(parts[0][0] + parts[0][2], end + 4.0));
    assert!(close(parts[1][2], 4.0));
    assert!(close(parts[2][0] + parts[2][2], to));
    assert!(engine.editor_selection(Story::Body, 0, at(1, 0), at(1, 0)).unwrap().is_empty());
}

#[test]
fn edits_headers_and_footers_on_each_page() {
    let (mut engine, pages) = open(&template("report"));
    assert!(pages > 3);
    for page in [0, 2] {
        let start = engine.editor_caret(Story::Header, page, START).unwrap().unwrap();
        assert_eq!(start.page, page);
        let below = engine.editor_step(Story::Header, page, START, Step::Down, None).unwrap().unwrap();
        assert_eq!((below.page, below.place.paragraph), (page, 0));
        let mut last = below;
        while let Some(next) = engine.editor_step(Story::Header, page, last.place, Step::Right, None).unwrap() {
            last = next;
        }
        assert_eq!(last.page, page, "stays in the header");
    }
    let before = engine.editor_caret(Story::Body, 0, START).unwrap().unwrap().y;
    engine.editor_splice(Story::Header, 0, 1, "[]").unwrap();
    assert!(engine.editor_caret(Story::Body, 0, START).unwrap().unwrap().y < before, "the text moves up");
    assert_eq!(engine.editor_caret(Story::Header, 0, START).unwrap(), None);
    assert!(engine.editor_splice(Story::Header, 1, 1, "[]").is_err());
}

/// Replaces blocks one step at a time and compares with opening the result as a whole.
#[test]
fn editing_gives_the_same_pages_as_opening() {
    let mut t = template("report");
    let (mut engine, mut pages) = open(&t);
    let table = t["body"].as_array().unwrap().iter().position(|b| b["type"] == "table").unwrap();
    let long = json!({ "type": "paragraph", "content": [{ "text": "More text. ".repeat(80) }] });
    let edits = [
        ("/body", 2, 1, json!([paragraph("Changed")])),
        ("/body", 5, 0, json!([long, { "type": "page-break" }, long])),
        ("/body", 0, 3, json!([])),
        ("/header", 0, 1, json!([paragraph("One"), paragraph("Two"), paragraph("Three")])),
        ("/body", table, 1, json!([])),
        ("/footer", 0, 1, json!([{ "type": "paragraph", "content": [{ "field": "page-count" }] }])),
        ("/body", 1, 4, json!([long])),
        ("/header", 0, 3, json!([])),
    ];
    let mut fresh = with_fonts();
    for (story, from, delete, blocks) in edits {
        pages = splice(&mut engine, &mut t, story, from, delete, blocks);
        assert_eq!(pages, fresh.editor_open(&t.to_string(), false).unwrap());
        assert!(picture(&mut engine, pages) == picture(&mut fresh, pages), "after changing the {story} at {from}");
    }
    assert!(pages > 2);
}

fn blocks_of<'a>(t: &'a mut Value, name: &str) -> &'a mut Vec<Value> {
    t.pointer_mut(name).and_then(Value::as_array_mut).unwrap()
}

/// Changes blocks in the editor and in the document.
fn splice(engine: &mut Engine, t: &mut Value, name: &str, from: usize, delete: usize, blocks: Value) -> usize {
    let story = STORIES.iter().find(|(_, other)| *other == name).unwrap().0;
    let pages = engine.editor_splice(story, from, delete, &blocks.to_string()).unwrap();
    blocks_of(t, name).splice(from..from + delete, blocks.as_array().unwrap().clone());
    pages
}

#[test]
fn lines_that_stay_the_same_keep_their_number() {
    let (mut engine, _) = open(&template("report"));
    let ids = |engine: &mut Engine| {
        numbers(&page(engine, 0), 1, "text", "id").into_iter().map(|(_, id)| id).collect::<Vec<_>>()
    };
    let before = ids(&mut engine);
    engine.editor_splice(Story::Body, 0, 1, &json!([paragraph("New title")]).to_string()).unwrap();
    let after = ids(&mut engine);
    assert_ne!(before[0], after[0]);
    let same = after.iter().filter(|id| before.contains(id)).count();
    assert!(same + 2 >= after.len().min(before.len()), "{same} of {}", after.len());
}

/// The same with documents and changes that look random, and with every place for the cursor in them. The editor shows
/// everything once, so it makes no difference whether some of it repeats.
#[test]
fn any_document_can_be_edited() {
    let mut dice = Dice(7);
    let (mut engine, mut fresh) = (with_fonts(), with_fonts());
    for round in 0..40 {
        let mut t = simple(json!(dice.body()));
        let height = 90 + dice.roll(400);
        t["page"] =
            json!({ "width": 260, "height": height, "margins": { "top": 20, "right": 20, "bottom": 20, "left": 20 } });
        // Some have other headers and footers on the first page, on even pages, or on both.
        for name in ["firstPage", "evenPages"] {
            if dice.roll(3) == 0 {
                t[name] = json!({ "header": dice.furniture(), "footer": dice.furniture() });
            }
        }
        let format = ["1", "a", "I"][dice.roll(3) as usize];
        t["pageNumbers"] = json!({ "format": format, "start": 1 + dice.roll(12) });
        let stories: Vec<&str> =
            STORIES.iter().map(|(_, name)| *name).filter(|name| t.pointer(name).is_some()).collect();
        // One letter on each line fills hundreds of pages, which only takes time.
        if engine.editor_open(&t.to_string(), false).unwrap() > 20 {
            continue;
        }
        for change in 0..4 {
            println!("round {round}, change {change}"); // only shown if the test fails
            let name = stories[dice.roll(stories.len() as u64 + 1).saturating_sub(1) as usize];
            let is_body = name == "/body";
            let mut length = blocks_of(&mut t, name).len();
            let from = dice.roll(length as u64 + 1) as usize;
            let delete = dice.roll((length - from) as u64 + 1) as usize;
            let mut blocks: Vec<Value> = if is_body || dice.roll(2) == 0 { dice.body() } else { dice.furniture() };
            blocks.truncate(if is_body { 3 } else { 1 });
            blocks.retain(|block| is_body || block["type"] != "page-break");
            length += blocks.len();
            assert!(length < 40);
            let pages = splice(&mut engine, &mut t, name, from, delete, json!(blocks));
            let mut in_sections = t.clone();
            in_sections["inputs"] = inputs();
            for name in &stories {
                let blocks = blocks_of(&mut in_sections, name);
                *blocks = dice.in_sections(blocks, &[]);
            }
            assert_eq!(pages, fresh.editor_open(&in_sections.to_string(), false).unwrap());
            assert!(picture(&mut engine, pages) == picture(&mut fresh, pages), "after changing the {name} at {from}");
        }
        if engine.editor_page(20, false).unwrap() == "null" {
            check_places(&mut engine, &t);
        }
    }
}

/// Every paragraph can be reached, and the way there leads neither into a text box nor out of one.
fn check_places(engine: &mut Engine, t: &Value) {
    let mut boxes: Vec<Vec<usize>> = Vec::new();
    let mut outside = Vec::new();
    let mut next = 0;
    for block in t["body"].as_array().unwrap() {
        let count = |content: &Value| content.as_array().map_or(0, Vec::len);
        match block["type"].as_str().unwrap() {
            "shape" => {
                boxes.push((next..next + count(&block["content"])).collect());
                next += count(&block["content"]);
                continue;
            }
            "paragraph" => outside.push(next),
            "table" => {
                let cells = block["rows"].as_array().unwrap().iter().flat_map(|row| row["cells"].as_array().unwrap());
                let paragraphs: usize = cells.map(|cell| count(&cell["content"]).max(1)).sum();
                outside.extend(next..next + paragraphs);
            }
            _ => continue,
        }
        next = outside[outside.len() - 1] + 1;
    }
    boxes.push(outside);
    for paragraphs in boxes.iter().filter(|paragraphs| !paragraphs.is_empty()) {
        let places = every_place(engine, at(paragraphs[0], 0));
        let reached: BTreeSet<usize> = places.iter().map(|stepped| stepped.place.paragraph).collect();
        assert_eq!(reached.into_iter().collect::<Vec<_>>(), *paragraphs);
        for Stepped { place, page, .. } in places {
            check_click(engine, "random", page, place);
        }
    }
}

/// While somebody is editing, a document isn't always one that could be saved.
#[test]
fn shows_broken_tables() {
    let cell = |text: &str, colspan: usize, rowspan: usize| json!({ "colspan": colspan, "rowspan": rowspan, "content": [paragraph(text)] });
    let tables = [
        json!({ "columns": [1, 1], "rows": [{ "cells": [cell("a", 1, 1)] }, { "cells": [cell("b", 1, 1), cell("c", 1, 1), cell("d", 2, 1)] }] }),
        json!({ "columns": [1, 1], "headerRows": 5, "rows": [{ "cells": [cell("a", 5, 7), cell("b", 0, 0)] }, { "cells": [cell("c", 1, 1), cell("d", 1, 1)] }] }),
        json!({ "columns": [1], "headerRows": 1, "rows": [{ "cells": [cell("a", 1, 3), cell("b", 1, 1)] }, { "cells": [cell("c", 1, 1)] }, { "cells": [] }, { "cells": [cell("d", 1, 1)] }] }),
        json!({ "columns": [], "rows": [{ "cells": [cell("a", 1, 1), cell("b", 1, 1)] }, { "cells": [cell("c", 1, 1), cell("d", 1, 1)] }] }),
        json!({ "columns": [0, 0], "width": 0, "rows": [{ "cells": [cell("a", 1, 1), cell("b", 1, 1)] }, { "cells": [cell("c", 1, 1), cell("d", 1, 1)] }] }),
    ];
    for mut table in tables {
        table["type"] = json!("table");
        let (mut engine, pages) = open(&simple(json!([table, paragraph("after")])));
        assert_eq!(pages, 1);
        let mut found = numbers(&page(&mut engine, 0), 1, "text", "paragraph");
        found.sort();
        assert_eq!(found, [(0, 0), (0, 1), (0, 2), (0, 3), (0, 4)], "{table}");
        for paragraph in 0..5 {
            let shown = caret(&mut engine, 0, at(paragraph, 1));
            assert!(shown.x.is_finite() && shown.y.is_finite(), "{table}");
        }
    }
}

#[test]
fn knows_the_boxes_of_a_page() {
    let mut t = simple(json!([]));
    let place = |wrap: &str, y: i32| json!({ "wrap": wrap, "x": 100, "y": y, "origin": "text" });
    let shape = |wrap: &str, y: i32, texts: &[&str]| {
        let content: Vec<Value> = texts.iter().map(|text| paragraph(text)).collect();
        json!({ "type": "shape", "shape": "rectangle", "width": 200, "height": 100, "fill": "#FFEEDD", "placement": place(wrap, y), "content": content })
    };
    t["body"] = json!([
        paragraph("before"),
        shape("front", 0, &["first", "second"]),
        shape("behind", 150, &["below"]),
        { "type": "image", "source": "images/a.png", "width": 50, "height": 30, "placement": place("square", 300) },
        paragraph(&"text ".repeat(500)),
        paragraph("after")
    ]);
    let (mut engine, _) = open(&t);
    let content = page(&mut engine, 0);
    let objects = content["layers"][1]["objects"].as_array().unwrap();
    assert_eq!(numbers(&content, 1, "objects", "object"), [(0, 0), (0, 1), (0, 2)]);
    assert_eq!(objects.iter().map(|o| o["behind"] == true).collect::<Vec<_>>(), [false, true, false]);
    let source = |object: &Value| object["drawing"]["source"].clone();
    assert_eq!((source(&objects[2]), source(&objects[0])), (json!("images/a.png"), Value::Null));
    assert_eq!(
        objects[0]["drawing"]["paths"][0],
        json!({ "path": "M0 0L200 0L200 100L0 100Z", "fill": "#FFEEDD", "stroke": null, "width": 0.0 })
    );
    let boxes: Vec<(u64, Option<u64>)> = {
        let mut lines: Vec<_> = content["layers"][1]["text"].as_array().unwrap().iter().collect();
        lines.dedup_by_key(|line| line["paragraph"].clone());
        lines.iter().map(|line| (line["paragraph"].as_u64().unwrap(), line["box"].as_u64())).collect()
    };
    assert_eq!(boxes, [(0, None), (1, Some(0)), (2, Some(0)), (3, Some(1)), (4, None), (5, None)]);

    let at_object = |i: usize, x: f32, y: f32| {
        let get = |key: &str| objects[i][key].as_f64().unwrap() as f32;
        (get("x") + x, get("y") + y)
    };
    // The box in front gets every click on it, and the one behind only those beside the letters.
    let (x, y) = at_object(0, 150.0, 95.0);
    assert_eq!(hit(&mut engine, 0, x, y).place, Place { trailing: true, ..at(2, 6) });
    let (x, y) = at_object(1, 20.0, 50.0);
    let on_text = hit(&mut engine, 0, x, y);
    assert!(on_text.on_text && on_text.place.paragraph == 4);
    // Someone who selects text outside of the boxes stays there.
    let (x, y) = at_object(0, 10.0, 10.0);
    let beside = |engine: &mut Engine, paragraph| engine.editor_hit(Story::Body, 0, x, y, Some(paragraph)).unwrap();
    assert_eq!([1, 2, 4].map(|p| beside(&mut engine, p).unwrap().place.paragraph), [1, 1, 4]);
    // The arrows neither lead into a box nor out of it.
    let mut go = |place, step| engine.editor_step(Story::Body, 0, place, step, None).unwrap().map(|s| s.place);
    assert_eq!(go(at(0, 6), Step::Right), Some(at(4, 0)));
    assert_eq!(go(at(4, 0), Step::Left), Some(Place { trailing: true, ..at(0, 6) }));
    assert_eq!(go(at(1, 5), Step::Right), Some(at(2, 0)));
    assert_eq!((go(at(2, 6), Step::Right), go(at(1, 0), Step::Left)), (None, None));
    assert_eq!((go(at(2, 0), Step::Down), go(at(1, 0), Step::Up)), (None, None));
    assert_eq!(go(at(0, 0), Step::Down), Some(at(4, 0)));
    // A selection around a box leaves its text alone.
    let mut count = |from, to| engine.editor_selection(Story::Body, 0, from, to).unwrap().len();
    assert_eq!([count(at(1, 0), at(2, 3)), count(at(0, 0), at(4, 1)), count(at(2, 0), at(4, 1))], [2, 2, 1]);
}

#[test]
fn finds_images_and_variables_in_the_text() {
    let mut t = simple(json!([]));
    t["inputs"] = json!([{ "name": "name", "type": "text" }]);
    t["body"] = json!([{ "type": "paragraph", "content": [
        { "text": "ab" }, { "image": { "source": "images/a.png", "width": 60, "height": 40 } }, { "variable": "name", "highlight": "#FFFF00" }
    ] }]);
    let (mut engine, _) = open(&t);
    let content = page(&mut engine, 0);
    let drawn = line(&mut engine, 0, &content["layers"][1]["text"][0]);
    assert_eq!(drawn["pictures"].as_array().unwrap().len(), 1);
    let picture = &drawn["pictures"][0];
    assert_eq!((&picture[1]["source"], &picture[2]), (&json!("images/a.png"), &json!(2)));
    assert_eq!((drawn["chips"].as_array().unwrap().len(), &drawn["highlights"][0][1]), (1, &json!("#FFFF00")));
    let [before, after] = [2, 3].map(|offset| caret(&mut engine, 0, at(0, offset)));
    assert_eq!((after.x - before.x, before.height > 5.0), (60.0, true));
    let baseline = after.y + after.height * 0.75;
    let on_image = hit(&mut engine, 0, before.x + 10.0, baseline - 30.0);
    assert_eq!((on_image.on_text, on_image.picture, on_image.place), (true, Some(2), at(0, 2)));
    let on_name = hit(&mut engine, 0, after.x + 10.0, baseline - 3.0);
    assert_eq!((on_name.on_text, on_name.picture, on_name.place), (true, None, at(0, 3)));
    assert!(!hit(&mut engine, 0, after.x + 200.0, baseline).on_text);
}

#[test]
fn draws_barcodes_with_their_text() {
    let mut t = simple(json!([]));
    t["inputs"] = json!([{ "name": "ean", "type": "text" }]);
    t["sample"] = json!({ "ean": "123" });
    let content = json!([{ "variable": "ean" }]);
    let of_ean = json!({ "kind": "ean-13", "content": content, "width": 95, "height": 50, "showText": true });
    t["body"] = json!([
        { "type": "barcode", "kind": "code-39", "content": [{ "text": "A" }], "width": 47, "height": 20, "color": "#0000FF" },
        { "type": "paragraph", "content": [{ "text": "ab" }, { "barcode": of_ean }] },
    ]);
    let (mut engine, _) = open(&t);
    let drawn = page(&mut engine, 0);
    let drawing = &drawn["layers"][1]["objects"][0]["drawing"];
    let path = drawing["paths"][0]["path"].as_str().unwrap();
    assert!(path.starts_with("M0 0h1v20h-1zM4 0h1v20h-1zM6 0h3v20h-3z"), "one point for each part: {path}");
    assert_eq!((&drawing["paths"][0]["fill"], &drawing["runs"]), (&json!("#0000FF"), &json!([])));

    // Its sample doesn't fit, so this is an example.
    let content = line(&mut engine, 0, &drawn["layers"][1]["text"][0]);
    let picture = &content["pictures"][0];
    assert_eq!(picture[1]["problem"], "The EAN-13 barcode must have 13 digits, not \"123\"");
    let letters = picture[1]["runs"][0]["glyphs"].as_array().unwrap();
    assert_eq!(letters.len(), 3 * 3, "the text is the one that the sample has");
    let bars = picture[1]["paths"][0]["path"].as_str().unwrap();
    let height: f64 = bars.split(['v', 'h']).nth(2).unwrap().parse().unwrap();
    let baseline = letters[2].as_f64().unwrap();
    assert!(height > 35.0 && height < baseline && baseline < 50.0, "{height} {baseline}");
}

#[test]
fn draws_fields_with_their_text() {
    let mut t = simple(json!([]));
    t["version"] = json!(5);
    t["inputs"] = json!([{ "name": "country", "type": "text" }]);
    t["sample"] = json!({ "country": "Italy" });
    let border = json!({ "color": "#808080", "width": 2 });
    let field = |kind: &str, name: &str| json!({ "kind": kind, "name": name, "width": 100, "height": 40 });
    let mut note = field("text", "note");
    (note["type"], note["multiline"], note["value"]) = (json!("form-field"), json!(true), json!("one\ntwo"));
    (note["border"], note["fill"], note["color"]) = (border.clone(), json!("#EEEEEE"), json!("#0000FF"));
    let mut plan = field("radio", "plan");
    (plan["option"], plan["checked"], plan["border"]) = (json!("a"), json!(true), border);
    let mut country = field("dropdown", "country");
    (country["options"], country["value"]) = (json!(["France"]), json!([{ "variable": "country" }]));
    let mut tick = field("checkbox", "tick");
    tick["checked"] = json!(true);
    let pieces = json!([{ "text": "ab" }, { "formField": plan }, { "formField": country }, { "formField": tick }]);
    t["body"] = json!([note, { "type": "paragraph", "content": pieces }]);
    let (mut engine, _) = open(&t);
    let drawn = page(&mut engine, 0);
    let drawing = &drawn["layers"][1]["objects"][0]["drawing"];
    let path = json!({ "path": "M1 1L99 1L99 39L1 39Z", "fill": "#EEEEEE", "stroke": "#808080", "width": 2.0 });
    assert_eq!((&drawing["field"], &drawing["paths"]), (&json!("text"), &json!([path])));
    let runs = drawing["runs"].as_array().unwrap();
    assert_eq!((runs.len(), &runs[1]["color"]), (2, &json!("#0000FF")), "one for each line");

    let item = &drawn["layers"][1]["text"][0];
    let content = line(&mut engine, 0, item);
    let [plan, country, tick] = &content["pictures"].as_array().unwrap()[..] else { panic!() };
    let paths = |picture: &Value| picture[1]["paths"].as_array().unwrap().clone();
    assert_eq!((paths(plan).len(), &paths(plan)[1]["fill"]), (2, &paths(tick)[0]["stroke"]), "the edge and the dot");
    assert_eq!((paths(tick).len(), &paths(tick)[0]["fill"]), (1, &Value::Null), "only the tick");
    assert_eq!((&country[1]["field"], paths(country).len()), (&json!("dropdown"), 0));
    assert_eq!(country[1]["problem"], "\"Italy\" isn't one of the options of the field country");
    assert_eq!((&plan[2], &country[2], &tick[2]), (&json!(2), &json!(3), &json!(4)));

    // They are where they are drawn, also below the line.
    let at = |key: &str| item[key].as_f64().unwrap() as f32;
    let [left, top] = [0, 1].map(|i| country[0][i].as_f64().unwrap() as f32);
    for y in [1.0, 39.0] {
        let hit = hit(&mut engine, 0, at("x") + left + 50.0, at("y") + top + y);
        assert_eq!(hit.picture, Some(3), "{y}");
    }
}

#[test]
fn draws_numbers_and_bullets_even_for_empty_entries() {
    let entry =
        |text: &str| json!({ "type": "paragraph", "list": { "type": "number" }, "content": [{ "text": text }] });
    let (mut engine, _) = open(&simple(json!([entry("one"), entry(""), entry("three")])));
    let content = page(&mut engine, 0);
    assert_eq!(numbers(&content, 1, "text", "paragraph"), [(0, 0), (0, 0), (0, 1), (0, 2), (0, 2)]);
    let lines = content["layers"][1]["text"].as_array().unwrap().clone();
    assert_eq!(lines.iter().map(|line| line["line"].as_u64().unwrap()).collect::<Vec<_>>(), [1, 0, 1, 1, 0]);
    let label = line(&mut engine, 0, &lines[2]);
    assert_eq!(label["runs"][0]["glyphs"].as_array().unwrap().len(), 3 * "2.".len());
    // The number changes with the entries above, and the text stays the same.
    engine.editor_splice(Story::Body, 0, 1, "[]").unwrap();
    let after = page(&mut engine, 0)["layers"][1]["text"].as_array().unwrap().clone();
    assert_eq!(after[2]["id"], lines[4]["id"]);
    assert_ne!(after[1]["id"], lines[3]["id"]);
}

#[test]
fn has_a_header_of_its_own_on_the_first_page() {
    let mut t = simple(
        json!([paragraph("a"), { "type": "page-break" }, paragraph("b"), { "type": "page-break" }, paragraph("c")]),
    );
    t["header"] = json!([paragraph("usual")]);
    t["firstPage"] = json!({ "header": [paragraph("first"), paragraph("page")], "footer": [] });
    let (mut engine, pages) = open(&t);
    assert_eq!(pages, 3);
    let mut below = |p: usize| numbers(&page(&mut engine, p), 0, "text", "paragraph");
    assert_eq!([below(0), below(1), below(2)], [vec![(3, 0), (3, 1)], vec![(1, 0)], vec![(1, 0)]]);
    let caret = |engine: &mut Engine, story, page| engine.editor_caret(story, page, START).unwrap();
    assert!(caret(&mut engine, Story::FirstHeader, 0).is_some() && caret(&mut engine, Story::Header, 0).is_none());
    assert!(caret(&mut engine, Story::FirstHeader, 1).is_none() && caret(&mut engine, Story::Header, 1).is_some());
    engine.editor_splice(Story::FirstHeader, 1, 1, "[]").unwrap();
    assert_eq!(numbers(&page(&mut engine, 0), 0, "text", "paragraph"), [(3, 0)]);
}

#[test]
fn has_headers_of_their_own_on_even_pages() {
    let next = json!({ "type": "page-break" });
    let body = [paragraph("a"), next.clone(), paragraph("b"), next.clone(), paragraph("c"), next, paragraph("d")];
    let mut t = simple(json!(body));
    let numbered =
        |text: &str| json!([{ "type": "paragraph", "content": [{ "text": text }, { "field": "page-number" }] }]);
    t["header"] = numbered("odd ");
    t["evenPages"] = json!({ "header": [paragraph("even")], "footer": numbered("") });
    t["pageNumbers"] = json!({ "format": "i" });
    let (mut engine, pages) = open(&t);
    assert_eq!(pages, 4);
    let mut below = |p: usize| numbers(&page(&mut engine, p), 0, "text", "paragraph");
    assert_eq!(
        [below(0), below(1), below(2), below(3)],
        [vec![(1, 0)], vec![(5, 0), (6, 0)], vec![(1, 0)], vec![(5, 0), (6, 0)]]
    );
    let mut has = |story, page| engine.editor_caret(story, page, START).unwrap().is_some();
    assert_eq!([0, 1, 2, 3].map(|page| has(Story::Header, page)), [true, false, true, false]);
    assert_eq!([0, 1, 2, 3].map(|page| has(Story::EvenHeader, page)), [false, true, false, true]);
    // Text can only be changed for all of these pages at once.
    let places = [1, 3].map(|page| engine.editor_caret(Story::EvenFooter, page, START).unwrap().unwrap().y);
    engine.editor_splice(Story::EvenFooter, 0, 1, &json!([paragraph("x"), paragraph("y")]).to_string()).unwrap();
    let after = [1, 3].map(|page| engine.editor_caret(Story::EvenFooter, page, START).unwrap().unwrap().y);
    assert!(after[0] < places[0] && after[1] < places[1], "a longer footer starts further up");
    assert!(engine.editor_splice(Story::FirstHeader, 0, 1, "[]").is_err(), "there is none");
}

#[test]
fn shows_a_header_that_no_page_has_yet_on_an_extra_page() {
    let mut t = simple(json!([paragraph("a")]));
    let field = |name: &str| json!({ "field": name });
    t["header"] =
        json!([{ "type": "paragraph", "content": [field("page-number"), { "text": " of " }, field("page-count")] }]);
    t["firstPage"] = json!({ "header": [paragraph("first")], "footer": [] });
    let (mut engine, pages) = open(&t);
    assert_eq!(pages, 1);
    let header = |engine: &mut Engine, p: usize| {
        let lines = page(engine, p)["layers"][0]["text"].as_array().unwrap().clone();
        assert_eq!(lines.len(), 1);
        (lines[0]["story"].as_u64().unwrap(), line(engine, p, &lines[0])["runs"].clone())
    };
    let first = header(&mut engine, 0);
    assert_eq!(engine.editor_extra_pages(1).unwrap(), 2);
    assert_eq!(engine.editor_sizes().unwrap()[0].2, 2);
    assert_eq!(header(&mut engine, 0), first);
    // It has the numbers that it would have if the text went on there, but no text.
    let (story, second) = header(&mut engine, 1);
    assert_eq!(story, 1);
    assert_eq!(page(&mut engine, 1)["layers"][1]["text"], json!([]));
    assert!(engine.editor_caret(Story::Header, 1, START).unwrap().is_some());
    assert_eq!(engine.editor_hit(Story::Body, 1, 100.0, 300.0, None).unwrap(), None);
    assert_eq!(engine.editor_step(Story::Body, 0, START, Step::Down, None).unwrap(), None);
    // The text can also go on there, and then the extra page is the one after it.
    let more = json!([{ "type": "page-break" }, paragraph("b")]).to_string();
    assert_eq!(engine.editor_splice(Story::Body, 1, 0, &more).unwrap(), 3);
    assert_eq!(numbers(&page(&mut engine, 1), 1, "text", "paragraph"), [(0, 1)]);
    assert_ne!(header(&mut engine, 1).1, second, "of 3");
    assert_eq!(engine.editor_extra_pages(0).unwrap(), 2);
    assert_eq!(header(&mut engine, 1).1, second);
    assert_eq!(engine.editor_page(2, false).unwrap(), "null");
    // Nothing of this is left for the next document.
    engine.editor_extra_pages(2).unwrap();
    assert_eq!(engine.editor_open(&t.to_string(), false).unwrap(), 1);
}

#[test]
fn finds_the_block_that_an_object_belongs_to() {
    let image = json!({ "type": "image", "source": "images/a.png", "width": 50, "height": 30, "placement": { "wrap": "square", "x": 0, "y": 10, "origin": "text" } });
    let (mut engine, _) =
        open(&simple(json!([paragraph("a"), image, paragraph("b"), { "type": "page-break" }, paragraph("c")])));
    let anchor =
        |engine: &mut Engine, page, y| engine.editor_anchor(Story::Body, page, [0.0, y, 1.0, 1.0], None).unwrap();
    let top = anchor(&mut engine, 0, 0.0).unwrap();
    assert_eq!(top.block, 0, "above the text, the first block");
    assert_eq!(anchor(&mut engine, 0, top.y + 5.0), Some(top));
    // Behind the image comes the paragraph it belongs to.
    let Anchor { block, y } = anchor(&mut engine, 0, top.y + 30.0).unwrap();
    assert_eq!(block, 2);
    let image = &page(&mut engine, 0)["layers"][1]["objects"][0];
    assert!((image["y"].as_f64().unwrap() as f32 - y - 10.0).abs() < 0.01);
    let starts = engine.editor_starts(Story::Body, 0).unwrap();
    assert_eq!(starts.iter().map(|(block, _)| *block).collect::<Vec<_>>(), [0, 1, 2, 3]);
    assert_eq!((starts[0].1, starts[1].1, starts[2].1), (top.y, y, y), "both start where the paragraph does");
    assert_eq!(engine.editor_starts(Story::Header, 0).unwrap(), []);
    assert_eq!(anchor(&mut engine, 0, 700.0).unwrap().block, 3);
    assert_eq!(anchor(&mut engine, 1, 700.0).unwrap().block, 4);
    assert_eq!(anchor(&mut engine, 2, 0.0), None);
    assert_eq!(engine.editor_anchor(Story::Header, 0, [0.0; 4], None).unwrap(), None);
}
