use super::cursor::Cursor;
use super::page::{Page, Story};
use super::tests::{fonts, pages};
use crate::content::PictureKind;
use serde_json::{Value, json};

const PAGE_WIDTH: f32 = 320.0;
/// The lines are between these, and all tests that don't say otherwise have them.
const LEFT: f32 = 10.0;
const RIGHT: f32 = 310.0;

/// The texts of a line from left to right, without what tabs leave empty, and where they start and end.
type Found = Vec<(String, f32, f32)>;

fn lines_of(page: &Page, story: Story) -> Vec<Found> {
    let fonts = fonts();
    let mut lines = Vec::new();
    for placed in page.text.iter().filter(|placed| placed.story == story) {
        for line in placed.from..placed.to {
            let clusters = placed.block.glyphs(&fonts, line).clusters;
            let parts = clusters.split(|cluster| cluster.is_tab).filter_map(|part| {
                let visible = || part.iter().filter(|cluster| !cluster.is_space && !cluster.is_line_break);
                let (first, last) = (visible().next()?, visible().next_back()?);
                let mut inside: Vec<_> = part.iter().collect();
                inside.sort_by_key(|cluster| cluster.text.start);
                let text = inside.iter().map(|cluster| &placed.block.text[cluster.text.clone()]).collect::<String>();
                Some((text.trim().to_string(), placed.x + first.x, placed.x + last.x + last.width))
            });
            lines.push(parts.collect());
        }
    }
    lines
}

fn text(text: &str) -> Value {
    json!({ "type": "paragraph", "content": [{ "text": text }] })
}

fn paper() -> Value {
    let margins = json!({ "top": 60, "right": PAGE_WIDTH - RIGHT, "bottom": 10, "left": LEFT });
    json!({ "width": PAGE_WIDTH, "height": 400, "margins": margins, "headerDistance": 0 })
}

fn page_of(header: &[Value], body: &[Value]) -> super::Pages {
    pages(json!({ "version": 6, "page": paper(), "header": header, "body": body, "fallbackFonts": ["Tajawal"] }))
}

fn header(blocks: &[Value]) -> Vec<Found> {
    lines_of(&page_of(blocks, &[]).pages[0].furniture, Story::Header)
}

fn body(blocks: &[Value]) -> Vec<Found> {
    lines_of(&page_of(&[], blocks).pages[0].body, Story::Body)
}

/// Compares places on a line. A letter for each text says what is known about it: whether it starts there ("l"), has its
/// middle there ("c") or ends there ("r").
#[track_caller]
fn check(found: &Found, expected: &[(&str, char, f32)]) {
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for ((text, left, right), (expected_text, kind, place)) in found.iter().zip(expected) {
        let at = match kind {
            'l' => *left,
            'c' => (left + right) / 2.0,
            _ => *right,
        };
        assert!(text == expected_text && (at - place).abs() < 0.06, "{found:?} should be {expected:?}");
    }
}

const MIDDLE: f32 = PAGE_WIDTH / 2.0;

#[test]
fn tabs_in_headers_lead_to_the_middle_and_the_end() {
    let one = |sample: &str| {
        let mut lines = header(&[text(sample)]);
        assert_eq!(lines.len(), 1, "{lines:?}");
        lines.remove(0)
    };
    check(&one("Acme\tTitle\tPage 1"), &[("Acme", 'l', LEFT), ("Title", 'c', MIDDLE), ("Page 1", 'r', RIGHT)]);
    check(&one("Acme\t\tPage 1"), &[("Acme", 'l', LEFT), ("Page 1", 'r', RIGHT)]);
    check(&one("\tTitle"), &[("Title", 'c', MIDDLE)]);
    check(&one("\tTitle\t"), &[("Title", 'c', MIDDLE)]);
    check(&one("\t\tPage 1"), &[("Page 1", 'r', RIGHT)]);
    check(&one("Acme\t"), &[("Acme", 'l', LEFT)]);
    check(&one("\t\t"), &[]);
    // More of them only leave a gap.
    let four = one("One\tTwo\tThree\tFour");
    check(&four, &[("One", 'l', LEFT), ("Two", 'c', MIDDLE), ("Three", 'r', four[3].1 - 6.0), ("Four", 'r', RIGHT)]);
}

