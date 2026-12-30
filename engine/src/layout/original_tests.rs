//! Pages of existing PDFs, as the reader describes them.

use super::page::{Page, PagePieces, PlacedPiece};
use super::tests::{pages, pages_with_data};
use serde_json::{Value, json};

const LINE: f32 = 12.0;

/// Describes a page and hands out the numbers of its pieces.
#[derive(Default)]
struct Sheet {
    pieces: u32,
    frames: Vec<Value>,
    shapes: Vec<Value>,
}

impl Sheet {
    fn piece(&mut self) -> u32 {
        self.pieces += 1;
        self.pieces - 1
    }

    /// A paragraph whose lines start at `x`, counted from its frame. The heights count from the top of the page.
    fn paragraph(&mut self, x: f32, y: f32, lines: &[&str]) -> Value {
        let mut from = 0;
        let mut original = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let to = from + line.len() + usize::from(i + 1 < lines.len());
            let y = y + LINE * (i as f32 + 0.8);
            let piece = self.piece();
            original
                .push(json!({ "from": from, "to": to, "x": x, "y": y, "width": 5 * line.len(), "pieces": [piece] }));
            from = to;
        }
        json!({
            "type": "paragraph",
            "style": "pdf",
            "lineHeight": LINE,
            "indent": { "start": x },
            "content": [{ "text": lines.join(" "), "size": 10 }],
            "original": { "y": y, "height": LINE * lines.len() as f32, "lines": original }
        })
    }

    fn frame(&mut self, [x, y, width, height]: [f32; 4], content: Vec<Value>) -> &mut Value {
        self.frames.push(json!({ "x": x, "y": y, "width": width, "height": height, "content": content }));
        self.frames.last_mut().unwrap()
    }

    /// A frame with one paragraph.
    fn text(&mut self, x: f32, y: f32, width: f32, lines: &[&str]) -> &mut Value {
        let paragraph = self.paragraph(0.0, y, lines);
        self.frame([x, y, width, LINE * lines.len() as f32], vec![paragraph])
    }

    fn shape(&mut self, [x, y, width, height]: [f32; 4]) -> &mut Value {
        let piece = self.piece();
        self.shapes.push(json!({ "pieces": [piece], "x": x, "y": y, "width": width, "height": height }));
        self.shapes.last_mut().unwrap()
    }

    fn page(&self) -> Value {
        json!({
            "type": "pdf-page", "source": "pdf/1.pdf", "page": 0, "width": 300, "height": 400, "top": 40, "bottom": 360,
            "shapes": self.shapes, "frames": self.frames
        })
    }

    fn lay_out(&self) -> Vec<Page> {
        lay_out(self.page())
    }
}

fn lay_out(page: Value) -> Vec<Page> {
    pages(with_style(json!({ "body": [page] }))).pages.into_iter().map(|sheet| sheet.body).collect()
}

/// Adds the style that text from PDFs has.
fn with_style(mut template: Value) -> Value {
    let style = |name: &str, space: f32| json!({ "name": name, "font": "Carlito", "size": 10, "color": "#000000", "lineSpacing": 1, "spaceAfter": space });
    template["styles"] = json!({ "normal": style("Normal", 8.0), "pdf": style("Text from a PDF", 0.0) });
    template
}

fn pieces(page: &Page) -> Vec<PlacedPiece> {
    let PagePieces { mut behind, mut in_front } = page.pieces().unwrap();
    behind.append(&mut in_front);
    behind
}

/// How far each piece of a page has moved, at its upper and lower end.
fn moves(page: &Page) -> Vec<(u32, f32, f32)> {
    pieces(page).iter().map(|piece| (piece.piece, piece.above, piece.below)).collect()
}

/// The text that has to be drawn, line by line.
fn drawn(page: &Page) -> Vec<String> {
    let lines = page.text.iter().flat_map(|placed| {
        placed.new_lines().flatten().map(|line| {
            let line = placed.block.layout.get(line).unwrap();
            placed.block.text[line.text_range()].trim().to_string()
        })
    });
    lines.collect()
}

/// Puts text in the place of a paragraph's text from a position on, as the editor does.
fn replace(paragraph: &mut Value, from: usize, new: &str) {
    let text = paragraph["content"][0]["text"].as_str().unwrap();
    paragraph["content"][0]["text"] = json!(format!("{}{new}", &text[..from]));
    let lines = paragraph["original"]["lines"].as_array_mut().unwrap();
    lines.retain(|line| line["to"].as_u64().unwrap() as usize <= from);
}

#[test]
fn an_unchanged_page_stays_as_it_is() {
    let mut sheet = Sheet::default();
    sheet.shape([30.0, 30.0, 240.0, 80.0]);
    sheet.text(40.0, 40.0, 200.0, &["One line of text", "and another one"]);
    sheet.text(40.0, 80.0, 100.0, &["Left"]);
    sheet.text(160.0, 80.0, 100.0, &["Right"]);
    sheet.shape([40.0, 120.0, 200.0, 0.5]);
    sheet.shape([150.0, 130.0, 60.0, 60.0])["rigid"] = json!(true);
    // Below the usual end of the page, and partly outside of the page.
    sheet.text(40.0, 380.0, 100.0, &["Low", "Lower", "Lowest"]);
    let pages = sheet.lay_out();
    assert_eq!(pages.len(), 1);
    assert_eq!(moves(&pages[0]), (0..sheet.pieces).map(|piece| (piece, 0.0, 0.0)).collect::<Vec<_>>());
    assert_eq!(drawn(&pages[0]), Vec::<String>::new());
}

#[test]
fn more_text_moves_what_is_below() {
    let mut sheet = Sheet::default();
    sheet.shape([30.0, 30.0, 240.0, 80.0]); // 0: a box around the first two texts
    sheet.text(40.0, 40.0, 110.0, &["One line of text", "and another one"]); // 1 and 2
    sheet.text(40.0, 80.0, 100.0, &["Left"]); // 3
    sheet.text(160.0, 80.0, 100.0, &["Right"]); // 4
    sheet.shape([40.0, 120.0, 200.0, 0.5]); // 5
    sheet.shape([150.0, 130.0, 60.0, 60.0])["rigid"] = json!(true); // 6
    // The change is in the second line, so the first one stays.
    replace(&mut sheet.frames[0]["content"][0], 21, "three\nfour\nfive");
    let pages = sheet.lay_out();
    assert_eq!(pages.len(), 1);
    let expected = [
        (0, 0.0, 24.0), // becomes longer
        (1, 0.0, 0.0),
        (3, 24.0, 24.0),
        (4, 0.0, 0.0), // nothing above it has changed
        (5, 24.0, 24.0),
        (6, 24.0, 24.0),
    ];
    assert_eq!(moves(&pages[0]), expected);
    assert_eq!(drawn(&pages[0]), ["and three", "four", "five"]);
    // Less text moves what is below up, but the box still has to reach around the text on the right.
    replace(&mut sheet.frames[0]["content"][0], 8, "");
    let pages = sheet.lay_out();
    let up = [(0, 0.0, 0.0), (3, -12.0, -12.0), (4, 0.0, 0.0), (5, 0.0, 0.0), (6, 0.0, 0.0)];
    assert_eq!(moves(&pages[0]), up);
    assert_eq!(drawn(&pages[0]), ["One line"]);
}

#[test]
fn new_lines_do_not_start_with_spaces() {
    let mut sheet = Sheet::default();
    let frame = sheet.text(40.0, 40.0, 100.0, &["One line of text", "and another one"]);
    let paragraph = &mut frame["content"][0];
    paragraph["content"][0]["text"] = json!("One line of text  More text, and another one");
    paragraph["original"]["lines"][1]["from"] = json!(29);
    paragraph["original"]["lines"][1]["to"] = json!(44);
    let [page] = &sheet.lay_out()[..] else { panic!() };
    let block = &page.text[0].block;
    let lines: Vec<_> = block.layout.lines().map(|line| &block.text[line.text_range()]).collect();
    assert_eq!(lines, ["One line of text  ", "More text, and another ", "one"]);
    assert_eq!(moves(page), [(0, 0.0, 0.0)]);
}