#[test]
fn the_middle_of_a_header_makes_room_for_its_ends() {
    // The first part reaches further than where the second one would start.
    let left = header(&[text("A name that takes more than half of the line\tTitle\tPage 1")]).remove(0);
    let end_of_name = left[0].2;
    assert!(end_of_name > MIDDLE);
    check(&left, &[(&left[0].0, 'l', LEFT), ("Title", 'l', end_of_name + 6.0), ("Page 1", 'r', RIGHT)]);
    let right = header(&[text("Acme\tTitle\tA last part that takes more than half of the line")]).remove(0);
    let start_of_last = right[2].1;
    assert!(start_of_last < MIDDLE);
    check(&right, &[("Acme", 'l', LEFT), ("Title", 'r', start_of_last - 6.0), (&right[2].0, 'r', RIGHT)]);
}

#[test]
fn parts_of_a_header_move_to_the_next_line_as_a_whole() {
    let name = "A name that takes almost all of the line, and that happens a lot";
    let lines = header(&[text(&format!("{name}\tTitle of it\tPage 1 of 3"))]);
    assert_eq!(lines.len(), 2, "{lines:?}");
    check(&lines[0], &[(name, 'l', LEFT)]);
    // They are still the second and the third one.
    check(&lines[1], &[("Title of it", 'c', MIDDLE), ("Page 1 of 3", 'r', RIGHT)]);
    // What is wider than a line can't stay together, and its last line leaves room for the next part.
    let title =
        "A title that is much longer than one line can be, and so it goes on in the next one, whatever that looks like";
    let lines = header(&[text(&format!("Acme\t{title}\tPage 1"))]);
    let all: Vec<&str> = lines.iter().flatten().map(|(text, ..)| &**text).collect();
    assert_eq!(all.join(" "), format!("Acme {title} Page 1"));
    let last = lines.last().unwrap();
    assert!(lines.len() > 1 && last.len() == 2 && (last[1].2 - RIGHT).abs() < 0.06, "{lines:?}");
}

#[test]
fn a_line_break_in_a_header_starts_again_at_the_left() {
    let lines = header(&[text("Acme\t\tPage 1\n1 Main Street\tDraft\tJanuary\nLast")]);
    check(&lines[0], &[("Acme", 'l', LEFT), ("Page 1", 'r', RIGHT)]);
    check(&lines[1], &[("1 Main Street", 'l', LEFT), ("Draft", 'c', MIDDLE), ("January", 'r', RIGHT)]);
    check(&lines[2], &[("Last", 'l', LEFT)]);
}

#[test]
fn the_middle_of_a_header_is_that_of_the_page_whatever_is_beside_it() {
    let logo = json!({ "type": "shape", "shape": "rectangle", "width": 60, "height": 30, "fill": "#CCCCCC",
        "placement": { "wrap": "square", "x": 0, "y": 0, "origin": "text" } });
    let line = header(&[logo.clone(), text("Acme\tTitle\tPage 1")]).remove(0);
    assert!(line[0].1 > LEFT + 60.0);
    check(&line, &[("Acme", 'l', line[0].1), ("Title", 'c', MIDDLE), ("Page 1", 'r', RIGHT)]);
    // An indent doesn't move the middle, either. The end stays in front of the one on the right.
    let mut indented = text("Acme\tTitle\tPage 1");
    indented["indent"] = json!({ "start": 50, "end": 20 });
    let line = header(&[indented]).remove(0);
    check(&line, &[("Acme", 'l', LEFT + 50.0), ("Title", 'c', MIDDLE), ("Page 1", 'r', RIGHT - 20.0)]);
    // A part that is too wide to stand next to the logo goes below it, where it's still in one piece.
    let title = "Some title that is far too long to be next to the logo";
    let all = page_of(&[logo, text(&format!("\t{title}"))], &[]);
    let page = &all.pages[0].furniture;
    assert!(page.text[0].extent(0).0 >= page.objects[0].rect.bottom());
    check(&lines_of(page, Story::Header)[0], &[(title, 'c', MIDDLE)]);
}