#[test]
fn a_table_goes_on_on_the_next_page() {
    let mut sheet = Sheet::default();
    sheet.text(40.0, 40.0, 200.0, &["Invoice"]); // 0
    let table = |sheet: &mut Sheet| {
        let mut row = |y: f32, texts: [&str; 2]| {
            let cell = |sheet: &mut Sheet, x: f32, text: &str| {
                let mut paragraph = sheet.paragraph(x, y + 3.0, &[text]);
                paragraph["spaceBefore"] = json!(3);
                paragraph["spaceAfter"] = json!(3);
                json!({ "content": [paragraph] })
            };
            let cells = [cell(sheet, 2.0, texts[0]), cell(sheet, 5.0, texts[1])];
            let line = sheet.piece();
            json!({ "height": 18, "cells": cells, "original": { "y": y, "height": 18, "shapes": [line] } })
        };
        let rows = [row(100.0, ["Item", "Price"]), row(118.0, ["Tea", "2.10"])];
        let frame = sheet.piece();
        json!({
            "type": "table", "columns": [100, 50], "headerRows": 1, "cellPadding": { "x": 0, "y": 0 }, "rows": rows,
            "original": { "y": 100, "height": 36, "spans": [{ "y": 100, "height": 36, "shapes": [frame] }] }
        })
    };
    let mut table = table(&mut sheet); // 1 and 2, 4 and 5 are the texts, 3 and 6 the lines, 7 the frame
    let row = &mut table["rows"][1];
    row["repeat"] = json!("items");
    row["alternate"] = json!({ "y": 118, "height": 18, "shapes": [6], "pictures": [] });
    for (cell, name) in [(0, "items.name"), (1, "items.price")] {
        let paragraph = &mut row["cells"][cell]["content"][0];
        paragraph["content"] = json!([{ "variable": name, "size": 10 }]);
        paragraph["original"]["lines"] = json!([]);
    }
    sheet.frame([40.0, 100.0, 150.0, 36.0], vec![table]);
    sheet.text(40.0, 150.0, 100.0, &["Total"]); // 8
    sheet.shape([40.0, 370.0, 200.0, 0.5])["repeat"] = json!(true); // 9
    let footer = sheet.text(40.0, 375.0, 200.0, &["Page 1"]); // 10
    footer["repeat"] = json!(true);
    footer["content"][0]["content"] = json!([{ "text": "Page ", "size": 10 }, { "field": "page-number", "size": 10 }]);
    footer["content"][0]["original"]["lines"] = json!([]);
    let inputs = json!([{ "name": "items", "type": "list", "fields": [{ "name": "name", "type": "text" }, { "name": "price", "type": "text" }] }]);
    let template = with_style(json!({ "inputs": inputs, "body": [sheet.page()] }));
    let items = |count: usize| {
        let items: Vec<Value> = (0..count).map(|i| json!({ "name": format!("Tea {i}"), "price": "2.10" })).collect();
        let pages = pages_with_data(template.clone(), json!({ "items": items }));
        pages.pages.into_iter().map(|sheet| sheet.body).collect::<Vec<Page>>()
    };

    // As many rows as in the PDF: nothing moves.
    let pages = items(1);
    assert_eq!(pages.len(), 1);
    assert!(pieces(&pages[0]).iter().all(|piece| piece.above == 0.0 && piece.below == 0.0));
    assert_eq!(drawn(&pages[0]), ["Tea 0", "2.10", "Page 1"]);

    let pages = items(20);
    assert_eq!(pages.len(), 2);
    let heights = |page: &Page| page.rows.iter().map(|row| (row.top, row.bottom)).collect::<Vec<_>>();
    // 14 rows have room on the first page: from 118 to 370, but the page ends at 360.
    assert_eq!(heights(&pages[0]).len(), 1 + 13 + 1);
    assert_eq!(heights(&pages[0]).last(), Some(&(100.0, 100.0 + 14.0 * 18.0)));
    // The heading comes again, then the other 7 rows.
    assert_eq!(heights(&pages[1]).len(), 1 + 7 + 1);
    assert_eq!(heights(&pages[1]).last(), Some(&(40.0, 40.0 + 8.0 * 18.0)));
    let heading = |page: &Page| pieces(page).iter().find(|piece| piece.piece == 1).copied().unwrap();
    assert_eq!(heading(&pages[0]).above, 0.0);
    assert_eq!(heading(&pages[1]).above, -60.0);
    // The line under the total stays 14 below the table, and the footer where it is.
    let total = pieces(&pages[1]).into_iter().find(|piece| piece.piece == 8).unwrap();
    assert_eq!(total.above, 40.0 + 8.0 * 18.0 + 14.0 - 150.0);
    for (number, page) in pages.iter().enumerate() {
        assert!(pieces(page).contains(&PlacedPiece { piece: 9, split: 0.0, above: 0.0, below: 0.0 }));
        assert_eq!(drawn(page).last(), Some(&format!("Page {}", number + 1)));
    }
}