#[test]
fn tabs_in_text_lead_to_the_next_of_many_places() {
    let one = |sample: &str| body(&[text(sample)]).remove(0);
    check(&one("A\tB\tC"), &[("A", 'l', LEFT), ("B", 'l', LEFT + 36.0), ("C", 'l', LEFT + 72.0)]);
    check(&one("\t\tB"), &[("B", 'l', LEFT + 72.0)]);
    check(&one("Longer than that\tB"), &[("Longer than that", 'l', LEFT), ("B", 'l', LEFT + 108.0)]);
    // There's always a gap that can be seen.
    let line = one("miniiim\tB");
    assert!((LEFT + 33.0..LEFT + 36.0).contains(&line[0].2), "{line:?}");
    check(&line, &[("miniiim", 'l', LEFT), ("B", 'l', LEFT + 72.0)]);
    // The same in the cell of a table and in a text box, also in those of a header.
    let cell = json!({ "type": "table", "columns": [1], "cellPadding": { "x": 0, "y": 0 }, "rows": [{ "cells": [{ "content": [text("A\tB")] }] }] });
    let shape = json!({ "type": "shape", "shape": "rectangle", "width": 200, "height": 40, "padding": { "x": 0, "y": 0 }, "content": [text("A\tB")] });
    for block in [cell, shape] {
        let (first, second) = (body(std::slice::from_ref(&block)).remove(0), header(&[block]).remove(0));
        check(&first, &[("A", 'l', LEFT), ("B", 'l', LEFT + 36.0)]);
        assert_eq!(first, second);
    }
}

#[test]
fn a_tab_after_a_hanging_start_leads_to_the_other_lines() {
    let mut note = text("1)\tA text that goes on for more than one line, because there's always something to say");
    note["indent"] = json!({ "start": 30, "firstLine": -30 });
    let lines = body(&[note]);
    check(&lines[0], &[("1)", 'l', LEFT), (&lines[0][1].0, 'l', LEFT + 30.0)]);
    check(&lines[1], &[(&lines[1][0].0, 'l', LEFT + 30.0)]);
}

#[test]
fn text_after_a_tab_goes_on_in_the_next_line() {
    let lines = body(&[text("Some words that fill up most of the line, and then\tmore words\tin the next one")]);
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines.iter().flatten().all(|(_, _, right)| *right <= RIGHT), "{lines:?}");
    // Its tabs count from the start of the line, too.
    let (text, left, _) = lines[1].last().unwrap();
    assert!(text.ends_with("next one") && ((left - LEFT) % 36.0).abs() < 0.06, "{lines:?}");
}

#[test]
fn only_lines_without_tabs_are_aligned() {
    let sample = "Name\tand something that goes on until this line has come to its end\nNext";
    for align in ["center", "end", "justify"] {
        let mut paragraph = text(sample);
        paragraph["align"] = json!(align);
        let lines = body(&[paragraph]);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert!(lines[0].last().unwrap().2 < RIGHT - 1.0, "not as wide as the column: {lines:?}");
        check(&lines[0], &[("Name", 'l', LEFT), (&lines[0][1].0, 'l', LEFT + 36.0)]);
        let (kind, place) = [('c', MIDDLE), ('r', RIGHT), ('l', LEFT)]
            [["center", "end", "justify"].iter().position(|a| *a == align).unwrap()];
        for line in &lines[1..] {
            check(line, &[(&line[0].0, kind, place)]);
        }
    }
    // A line without tabs in the middle of a justified paragraph is as wide as the others.
    let mut paragraph = text(&format!("A\tB{}", " and more words".repeat(12)));
    paragraph["align"] = json!("justify");
    let lines = body(&[paragraph]);
    assert!(lines.len() >= 3, "{lines:?}");
    assert!((lines[1][0].2 - RIGHT).abs() < 0.06 && (lines[1][0].1 - LEFT).abs() < 0.06, "{lines:?}");
}

#[test]
fn tabs_follow_the_direction_of_the_text() {
    // From right to left, everything is the other way around.
    let line = header(&[text("شركة\tعنوان\tصفحة 12")]).remove(0);
    check(&line, &[("صفحة 12", 'l', LEFT), ("عنوان", 'c', MIDDLE), ("شركة", 'r', RIGHT)]);
    let line = body(&[text("شركة\tعنوان\tصفحة")]).remove(0);
    check(&line, &[("صفحة", 'r', RIGHT - 72.0), ("عنوان", 'r', RIGHT - 36.0), ("شركة", 'r', RIGHT)]);
    // Words from another language stay in the part they belong to.
    let line = header(&[text("شركة\tAcme\tInvoice 12")]).remove(0);
    check(&line, &[("Invoice 12", 'l', LEFT), ("Acme", 'c', MIDDLE), ("شركة", 'r', RIGHT)]);
    let line = header(&[text("Acme\tشركة\tعنوان")]).remove(0);
    check(&line, &[("Acme", 'l', LEFT), ("شركة", 'c', MIDDLE), ("عنوان", 'r', RIGHT)]);
    let line = body(&[text("Acme\tشركة\tعنوان")]).remove(0);
    check(&line, &[("Acme", 'l', LEFT), ("شركة", 'l', LEFT + 36.0), ("عنوان", 'l', LEFT + 72.0)]);
}

#[test]
fn numbers_of_pages_do_not_move_what_is_beside_them() {
    let mut footer = text("Acme\tTitle\t");
    footer["content"].as_array_mut().unwrap().extend([
        json!({ "field": "page-number" }),
        json!({ "text": " / " }),
        json!({ "field": "page-count" }),
    ]);
    let body = vec![json!({ "type": "page-break" }); 10];
    let all = pages(json!({ "version": 6, "page": paper(), "header": [footer], "body": body }));
    assert_eq!(all.pages.len(), 11);
    for (number, page) in all.pages.iter().enumerate() {
        let line = lines_of(&page.furniture, Story::Header).remove(0);
        check(&line, &[("Acme", 'l', LEFT), ("Title", 'c', MIDDLE), (&format!("{} / 11", number + 1), 'r', RIGHT)]);
    }
}

#[test]
fn older_templates_and_values_have_spaces_for_tabs() {
    let of = |version: u8| {
        let block = json!({ "type": "paragraph", "content": [{ "text": "A\tB " }, { "variable": "name" }] });
        let inputs = json!([{ "name": "name", "type": "text" }]);
        let template =
            json!({ "version": version, "page": paper(), "inputs": inputs, "body": [block], "header": [block] });
        let all = super::tests::pages_with_data(template, json!({ "name": "one\ttwo" }));
        let places = [(&all.pages[0].furniture, Story::Header), (&all.pages[0].body, Story::Body)];
        places.map(|(page, story)| lines_of(page, story).remove(0))
    };
    for line in of(5) {
        check(&line, &[("A B one two", 'l', LEFT)]);
    }
    let [header, body] = of(6);
    check(&header, &[("A", 'l', LEFT), ("B one two", 'c', MIDDLE)]);
    check(&body, &[("A", 'l', LEFT), ("B one two", 'l', LEFT + 36.0)]);
}