#[test]
fn lines_over_several_rows_become_longer_with_these() {
    // Rows of 20 points with a text in each. Pieces 0 to 4 are the texts, 5 a line beside rows 1 and 2, 6 a picture there,
    // and 7 a line beside all of them.
    let mut sheet = Sheet::default();
    let mut rows = Vec::new();
    for row in 0..5 {
        let y = 100.0 + 20.0 * row as f32;
        let mut paragraph = sheet.paragraph(2.0, y + 4.0, &["Text"]);
        paragraph["spaceBefore"] = json!(4);
        paragraph["spaceAfter"] = json!(4);
        rows.push(json!({ "cells": [{ "content": [paragraph] }], "original": { "y": y, "height": 20 } }));
    }
    let spans = [
        json!({ "y": 120, "height": 40, "shapes": [sheet.piece()], "pictures": [sheet.piece()] }),
        json!({ "y": 100, "height": 100, "shapes": [sheet.piece()] }),
    ];
    let original = json!({ "y": 100, "height": 100, "spans": spans });
    let table = json!({ "type": "table", "columns": [1], "cellPadding": { "x": 0, "y": 0 }, "rows": rows, "original": original });
    sheet.frame([40.0, 100.0, 100.0, 100.0], vec![table]);
    let lines = |change: &dyn Fn(&mut Vec<Value>)| {
        let mut page = sheet.page();
        change(page["frames"][0]["content"][0]["rows"].as_array_mut().unwrap());
        let pages = lay_out(page);
        let lines = |page| moves(page).into_iter().filter(|(piece, ..)| *piece > 4).collect::<Vec<_>>();
        pages.iter().map(lines).collect::<Vec<_>>()
    };
    let longer = |row: usize, count: usize| {
        move |rows: &mut Vec<Value>| replace(&mut rows[row]["cells"][0]["content"][0], 4, &"\nmore".repeat(count))
    };
    let all = |above: f32, below: f32| vec![vec![(5, above, below), (6, above, above), (7, 0.0, below.max(24.0))]];
    assert_eq!(lines(&|_| {}), [[(5, 0.0, 0.0), (6, 0.0, 0.0), (7, 0.0, 0.0)]]);
    assert_eq!(lines(&longer(0, 2)), all(24.0, 24.0));
    assert_eq!(lines(&longer(1, 2)), all(0.0, 24.0));
    assert_eq!(lines(&longer(2, 2)), all(0.0, 24.0));
    assert_eq!(lines(&longer(3, 2)), all(0.0, 0.0));

    // A new row between two others is like them, and one at the end only belongs to what is beside all rows.
    let empty = json!({ "height": 30, "cells": [{}] });
    assert_eq!(lines(&|rows| rows.insert(2, empty.clone())), [[(5, 0.0, 30.0), (6, 0.0, 0.0), (7, 0.0, 30.0)]]);
    assert_eq!(lines(&|rows| rows.push(empty.clone())), [[(5, 0.0, 0.0), (6, 0.0, 0.0), (7, 0.0, 30.0)]]);
    // Without the rows, there's no line beside them.
    let without = |rows: &mut Vec<Value>| drop(rows.drain(1..3));
    assert_eq!(lines(&without), [[(7, 0.0, -40.0)]]);

    // A text that is longer than a page goes on on the next one, which starts at 40, and so do the lines beside it. The
    // picture is only there once.
    let pages = lines(&longer(2, 30));
    assert_eq!(pages.len(), 2);
    let (first, second) = (&pages[0], &pages[1]);
    assert_eq!((first[0].0, first[0].1, first[1], first[2].0), (5, 0.0, (6, 0.0, 0.0), 7));
    assert_eq!(first[0].2 + 160.0, first[2].2 + 200.0);
    assert_eq!((second[0].0, second[0].1, second[1].0, second[1].1), (5, 40.0 - 120.0, 7, 40.0 - 100.0));
    assert_eq!(second[1].2 + 200.0, second[0].2 + 160.0 + 40.0);
}