#[test]
fn the_cursor_crosses_a_tab_in_one_step() {
    let all = page_of(&[text("Acme\tTitle")], &[]);
    let block = &all.pages[0].furniture.text[0].block;
    // The editor counts a tab as the one letter that it is in the text.
    assert_eq!(block.length(), "Acme\tTitle".len());
    let [before, after] = [4, 5].map(|position| Cursor { byte: block.byte_at(position), trailing: position == 4 });
    let line = lines_of(&all.pages[0].furniture, Story::Header).remove(0);
    let is_at = |cursor: Cursor, x: f32| assert!((block.caret(cursor).x + LEFT - x).abs() < 0.06, "{cursor:?}");
    is_at(before, line[0].2);
    is_at(after, line[1].1);
    let next = block.step(before, true).unwrap();
    is_at(next, line[1].1);
    assert_eq!(block.position_at(next.byte, None), (5, false));
    is_at(block.step(after, false).unwrap(), line[0].2);
    // From word to word, it's no word.
    let start = Cursor { byte: 0, trailing: false };
    assert_eq!(block.position_at(block.step_word(start, true).unwrap().byte, None).0, 5);
    assert_eq!(block.position_at(block.step_word(after, false).unwrap().byte, None).0, 0);
    // A click in the gap goes to the nearer end.
    let middle = (line[0].2 + line[1].1) / 2.0 - LEFT;
    assert_eq!(block.position_at(block.nearest(0, middle - 1.0).byte, None).0, 4);
    assert_eq!(block.position_at(block.nearest(0, middle + 1.0).byte, None).0, 5);
    assert_eq!((block.chip_at(0, middle), block.chip_at(0, 1.0)), (None, Some(0)));
    // It can be selected like a letter.
    let selected = block.selected(0, &(before.byte..after.byte), false);
    assert!(selected.len() == 1 && (selected[0].0 + LEFT - line[0].2).abs() < 0.06, "{selected:?}");
    assert!((selected[0].1 + LEFT - line[1].1).abs() < 0.06, "{selected:?}");
}

#[test]
fn lines_under_and_through_text_go_on_under_a_tab() {
    let mut line = text("Name:\t\tEnd\t");
    for (key, value) in [("underline", json!(true)), ("strike", json!(true)), ("highlight", json!("#FFFF00"))] {
        line["content"][0][key] = value;
    }
    let all = page_of(&[], &[line]);
    let placed = &all.pages[0].body.text[0];
    let glyphs = placed.block.glyphs(&fonts(), 0);
    // To the end of the last tab, although there's no text after it.
    let end = glyphs.clusters.last().map(|last| last.x + last.width).unwrap();
    assert!((end - 108.0).abs() < 0.06, "{end}");
    let marks = [glyphs.decorations(&glyphs.clusters), glyphs.highlights()].concat();
    assert_eq!(marks.len(), 3, "one of each");
    assert!(marks.iter().all(|mark| mark.rect.x == 0.0 && (mark.rect.width - end).abs() < 0.06));
}

#[test]
fn a_tab_stands_next_to_images_on_the_line() {
    let bar = json!({ "barcode": { "kind": "qr", "content": "x", "width": 20, "height": 20 } });
    let mut line = text("Acme\t");
    line["content"].as_array_mut().unwrap().extend([bar, json!({ "text": "\tPage 1" })]);
    let all = page_of(&[line], &[]);
    let placed = &all.pages[0].furniture.text[0];
    let glyphs = placed.block.glyphs(&fonts(), 0);
    let picture = glyphs.clusters.iter().find(|cluster| cluster.is_picture).unwrap();
    assert!(matches!(placed.block.picture(picture.brush).unwrap().kind, PictureKind::Barcode { .. }));
    assert!((placed.x + picture.x + picture.width / 2.0 - MIDDLE).abs() < 0.06);
    let last = glyphs.clusters.last().unwrap();
    assert!((placed.x + last.x + last.width - RIGHT).abs() < 0.06);
}