/// A letterhead that is on every page: a logo, an address and next to it a page number. Below it is some text.
fn letter() -> Sheet {
    let mut sheet = Sheet::default();
    sheet.shape([200.0, 20.0, 60.0, 30.0])["rigid"] = json!(true); // 0
    sheet.text(40.0, 50.0, 100.0, &["Somebody", "Somewhere"]); // 1 and 2
    sheet.text(200.0, 62.0, 80.0, &["Page 1 of 1"]); // 3
    let number = &mut sheet.frames[1]["content"][0];
    number["content"] = json!([
        { "text": "Page ", "size": 10 }, { "field": "page-number", "size": 10 },
        { "text": " of ", "size": 10 }, { "field": "page-count", "size": 10 }
    ]);
    number["original"]["lines"][0]["numbers"] = json!([1, 1]);
    sheet.shape([40.0, 80.0, 220.0, 0.5]); // 4
    for repeated in sheet.frames.iter_mut().chain(&mut sheet.shapes) {
        repeated["repeat"] = json!(true);
    }
    sheet.text(40.0, 100.0, 220.0, &["First"]); // 5
    sheet
}

fn lay_out_letter(sheet: &Sheet) -> Vec<Page> {
    let mut page = sheet.page();
    page["top"] = json!(100);
    lay_out(page)
}

#[test]
fn a_header_is_on_every_page() {
    let mut sheet = letter();
    let pages = lay_out_letter(&sheet);
    assert_eq!(pages.len(), 1);
    assert_eq!(moves(&pages[0]), [0, 1, 2, 3, 4, 5].map(|piece| (piece, 0.0, 0.0)));
    assert_eq!(drawn(&pages[0]), Vec::<String>::new());

    // The first page has room for 22 lines.
    let lines: String = (0..30).map(|line| format!("\nLine {line}")).collect();
    replace(&mut sheet.frames[2]["content"][0], 5, &lines);
    let pages = lay_out_letter(&sheet);
    assert_eq!(pages.len(), 2);
    assert_eq!(moves(&pages[0]), [0, 1, 2, 4, 5].map(|piece| (piece, 0.0, 0.0)));
    assert_eq!(moves(&pages[1]), [0, 1, 2, 4].map(|piece| (piece, 0.0, 0.0)));
    // The number of pages is another one now, so both lines are written again.
    assert_eq!(drawn(&pages[0]).last().unwrap(), "Page 1 of 2");
    assert_eq!(drawn(&pages[1]).last().unwrap(), "Page 2 of 2");
    let text = pages[1].text.iter().find(|placed| placed.index == 2).unwrap();
    assert_eq!(text.top() + text.block.lines[text.from].top, 100.0);

    // A longer address moves the line and the text down, on both pages.
    replace(&mut sheet.frames[0]["content"][0], 18, "\nFar\nAway");
    let pages = lay_out_letter(&sheet);
    assert_eq!(pages.len(), 2);
    for page in &pages {
        let line = pieces(page).into_iter().find(|piece| piece.piece == 4).unwrap();
        assert_eq!((line.above, line.below), (24.0, 24.0));
        assert_eq!(moves(page)[..3], [(0, 0.0, 0.0), (1, 0.0, 0.0), (2, 0.0, 0.0)]);
        assert!(drawn(page).contains(&"Away".to_owned()));
    }
    let text = pages[1].text.iter().find(|placed| placed.index == 2).unwrap();
    assert_eq!(text.top() + text.block.lines[text.from].top, 124.0);
}

#[test]
fn a_header_that_is_too_long_is_not_repeated() {
    let mut sheet = letter();
    let lines: String = (0..20).map(|line| format!("\nLine {line}")).collect();
    replace(&mut sheet.frames[0]["content"][0], 18, &lines);
    replace(&mut sheet.frames[2]["content"][0], 5, "\nSecond\nThird");
    let pages = lay_out_letter(&sheet);
    assert_eq!(pages.len(), 2);
    assert_eq!(moves(&pages[0]), [(0, 0.0, 0.0), (1, 0.0, 0.0), (2, 0.0, 0.0), (4, 240.0, 240.0)]);
    assert_eq!(drawn(&pages[0]).last().unwrap(), "Page 1 of 2");
    // The next page starts where the header did.
    assert_eq!(moves(&pages[1]), [(5, -80.0, -80.0)]);
    assert_eq!(drawn(&pages[1]), ["Second", "Third"]);

    // It can also be longer than the page.
    replace(&mut sheet.frames[0]["content"][0], 18, &lines.repeat(2));
    let pages = lay_out_letter(&sheet);
    assert_eq!(pages.len(), 2);
    assert_eq!(moves(&pages[0]), [(0, 0.0, 0.0), (1, 0.0, 0.0), (2, 0.0, 0.0)]);
    assert_eq!(moves(&pages[1]).iter().map(|(piece, ..)| *piece).collect::<Vec<_>>(), [4, 5]);
    assert_eq!(drawn(&pages[1]).iter().filter(|line| line.starts_with("Page")).count(), 0);
}

#[test]
fn page_numbers_move_nothing() {
    // There's only room for them in one line as they are in the PDF.
    let mut sheet = letter();
    sheet.frames[1]["width"] = json!(30);
    sheet.frames[1]["content"][0]["original"]["lines"][0]["numbers"] = json!([1, 2]);
    let pages = lay_out_letter(&sheet);
    assert_eq!(moves(&pages[0]), [0, 1, 2, 4, 5].map(|piece| (piece, 0.0, 0.0)));
    assert_eq!(drawn(&pages[0]), ["Page 1", "of 1"]);
}

#[test]
fn page_numbers_of_existing_pages_follow_the_document() {
    let mut sheet = letter();
    sheet.frames[1]["content"][0]["original"]["lines"][0]["numbers"] = json!([1, 1]);
    let drawn_with = |numbers: Value| {
        let document = with_style(json!({ "body": [sheet.page()], "pageNumbers": numbers }));
        drawn(&pages(document).pages[0].body)
    };
    assert_eq!(drawn_with(json!({})), Vec::<String>::new(), "as it is in the PDF");
    assert_eq!(drawn_with(json!({ "format": "i" })), ["Page i of 1"]);
    assert_eq!(drawn_with(json!({ "start": 7 })), ["Page 7 of 1"]);
}

/// A page with two columns and a page number in its footer, below a line.
fn page_with_footer() -> Sheet {
    let mut sheet = Sheet::default();
    sheet.shape([40.0, 330.0, 220.0, 0.5]); // 0
    sheet.text(40.0, 335.0, 100.0, &["Somebody", "Somewhere"]); // 1 and 2
    sheet.text(160.0, 335.0, 100.0, &["Bank"]); // 3
    sheet.text(40.0, 362.0, 100.0, &["Page 1"]); // 4
    let number = &mut sheet.frames[2]["content"][0];
    number["content"] = json!([{ "text": "Page ", "size": 10 }, { "field": "page-number", "size": 10 }]);
    number["original"]["lines"][0]["numbers"] = json!([1, 1]);
    for repeated in sheet.frames.iter_mut().chain(&mut sheet.shapes) {
        repeated["repeat"] = json!(true);
    }
    sheet.text(40.0, 40.0, 220.0, &["First"]); // 5
    sheet
}

fn lay_out_with_footer(sheet: &Sheet) -> Vec<Page> {
    let mut page = sheet.page();
    page["bottom"] = json!(325);
    lay_out(page)
}

fn many_lines(count: usize) -> String {
    (0..count).map(|line| format!("\nLine {line}")).collect()
}

/// Where the text of a paragraph starts and ends on a page.
fn reach(page: &Page, paragraph: usize) -> (f32, f32) {
    let text = page.text.iter().find(|placed| placed.index == paragraph).unwrap();
    (text.extent(text.from).0, text.extent(text.to - 1).1)
}

#[test]
fn a_footer_that_becomes_longer_moves_up() {
    let mut sheet = page_with_footer();
    let still = [0, 1, 2, 3, 4, 5].map(|piece| (piece, 0.0, 0.0));
    assert_eq!(moves(&lay_out_with_footer(&sheet)[0]), still);

    // There's enough room below the second column.
    replace(&mut sheet.frames[1]["content"][0], 4, "\nAccount");
    let pages = lay_out_with_footer(&sheet);
    assert_eq!(moves(&pages[0]), still);
    assert_eq!(drawn(&pages[0]), ["Account"]);

    // In the first one, the page number would come too close to the end of the page.
    replace(&mut sheet.frames[0]["content"][0], 18, "\nFar away");
    let up = [0, 1, 2, 3].map(|piece| (piece, -10.0, -10.0));
    let pages = lay_out_with_footer(&sheet);
    assert_eq!(moves(&pages[0]), [&up[..], &[(4, 2.0, 2.0), (5, 0.0, 0.0)]].concat());

    // It's the same on every page, and leaves less room for the text.
    replace(&mut sheet.frames[3]["content"][0], 5, &many_lines(30));
    let pages = lay_out_with_footer(&sheet);
    assert_eq!(pages.len(), 2);
    assert_eq!(moves(&pages[0])[4], (4, 2.0, 2.0));
    assert_eq!(drawn(&pages[1]).last().unwrap(), "Page 2");
    for (index, page) in pages.iter().enumerate() {
        assert_eq!(moves(page)[..4], up);
        let (start, end) = reach(page, 3);
        assert!(start == 40.0 && end <= 315.0 && (index > 0 || end > 303.0), "{start} {end}");
        assert!(page.text.iter().filter(|placed| placed.index < 3).all(|placed| placed.repeated == (index > 0)));
    }
}

#[test]
fn a_footer_makes_room_for_itself() {
    let mut sheet = page_with_footer();
    sheet.shape([40.0, 290.0, 50.0, 30.0])["rigid"] = json!(true); // 6: a picture just above the footer
    sheet.shape([30.0, 30.0, 240.0, 280.0]); // 7: a box around the text
    replace(&mut sheet.frames[0]["content"][0], 18, "\nFar\naway");
    let pages = lay_out_with_footer(&sheet);
    assert_eq!(pages.len(), 2);
    let rise = -22.0;
    assert_eq!(moves(&pages[0])[..2], [(0, rise, rise), (1, rise, rise)]);
    // The box ends where the text of the page does.
    assert_eq!(moves(&pages[0])[5..], [(5, 0.0, 0.0), (7, 0.0, -7.0)]);
    let picture = pieces(&pages[1]).into_iter().find(|piece| piece.piece == 6).unwrap();
    assert_eq!(picture.above, 40.0 - 290.0);
}

#[test]
fn a_footer_that_is_too_long_is_not_repeated() {
    let mut sheet = page_with_footer();
    replace(&mut sheet.frames[0]["content"][0], 18, &many_lines(40));
    let pages = lay_out_with_footer(&sheet);
    assert_eq!(pages.len(), 3);
    assert_eq!(moves(&pages[0]), [0, 1, 2, 3, 5].map(|piece| (piece, 0.0, 0.0)));
    assert!(reach(&pages[0], 0).1 <= 375.0);
    // Everything else follows on the next pages, and at the end the page number.
    assert_eq!((moves(&pages[1]), reach(&pages[1], 0).0), (Vec::new(), 40.0));
    assert_eq!(drawn(&pages[2]).last().unwrap(), "Page 3");
    let count = pages.iter().flat_map(drawn).filter(|line| line.starts_with("Line")).count();
    assert_eq!(count, 40);
    // None of it is a copy, so people can go there, and screen readers read it.
    assert!(pages.iter().flat_map(|page| &page.text).all(|placed| !placed.repeated));
}

#[test]
fn a_page_can_be_a_little_longer_than_usual() {
    let mut sheet = Sheet::default();
    sheet.text(40.0, 40.0, 200.0, &["Start"]); // 0
    sheet.text(40.0, 340.0, 200.0, &["End"]); // 1
    // The page usually ends at 360, and this text now ends at 364.
    replace(&mut sheet.frames[0]["content"][0], 5, "\nmore");
    let pages = sheet.lay_out();
    assert_eq!(pages.len(), 1);
    assert_eq!(moves(&pages[0]), [(0, 0.0, 0.0), (1, 12.0, 12.0)]);
    // With another line it's too long.
    replace(&mut sheet.frames[0]["content"][0], 5, "\nmore\nand more");
    assert_eq!(sheet.lay_out().len(), 2);
    // A footer needs its room.
    sheet.text(40.0, 370.0, 200.0, &["Footer"])["repeat"] = json!(true);
    replace(&mut sheet.frames[0]["content"][0], 5, "\nmore");
    assert_eq!(sheet.lay_out().len(), 2);
}

#[test]
fn small_groups_go_to_the_next_page_together() {
    let mut sheet = Sheet::default();
    sheet.text(40.0, 40.0, 200.0, &["Start"]); // 0
    sheet.shape([40.0, 300.0, 200.0, 50.0]); // 1: a box with two texts
    sheet.text(50.0, 305.0, 80.0, &["Total", "with tax"]); // 2 and 3
    sheet.text(150.0, 305.0, 80.0, &["12.50"]); // 4
    let start = &mut sheet.frames[0]["content"][0];
    replace(start, 5, "\none\ntwo\nthree");
    let pages = sheet.lay_out();
    assert_eq!(pages.len(), 2);
    assert_eq!(moves(&pages[0]), [(0, 0.0, 0.0)]);
    assert_eq!(moves(&pages[1]), [1, 2, 3, 4].map(|piece| (piece, -260.0, -260.0)));
}

#[test]
fn what_stands_next_to_a_text_moves_with_it() {
    let mut sheet = Sheet::default();
    let first = sheet.paragraph(0.0, 100.0, &["First answer"]); // 0
    let mut second = sheet.paragraph(0.0, 118.0, &["Second answer"]); // 1
    second["spaceBefore"] = json!(6);
    sheet.frame([60.0, 100.0, 150.0, 30.0], vec![first, second]);
    for y in [102.0, 120.0] {
        sheet.shape([45.0, y, 8.0, 8.0])["rigid"] = json!(true); // 2 and 3: boxes to tick
    }
    replace(&mut sheet.frames[0]["content"][0], 12, "\nwith more");
    let pages = sheet.lay_out();
    // The changed paragraph keeps its first line.
    assert_eq!(moves(&pages[0]), [(0, 0.0, 0.0), (1, 12.0, 12.0), (2, 0.0, 0.0), (3, 12.0, 12.0)]);
    assert_eq!(drawn(&pages[0]), ["with more"]);
}

#[test]
fn a_page_of_a_pdf_stands_between_others() {
    let mut sheet = Sheet::default();
    sheet.text(40.0, 40.0, 200.0, &["From the PDF"]);
    let whole = json!({ "type": "pdf-page", "source": "pdf/1.pdf", "page": 1, "width": 200, "height": 100 });
    let text = |text: &str| json!({ "type": "paragraph", "content": [{ "text": text }] });
    let body = json!([text("before"), sheet.page(), whole, text("after")]);
    let header = json!([text("header")]);
    let pages = pages(with_style(json!({ "body": body, "header": header }))).pages;
    let sources: Vec<Option<usize>> = pages.iter().map(|sheet| Some(sheet.body.pdf.as_ref()?.page.page)).collect();
    assert_eq!(sources, [None, Some(0), Some(1), None]);
    let headers: Vec<usize> = pages.iter().map(|sheet| sheet.furniture.text.len()).collect();
    assert_eq!(headers, [1, 0, 0, 1]);
    assert!(pages[2].body.pieces().is_none());
    let numbers: Vec<usize> = pages.iter().flat_map(|sheet| &sheet.body.text).map(|placed| placed.index).collect();
    assert_eq!(numbers, [0, 1, 2]);
}
