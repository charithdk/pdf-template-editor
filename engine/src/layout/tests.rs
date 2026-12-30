use super::furniture::Pair;
use super::page::{Page, PlacedText, Rect, Story};
use super::text::{Cluster, PageNumbers, Shaper, TextBlock};
use super::*;
use crate::content::{Filler, Values};
use crate::fonts::{Fonts, tests as test_fonts};
use crate::template::{Origin, Template, Wrap, tests::template};
use serde_json::{Value, json};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::rc::Rc;

#[path = "../../tests/common/random.rs"]
mod random;
use random::{Dice, heading, paragraph};

pub fn fonts() -> Fonts {
    let mut fonts = test_fonts::carlito();
    for name in ["Tajawal-Regular", "NotoSansDevanagari-Regular"] {
        fonts.add(test_fonts::file(name)).unwrap();
    }
    fonts
}

fn read(parts: Value) -> Template {
    Template::parse(&template(parts)).unwrap_or_else(|e| panic!("{e}"))
}

fn shaper<'a>(fonts: &'a mut Fonts, template: &'a Template, next_id: &'a Cell<u32>) -> Shaper<'a> {
    Shaper {
        fonts,
        fallback: &template.fallback_fonts,
        substitutes: &template.font_substitutes,
        numbering: template.page_numbers,
        next_id,
        max_height: template.page.text_height(),
        known: None,
    }
}

fn pages_with(fonts: &mut Fonts, template: &Template, data: &Value) -> Pages {
    let filler = Filler::new(template, Values::Data(data));
    let blocks = |story| filler.furniture(story, "");
    let (header, footer) = (blocks(&template.header), blocks(&template.footer));
    let [first, even] = [&template.first_page, &template.even_pages]
        .map(|pages| pages.as_ref().map(|pages| (blocks(&pages.header), blocks(&pages.footer))));
    let furniture = Furniture {
        page: &template.page,
        usual: Pair { header: &header, footer: &footer },
        first: first.as_ref().map(|(header, footer)| Pair { header, footer }),
        even: even.as_ref().map(|(header, footer)| Pair { header, footer }),
        numbering: template.page_numbers,
    };
    lay_out(&mut shaper(fonts, template, &Cell::default()), furniture, &filler.blocks(&template.body, ""))
}

pub fn pages_with_data(parts: Value, data: Value) -> Pages {
    pages_with(&mut fonts(), &read(parts), &data)
}

pub fn pages(parts: Value) -> Pages {
    pages_with_data(parts, json!({}))
}

/// A paragraph with this many lines.
fn lines(count: usize) -> Value {
    paragraph(&(1..=count).map(|i| format!("line {i}")).collect::<Vec<_>>().join("\n"))
}

/// The same without space below, which would make cells, boxes and headers higher.
fn tight(mut paragraph: Value) -> Value {
    paragraph["spaceAfter"] = json!(0);
    paragraph
}

fn row(texts: &[Value]) -> Value {
    json!({ "cells": texts.iter().map(|t| json!({ "content": [t] })).collect::<Vec<_>>() })
}

/// A page with room for exactly this many lines of the normal style.
fn page_of(lines: f32) -> Value {
    let line = shape_one(&read(json!({ "body": [paragraph("x")] }))).height();
    json!({ "width": 300, "height": 20.0 + lines * line, "margins": { "top": 10, "right": 10, "bottom": 10, "left": 10 }, "headerDistance": 0, "footerDistance": 0 })
}

fn shape(fonts: &mut Fonts, template: &Template, width: f32) -> Vec<Rc<TextBlock>> {
    let blocks = Filler::new(template, Values::Data(&json!({}))).blocks(&template.body, "");
    let next_id = Cell::default();
    let mut shaper = shaper(fonts, template, &next_id);
    let mut out = Vec::new();
    for block in &blocks {
        Shaped::new(&mut shaper, block, width, PageNumbers::NONE).each_text(&mut |b| out.push(b.clone()));
    }
    out
}

fn shape_one(template: &Template) -> Rc<TextBlock> {
    shape(&mut fonts(), template, 280.0).remove(0)
}

/// The text of each page, line by line. Copies of heading rows have a star, and numbers and bullets are in front.
fn outline(pages: &Pages) -> Vec<Vec<String>> {
    let line = |p: &PlacedText| {
        let range = |i| p.block.layout.get(i).map(|l| l.text_range()).unwrap_or(0..0);
        let text = &p.block.text[range(p.from).start..range(p.to - 1).end];
        let label = p.label.as_ref().map(|label| format!("{} ", label.block.text)).unwrap_or_default();
        format!("{}{label}{}", if p.repeated { "*" } else { "" }, text.trim().replace('\n', "/"))
    };
    pages.pages.iter().map(|page| page.body.text.iter().map(line).collect()).collect()
}

#[test]
fn an_empty_paragraph_is_as_high_as_one_with_text() {
    for style in ["normal", "heading1"] {
        let height = |text: &str| {
            shape_one(&read(
                json!({ "body": [{ "type": "paragraph", "style": style, "content": [{ "text": text }] }] }),
            ))
            .height()
        };
        assert_eq!(height(""), height("x"), "{style}");
        assert!((height("x\n") - 2.0 * height("x")).abs() < 0.001, "{style}");
    }
    let nothing = shape_one(&read(json!({ "body": [{ "type": "paragraph" }] })));
    assert_eq!((nothing.lines.len(), nothing.length()), (1, 0));
}

#[test]
fn signs_that_a_font_lacks_do_not_make_its_lines_higher() {
    let mut fonts = fonts();
    for name in ["TemplateSymbols-Regular", "TemplateSymbols-Bold"] {
        fonts.add(test_fonts::file(name)).unwrap();
    }
    let mut lines = |text: &str| {
        let content = json!([{ "text": text, "bold": true }]);
        let t = read(json!({
            "fallbackFonts": ["Template Symbols"], "body": [{ "type": "paragraph", "content": content }]
        }));
        let block = shape(&mut fonts, &t, 180.0).remove(0);
        let glyphs = block.glyphs(&fonts, 0);
        assert!(glyphs.glyphs.iter().all(|glyph| glyph.id != 0), "{text}");
        let faces: std::collections::BTreeSet<String> =
            glyphs.clusters.iter().map(|cluster| fonts.face(cluster.face).info.postscript_name.clone()).collect();
        (block.lines.iter().map(|line| [line.top, line.baseline, line.bottom]).collect::<Vec<_>>(), faces)
    };
    let (usual, _) = lines("Total 1,234.50 and so on, with a second line below it");
    let (with_signs, faces) = lines("Total ₺1,234.50 ☑ so on, with a second line below");
    assert_eq!((usual.len(), &usual), (2, &with_signs));
    // There's a bold sign for a currency, but none for a check mark.
    assert_eq!(
        faces.iter().map(String::as_str).collect::<Vec<_>>(),
        ["Carlito-Bold", "TemplateSymbols-Bold", "TemplateSymbols-Regular"]
    );
}

#[test]
fn text_can_be_read_until_its_font_is_there() {
    let mut fonts = Fonts::default();
    // The first one has signs, but no letters.
    for name in ["TemplateSymbols-Regular", "Carlito-Regular"] {
        fonts.add(test_fonts::file(name)).unwrap();
    }
    let content = json!([{ "text": "Total ☑ 12", "font": "Liberation Mono" }]);
    let t = read(json!({
        "fallbackFonts": ["Template Symbols"], "body": [{ "type": "paragraph", "content": content }]
    }));
    let block = shape(&mut fonts, &t, 300.0).remove(0);
    let glyphs = block.glyphs(&fonts, 0);
    assert!(glyphs.glyphs.iter().all(|glyph| glyph.id != 0));
    let faces: Vec<&str> =
        glyphs.clusters.iter().map(|cluster| fonts.face(cluster.face).info.family.as_str()).collect();
    assert_eq!(faces.iter().filter(|face| **face == "Template Symbols").count(), 1, "{faces:?}");
}

#[test]
fn letters_lie_where_the_text_library_puts_them() {
    let texts = [
        ("Carlito", "Office affluent AVATAR, fifteen flowers. ".repeat(6)),
        ("Tajawal", "السلام عليكم ورحمة الله لا إله إلا الله ".repeat(5)),
        ("Noto Sans Devanagari", "नमस्ते दुनिया क्षत्रिय स्त्री ज्ञान ".repeat(5)),
        ("Carlito", "Total السلام 12 لا and नमस्ते together ".repeat(5)),
    ];
    let mut fonts = fonts();
    for (font, text) in &texts {
        for align in ["start", "center", "end", "justify"] {
            let t = read(json!({
                "fallbackFonts": ["Tajawal", "Noto Sans Devanagari"],
                "body": [{ "type": "paragraph", "align": align, "content": [{ "text": text, "font": font }] }]
            }));
            let block = shape(&mut fonts, &t, 180.0).remove(0);
            assert!(block.lines.len() > 2);
            for (l, line) in block.layout.lines().enumerate() {
                let ours = block.glyphs(&fonts, l);
                let mut covered: Vec<bool> = vec![false; block.text.len()];
                for cluster in &ours.clusters {
                    assert!(
                        cluster.glyphs.is_empty() || ours.glyphs[cluster.glyphs.clone()].iter().all(|g| g.id != 0),
                        "{text}"
                    );
                    covered[cluster.text.clone()].iter_mut().for_each(|c| *c = true);
                }
                assert!(line.text_range().all(|i| covered[i]), "every letter of the line belongs to a glyph");
                // Without ligatures both must agree on every position.
                let theirs: Vec<_> = line.runs().flat_map(|run| run.visual_clusters().collect::<Vec<_>>()).collect();
                let left = theirs.first().and_then(|c| c.visual_offset()).unwrap();
                let width: f32 = theirs.iter().map(|c| c.advance()).sum();
                let last = &ours.clusters[ours.clusters.len() - 1];
                assert!((ours.clusters[0].x - left).abs() < 0.01);
                assert!((last.x + last.width - left - width).abs() < 0.02);
                for theirs in theirs.iter().filter(|c| !c.is_ligature_start() && !c.is_ligature_continuation()) {
                    let ours = ours.clusters.iter().find(|c| c.text == theirs.text_range()).unwrap();
                    assert!((ours.x - theirs.visual_offset().unwrap()).abs() < 0.02, "{align} {text}");
                }
            }
        }
    }
}

#[test]
fn arabic_ligatures_start_at_their_left_edge() {
    // The letters of a ligature share one glyph. It belongs to the first letter, which lies to the right of the others.
    let mut fonts = fonts();
    for (word, letters) in [("بلا", 2), ("الله", 4)] {
        let t = read(json!({ "body": [{ "type": "paragraph", "content": [{ "text": word, "font": "Tajawal" }] }] }));
        let block = shape(&mut fonts, &t, 180.0).remove(0);
        let line = block.glyphs(&fonts, 0);
        let (left, width) = (line.clusters[0].x, line.clusters.iter().map(|c| c.width).sum::<f32>());
        assert!((left + width - 180.0).abs() < 0.01, "Arabic text starts at the right");
        let written: String = line.clusters.iter().map(|c| &block.text[c.text.clone()]).collect();
        assert_eq!(written, word.chars().rev().collect::<String>(), "each letter is on its own");
        let (first, others) = line.clusters[..letters].split_last().unwrap();
        assert!(others.iter().all(|c| c.is_in_ligature && c.glyphs.is_empty() && (c.width - first.width).abs() < 0.01));
        assert!(!first.is_in_ligature);
        assert_eq!(line.glyphs[first.glyphs.clone()].iter().map(|g| g.x).collect::<Vec<_>>(), [left]);
        for (left, right) in line.clusters.iter().zip(&line.clusters[1..]) {
            assert!((left.x + left.width - right.x).abs() < 0.01);
        }
    }
}

/// Capital letters stand for Arabic ones, which would be hard to read here.
const ARABIC: [(char, char); 6] = [('D', 'د'), ('B', 'ب'), ('Y', 'ي'), ('R', 'ر'), ('Q', 'ق'), ('M', 'م')];

fn arabic(text: &str) -> String {
    text.chars().map(|c| ARABIC.iter().find(|(latin, _)| *latin == c).map_or(c, |(_, arabic)| *arabic)).collect()
}

fn latin(text: &str) -> String {
    text.chars().map(|c| ARABIC.iter().find(|(_, arabic)| *arabic == c).map_or(c, |(latin, _)| *latin)).collect()
}

#[test]
fn lines_in_two_directions_are_written_in_one_go() {
    let mut fonts = fonts();
    let mut pieces = |content: Value| {
        let t = read(json!({
            "fallbackFonts": ["Tajawal", "Noto Sans Devanagari"],
            "body": [{ "type": "paragraph", "content": content }]
        }));
        let block = shape(&mut fonts, &t, 1000.0).remove(0);
        let line = block.glyphs(&fonts, 0);
        let written = |piece: &&[Cluster]| piece.iter().map(|c| latin(&block.text[c.text.clone()])).collect::<String>();
        line.reading_order().iter().map(written).collect::<Vec<_>>()
    };
    let own = |text: &str| json!({ "text": arabic(text), "font": "Tajawal" });
    // As on the page: numbers run from left to right, and the letters around them from right to left.
    assert_eq!(pieces(json!([own("DBY 12345 RQM.")])), [".MQR 12345 YBD"]);
    assert_eq!(pieces(json!([{ "text": arabic("one two DBY") }])), ["one two ", "YBD"]);
    // Letters that the chosen font doesn't have bring the spaces and numbers between them into the other font.
    assert_eq!(pieces(json!([{ "text": arabic("one DBY RQM, 12 two") }])), ["one ", "12 ,MQR YBD", " two"]);
    assert_eq!(pieces(json!([{ "text": arabic("DBY one RQM") }])), ["YBD", " one ", "MQR"]);
    // What looks different is a piece of its own, in the order in which people read them.
    let colorful = json!([own("DBY "), { "text": arabic("RQM"), "font": "Tajawal", "color": "#FF0000" }, own(" BDR")]);
    assert_eq!(pieces(colorful), [" YBD", "MQR", "RDB "]);
}

#[test]
fn counts_positions_as_the_editor_does() {
    let t = read(json!({
        "inputs": [{ "name": "name", "type": "text" }],
        "body": [{ "type": "paragraph", "content": [{ "text": "aé😀" }, { "variable": "name" }, { "text": "z", "bold": true }] }]
    }));
    let blocks = Filler::new(&t, Values::Names).blocks(&t.body, "");
    let (mut fonts, next_id) = (fonts(), Cell::default());
    let mut found = Vec::new();
    Shaped::new(&mut shaper(&mut fonts, &t, &next_id), &blocks[0], 200.0, PageNumbers::NONE)
        .each_text(&mut |b| found.push(b.clone()));
    let block = &found[0];
    assert_eq!(block.text, "aé😀{name}z");
    assert_eq!(block.length(), 6); // a, é, two units for the emoji, the variable, z
    assert_eq!([0, 1, 2, 4, 5, 6, 99].map(|p| block.byte_at(p)), [0, 1, 3, 7, 13, 14, 14]);
    assert_eq!([0, 1, 3, 7, 13, 14].map(|b| block.position_at(b, None)), [0, 1, 2, 4, 5, 6].map(|p| (p, false)));
    // In the middle of the variable: the nearer end, or the one in the given direction.
    assert_eq!([9, 11].map(|b| block.position_at(b, None)), [(4, true), (5, true)]);
    assert_eq!([Some(false), Some(true)].map(|forward| block.position_at(9, forward)), [(4, true), (5, true)]);
}

#[test]
fn lines_only_end_at_ordinary_hyphens() {
    let lines = |text: &str| {
        let block = shape(&mut fonts(), &read(json!({ "body": [paragraph(text)] })), 60.0).remove(0);
        block.layout.lines().map(|line| block.text[line.text_range()].to_string()).collect::<Vec<_>>()
    };
    assert_eq!(lines("one two-three four"), ["one two-", "three four"]);
    // Few fonts have the other hyphen. It's shown as an ordinary one.
    assert_eq!(lines("one two\u{2011}three four"), ["one ", "two-three ", "four"]);
}

#[test]
fn never_leaves_one_line_alone() {
    let split = |lines_before: usize, count: usize| -> Vec<Vec<String>> {
        let t = json!({ "page": page_of(5.0), "styles": { "normal": { "name": "Normal", "font": "Carlito", "size": 11, "color": "#111111", "lineSpacing": 1.08 } }, "body": [lines(lines_before), lines(count)] });
        outline(&pages(t))
    };
    assert_eq!(split(3, 4), [vec!["line 1/line 2/line 3", "line 1/line 2"], vec!["line 3/line 4"]]);
    // Only one line would fit, so the paragraph starts on the next page.
    assert_eq!(split(4, 4), [vec!["line 1/line 2/line 3/line 4"], vec!["line 1/line 2/line 3/line 4"]]);
    // Three lines can't be split at all.
    assert_eq!(split(3, 3), [vec!["line 1/line 2/line 3"], vec!["line 1/line 2/line 3"]]);
    // The last line takes one with it.
    assert_eq!(split(1, 5), [vec!["line 1", "line 1/line 2/line 3"], vec!["line 4/line 5"]]);
    assert_eq!(
        split(1, 9),
        [vec!["line 1", "line 1/line 2/line 3/line 4"], vec!["line 5/line 6/line 7/line 8/line 9"]]
    );
}

#[test]
fn keeps_headings_with_the_text_below() {
    let page = page_of(8.0);
    let found = |body: Value| outline(&pages(json!({ "page": page, "body": body })));
    assert_eq!(
        found(json!([lines(5), heading("Title"), paragraph("text")])),
        [vec!["line 1/line 2/line 3/line 4/line 5"], vec!["Title", "text"]]
    );
    assert_eq!(found(json!([lines(2), heading("Title"), paragraph("text")])), [vec!["line 1/line 2", "Title", "text"]]);
    // A table counts with its heading row and its first row.
    let table = json!({ "type": "table", "columns": [1], "headerRows": 1, "rows": [row(&[paragraph("head")]), row(&[paragraph("one")]), row(&[paragraph("two")])] });
    let split = found(json!([lines(3), heading("Title"), table]));
    assert_eq!(split[1][..3], ["Title", "head", "one"], "{split:?}");
    // Headings that fill more than a page are laid out like ordinary text.
    let many: Vec<Value> = (0..12).map(|i| heading(&i.to_string())).collect();
    assert_eq!(found(json!(many)).concat().len(), 12);
}

#[test]
fn repeats_heading_rows() {
    let rows: Vec<Value> = std::iter::once(row(&[paragraph("Item"), paragraph("Price")]))
        .chain((1..=9).map(|i| row(&[paragraph(&format!("item {i}")), paragraph("1")])))
        .collect();
    let table = |header_rows: usize| json!({ "page": page_of(8.0), "body": [{ "type": "table", "columns": [3, 1], "headerRows": header_rows, "borders": "grid", "rows": rows }] });
    let found = pages(table(1));
    let text = outline(&found);
    assert_eq!(text[0][..4], ["Item", "Price", "item 1", "1"]);
    for (page, text) in found.pages.iter().zip(&text).skip(1) {
        let page = &page.body;
        assert_eq!(text[..2], ["*Item", "*Price"]);
        // A line above, one below each row, and three from top to bottom.
        let rows = text.len() / 2;
        assert_eq!(page.lines.len(), 1 + rows + 3);
        let bottom = page.cells.iter().map(|c| c.rect.y + c.rect.height).fold(0.0, f32::max);
        assert!(
            page.lines
                .iter()
                .filter(|l| l.rect.width < 1.0)
                .all(|l| (l.rect.y + l.rect.height - bottom - 0.25).abs() < 0.01)
        );
    }
    let items = |text: &[Vec<String>]| text.concat().into_iter().filter(|t| t.starts_with("item")).collect::<Vec<_>>();
    assert_eq!(items(&text), (1..=9).map(|i| format!("item {i}")).collect::<Vec<_>>());
    assert!(outline(&pages(table(0))).concat().iter().all(|t| !t.starts_with('*')));
}

#[test]
fn breaks_rows_that_are_longer_than_a_page() {
    let body = json!([paragraph("before"), { "type": "table", "columns": [1, 1], "headerRows": 1, "rows": [row(&[paragraph("A"), paragraph("B")]), row(&[lines(30), lines(3)])] }]);
    let found = pages(json!({ "page": page_of(10.0), "body": body }));
    let text = outline(&found);
    assert_eq!(text[0][..3], ["before", "A", "B"]);
    assert!(text[0][3].starts_with("line 1/line 2/") && text[0][4] == "line 1/line 2/line 3");
    assert!(text[1][0] == "*A" && text[1].len() == 3);
    let long: Vec<&String> = text.iter().flatten().filter(|t| t.starts_with("line")).collect();
    let all: Vec<&str> =
        long.iter().filter(|t| t.as_str() != "line 1/line 2/line 3").flat_map(|t| t.split('/')).collect();
    assert_eq!(all, (1..=30).map(|i| format!("line {i}")).collect::<Vec<_>>());
}

#[test]
fn makes_room_for_tall_headers_and_numbers_pages() {
    let page = json!({ "width": 300, "height": 200, "margins": { "top": 30, "right": 10, "bottom": 30, "left": 10 }, "headerDistance": 10, "footerDistance": 10 });
    let footer = json!([{ "type": "paragraph", "spaceAfter": 0, "content": [{ "text": "Page " }, { "field": "page-number" }, { "text": " of " }, { "field": "page-count" }] }]);
    let found = pages(
        json!({ "page": page, "header": [tight(lines(4))], "body": (0..12).map(|_| paragraph("text")).collect::<Vec<_>>(), "footer": footer }),
    );
    let count = found.pages.len();
    assert!(count > 1);
    for (i, Sheet { furniture, body }) in found.pages.iter().enumerate() {
        let of = |story| furniture.text.iter().chain(&body.text).filter(move |t| t.story == story);
        let header_end = of(Story::Header).map(|t| t.y + t.bounds.height).fold(0.0, f32::max);
        let top = of(Story::Body).map(|t| t.y).fold(f32::MAX, f32::min);
        assert!(header_end > 30.0 && (top - header_end - 6.0).abs() < 0.01, "{top} {header_end}");
        let footer = of(Story::Footer).next().unwrap();
        assert_eq!(footer.block.text, format!("Page {} of {count}", i + 1));
        assert!((footer.y + footer.block.height() - 190.0).abs() < 0.01);
    }
}

#[test]
fn page_breaks_start_new_pages() {
    let found =
        pages(json!({ "body": [paragraph("a"), { "type": "page-break" }, { "type": "page-break" }, paragraph("b")] }));
    assert_eq!(outline(&found), [vec!["a"], vec![], vec!["b"]]);
}

/// The text on a page as it's placed: the lines with their left and right ends on the page, without spaces at the end.
fn placed_lines(fonts: &Fonts, page: &Page) -> Vec<(String, Rect)> {
    let mut out = Vec::new();
    for placed in &page.text {
        for line in placed.from..placed.to {
            let clusters = placed.block.glyphs(fonts, line).clusters;
            let text = |c: &super::text::Cluster| placed.block.text[c.text.clone()].to_string();
            let visible = clusters.iter().filter(|c| !text(c).trim().is_empty());
            let ends = visible.map(|c| (c.x, c.x + c.width)).reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)));
            let Some((left, right)) = ends else { continue };
            let (top, bottom) = placed.extent(line);
            let rect = Rect { x: placed.x + left, y: top, width: right - left, height: bottom - top };
            out.push((clusters.iter().map(text).collect::<String>().trim().to_string(), rect));
        }
    }
    out
}

pub fn is_close(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.05
}

#[test]
fn indents_and_lists_start_where_they_should() {
    let entry = |text: &str, level: u8| json!({ "type": "paragraph", "list": { "type": "bullet", "level": level }, "content": [{ "text": text }] });
    let long = "words that need more than a single line in the end, because there are so many of them";
    let found = pages(json!({
        "page": { "width": 300, "height": 400, "margins": { "top": 10, "right": 10, "bottom": 10, "left": 10 } },
        "body": [
            entry("one", 0), entry("two", 1), paragraph("no entry"),
            { "type": "paragraph", "indent": { "start": 40, "end": 60, "firstLine": -25 }, "content": [{ "text": long }] },
            { "type": "paragraph", "indent": { "start": 10, "firstLine": -50 }, "content": [{ "text": "never outside" }] },
            { "type": "paragraph", "align": "end", "indent": { "end": 30 }, "content": [{ "text": "right" }] }
        ]
    }));
    let page = &found.pages[0].body;
    let lines = placed_lines(&fonts(), page);
    let left = |start: &str| lines.iter().find(|(text, _)| text.starts_with(start)).unwrap().1.x;
    let near = |a: f32, b: f32| (a - b).abs() < 1.5; // letters have a little space of their own on the left
    assert!(near(left("one"), 10.0 + 36.0) && near(left("two"), 10.0 + 72.0) && near(left("no entry"), 10.0));
    let labels: Vec<_> =
        page.text.iter().filter_map(|t| t.label.as_ref()).map(|l| (l.block.text.as_str(), l.x)).collect();
    assert_eq!(labels, [("•", 28.0), ("◦", 64.0)]);
    // The first line stands out to the left, and none goes further right than the indent there.
    assert!(near(left("words"), 25.0));
    let long: Vec<&(String, Rect)> = lines.iter().filter(|(text, _)| long.contains(text.as_str())).collect();
    assert!(long.len() == 3 && long[1..].iter().all(|(_, rect)| near(rect.x, 50.0)));
    assert!(long.iter().all(|(_, rect)| rect.right() <= 230.0));
    assert!(near(left("never outside"), 10.0));
    assert!(near(lines[lines.len() - 1].1.right(), 260.0));
}

#[test]
fn entries_of_a_list_stay_close_together() {
    let entry = |after: Option<f32>| {
        let mut p = json!({ "type": "paragraph", "list": { "type": "number" }, "content": [{ "text": "entry" }] });
        after.into_iter().for_each(|after| p["spaceAfter"] = json!(after));
        p
    };
    let gaps = |body: Value| {
        let page = pages(json!({ "body": body })).pages.remove(0).body;
        let ends = page.text.iter().map(|t| (t.y, t.y + t.bounds.height)).collect::<Vec<_>>();
        ends.windows(2).map(|pair| (pair[1].0 - pair[0].1).round()).collect::<Vec<f32>>()
    };
    // The style has a space of 8 points. It's only there around the list, or where an entry asks for some itself.
    assert_eq!(
        gaps(json!([paragraph("a"), entry(None), entry(None), entry(Some(5.0)), entry(None), paragraph("b")])),
        [8.0, 0.0, 0.0, 5.0, 8.0]
    );
}

#[test]
fn space_is_only_left_out_where_a_page_ends() {
    let spaced = |mut p: Value| {
        (p["spaceBefore"], p["spaceAfter"]) = (json!(20), json!(10));
        p
    };
    let line = shape_one(&read(json!({ "body": [paragraph("x")] }))).height();
    let page = json!({ "width": 300, "height": 200, "margins": { "top": 30, "right": 10, "bottom": 30, "left": 10 }, "headerDistance": 5, "footerDistance": 5 });
    let table = json!({ "type": "table", "columns": [1], "cellPadding": { "x": 0, "y": 0 }, "rows": [row(&[spaced(paragraph("cell"))])] });
    let body = json!([spaced(paragraph("first")), spaced(lines(8)), { "type": "page-break" }, spaced(paragraph("third")), table]);
    let found = pages(json!({ "page": page, "header": [spaced(paragraph("header"))], "body": body }));
    let y = |page: usize, start: &str| {
        let Sheet { furniture, body } = &found.pages[page];
        let mut texts = furniture.text.iter().chain(&body.text);
        texts.find(|text| text.block.text.starts_with(start)).unwrap().y
    };
    assert!(is_close(y(0, "header"), 25.0));
    // The header is higher than the margin, and there are always 6 points between it and the text.
    let top = 5.0 + 20.0 + line + 10.0 + 6.0;
    assert!(is_close(y(0, "first"), top + 20.0));
    assert_eq!(found.pages.len(), 3);
    assert!(is_close(y(1, "line 1"), top), "no space where the text flowed over to a new page");
    assert!(is_close(y(2, "third"), top + 20.0), "but below a page break");
    let cell = &found.pages[2].body.cells[0].rect;
    assert!(is_close(cell.height, 20.0 + line + 10.0) && is_close(y(2, "cell"), cell.y + 20.0));
    // With more space than a page has, the text still has a place on a page.
    let mut far = paragraph("far");
    far["spaceBefore"] = json!(5000);
    let found =
        pages(json!({ "page": page, "body": [far, { "type": "table", "columns": [1], "rows": [row(&[far])] }] }));
    let texts: Vec<&PlacedText> = found.pages.iter().flat_map(|page| &page.body.text).collect();
    assert!(texts.len() == 2 && texts.iter().all(|text| text.y + line <= 200.0 - 30.0));
}

#[test]
fn text_goes_around_objects() {
    let long = "word ".repeat(120);
    let object = |wrap: &str| json!({ "type": "shape", "shape": "rectangle", "width": 80, "height": 50, "placement": { "wrap": wrap, "x": 0, "y": 20, "origin": "text" } });
    let page = json!({ "width": 300, "height": 500, "margins": { "top": 10, "right": 10, "bottom": 10, "left": 10 } });
    let found = |wrap: &str| {
        let found = pages(json!({ "page": page, "body": [object(wrap), paragraph(&long)] }));
        let rect = found.pages[0].body.objects[0].rect;
        assert_eq!((rect.x, rect.y), (10.0, 30.0));
        placed_lines(&fonts(), &found.pages[0].body).into_iter().map(|(_, rect)| rect).collect::<Vec<_>>()
    };
    let without = found("front");
    assert_eq!(found("behind"), without);
    assert!(without.iter().all(|line| line.x < 12.0));
    // Lines beside the object are shorter, and the others as long as ever.
    let around = found("square");
    let beside: Vec<bool> = around.iter().map(|line| line.x > 90.0).collect();
    assert_eq!(beside.iter().filter(|beside| **beside).count(), 5, "{around:?}");
    assert!(!beside[0] && beside[1] && !beside[6] && around.iter().all(|line| line.right() <= 290.0));
    assert!(around.len() > without.len());
    // Nothing beside it, and as many lines as without it.
    let below = found("top-bottom");
    assert_eq!(below.len(), without.len());
    assert!(below[0].bottom() <= 30.0 && below[1].y >= 80.0 && below.iter().all(|line| line.x < 12.0), "{below:?}");
}

#[test]
fn objects_go_where_their_text_goes() {
    let object = |origin: &str| json!({ "type": "shape", "shape": "rectangle", "width": 80, "height": 100, "placement": { "wrap": "square", "x": 0, "y": 0, "origin": origin } });
    let page = page_of(10.0);
    let found = |origin: &str| pages(json!({ "page": page, "body": [lines(6), object(origin), paragraph("beside")] }));
    // There's no room for the object below six lines, so it takes its paragraph to the next page.
    let moved = found("text");
    assert_eq!(outline(&moved), [vec!["line 1/line 2/line 3/line 4/line 5/line 6"], vec!["beside"]]);
    assert_eq!((moved.pages[0].body.objects.len(), moved.pages[1].body.objects.len()), (0, 1));
    // At a place on the page, it's on the page where its paragraph starts, and the text before it goes around it as well
    // as it can: text that has already been placed stays.
    let fixed = found("page");
    assert_eq!(fixed.pages.len(), 1);
    assert_eq!(fixed.pages[0].body.objects[0].rect.y, 0.0);
}

#[test]
fn fields_stand_on_the_line_of_the_text() {
    let field = |field: Value| {
        let mut all = json!({ "name": "a", "width": 90, "height": 30 });
        all.as_object_mut().unwrap().extend(field.as_object().unwrap().clone());
        json!({ "formField": all })
    };
    let template = |field: Value| {
        let text = json!({ "text": "Name " });
        read(json!({ "version": 5, "body": [{ "type": "paragraph", "content": [text, field] }, paragraph("below")] }))
    };
    let block = |of: Value| shape_one(&template(field(of)));
    let picture = |block: &TextBlock| block.pieces[1].picture.clone().unwrap();
    // The text in the field, and of an empty field the text that somebody will write, is on the line of the label.
    let filled = block(json!({ "kind": "text", "value": "Ada" }));
    let shown = picture(&filled);
    let caption = shown.caption.as_ref().unwrap();
    assert!(is_close(shown.ascent(), caption.y + caption.block.lines[0].baseline), "{}", shown.depth);
    assert!(is_close(caption.y + caption.block.height() / 2.0, 15.0) && shown.depth > 5.0 && caption.x == 2.0);
    let empty = picture(&block(json!({ "kind": "text" })));
    assert!(empty.caption.is_none() && is_close(empty.depth, shown.depth));
    // The line has room for all of it.
    let line = filled.lines[0];
    assert!(line.top <= line.baseline - shown.ascent() && line.bottom >= line.baseline + shown.depth, "{line:?}");
    // With several lines, it's the first one.
    let border = json!({ "color": "#000000", "width": 2 });
    let several = picture(&block(json!({ "kind": "text", "multiline": true, "value": "a\nb", "border": border })));
    let caption = several.caption.as_ref().unwrap();
    assert_eq!((caption.x, caption.y, caption.block.lines.len()), (4.0, 4.0, 2));
    assert!(is_close(several.ascent(), 4.0 + caption.block.lines[0].baseline));
    // What somebody can tick stands beside the middle of the letters, also if it's smaller than them.
    for size in [4.0, 12.0] {
        let tick = picture(&block(json!({ "kind": "checkbox", "width": size, "height": size })));
        let middle = tick.ascent() - size / 2.0;
        assert!((middle - 11.0 * 0.33).abs() < 0.1, "{middle}");
    }

    // Text goes where it's asked to, and starts at the edge if it's too long.
    let of = |more: Value| picture(&block(more)).caption.as_ref().map(|c| (c.x, c.block.layout.width())).unwrap();
    let (x, width) = of(json!({ "kind": "text", "value": "Ada", "textAlign": "end" }));
    assert!(is_close(x + width, 88.0));
    let (x, width) = of(json!({ "kind": "text", "value": "Ada", "textAlign": "center" }));
    assert!(is_close(x + width / 2.0, 45.0));
    assert_eq!(of(json!({ "kind": "text", "value": "long ".repeat(9), "textAlign": "center" })).0, 2.0);
    let (x, width) = of(json!({ "kind": "text", "value": "\u{5d0}".repeat(3) }));
    assert!(is_close(x + width, 88.0));
    let (x, width) = of(json!({ "kind": "text", "value": "\u{5d0} ".repeat(40) }));
    assert!(width > 90.0 && is_close(x + width, 88.0));

    // Without room, a field becomes narrower. What has text in it keeps its height, because the text does, too.
    let wide = picture(&block(json!({ "kind": "text", "width": 560 })));
    assert_eq!((wide.width, wide.height), (280.0, 30.0));
    let wide = picture(&block(json!({ "kind": "checkbox", "width": 560 })));
    assert_eq!((wide.width, wide.height), (280.0, 15.0));
}

#[test]
fn text_boxes_grow_with_their_text() {
    let shape = |height: f32, align: &str| json!({ "type": "shape", "shape": "rectangle", "width": 100, "height": height, "verticalAlign": align, "padding": { "x": 5, "y": 5 }, "content": [tight(lines(3))] });
    let height = shape_one(&read(json!({ "body": [lines(3)] }))).height();
    let found = pages(
        json!({ "body": [shape(10.0, "top"), shape(100.0, "top"), shape(100.0, "middle"), shape(100.0, "bottom")] }),
    );
    let page = &found.pages[0].body;
    let boxes: Vec<(f32, f32)> = page
        .text
        .iter()
        .zip(&page.objects)
        .map(|(text, object)| (object.rect.height, text.y - object.rect.y))
        .collect();
    let expected = [(height + 10.0, 5.0), (100.0, 5.0), (100.0, (100.0 - height) / 2.0), (100.0, 95.0 - height)];
    for (found, expected) in boxes.iter().zip(expected) {
        assert!(is_close(found.0, expected.0) && is_close(found.1, expected.1), "{boxes:?}");
    }
    assert_eq!(page.text.iter().map(|text| text.container).collect::<Vec<_>>(), [Some(0), Some(1), Some(2), Some(3)]);
}

#[test]
fn merged_cells_cover_several_rows_and_columns() {
    let cell = |content: Value, parts: Value| {
        let mut cell = json!({ "content": [tight(content)] });
        cell.as_object_mut().unwrap().extend(parts.as_object().unwrap().clone());
        cell
    };
    let red = json!({ "color": "#FF0000", "width": 3 });
    let found = pages(
        json!({ "body": [{ "type": "table", "columns": [1, 1, 2], "width": 0.5, "align": "end", "borders": "grid", "cellPadding": { "x": 0, "y": 0 }, "rows": [
        { "cells": [cell(lines(4), json!({ "rowspan": 2, "verticalAlign": "bottom" })), cell(paragraph("wide"), json!({ "colspan": 2, "borders": { "bottom": red } }))] },
        { "cells": [cell(paragraph("a"), json!({})), cell(paragraph("b"), json!({ "verticalAlign": "bottom" }))] }
    ] }] }),
    );
    let page = &found.pages[0].body;
    let line = shape_one(&read(json!({ "body": [paragraph("x")] }))).height();
    let rects: Vec<[f32; 4]> = page.cells.iter().map(|c| [c.rect.x, c.rect.y, c.rect.width, c.rect.height]).collect();
    // The table is half as wide as the text, which is 451.3 points on A4, and stands on the right.
    let (left, column) = (72.0 + 225.65, 225.65 / 4.0);
    let expected = [
        [left + column, 72.0, 3.0 * column, line],
        [left, 72.0, column, 4.0 * line],
        [left + column, 72.0 + line, column, 3.0 * line],
        [left + 2.0 * column, 72.0 + line, 2.0 * column, 3.0 * line],
    ];
    for (found, expected) in rects.iter().zip(expected) {
        assert!(found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 0.1), "{rects:?}");
    }
    let y = |text: &str| page.text.iter().find(|t| t.block.text == text).unwrap().y;
    assert!(is_close(y("a"), 72.0 + line) && is_close(y("b"), 72.0 + 3.0 * line));
    // Its own border goes before the usual line of the table, and nothing is drawn inside a merged cell.
    let wide: Vec<&Rect> =
        page.lines.iter().filter(|line| line.color.0 == [255, 0, 0]).map(|line| &line.rect).collect();
    assert_eq!(wide.len(), 1);
    assert!(is_close(wide[0].y, 72.0 + line - 1.5) && is_close(wide[0].width, 3.0 * column + 3.0));
    let covers = |x: f32, y: f32| page.lines.iter().any(|line| line.rect.contains(x, y));
    assert!(!covers(left + column / 2.0, 72.0 + line) && !covers(left + 2.0 * column, 72.0 + line / 2.0));
    assert!(covers(left + 2.0 * column, 72.0 + 2.0 * line));
}

#[test]
fn no_lines_shine_through_shaded_cells() {
    // The merged cell on the left has a neighbour with the same colour only in its first row.
    let rows = json!([
        { "cells": [{ "rowspan": 2, "background": "#112233" }, { "background": "#112233" }] },
        { "cells": [{ "background": "#EEEEEE" }] },
    ]);
    let found = pages(json!({ "body": [{ "type": "table", "columns": [1, 1], "rows": rows }] }));
    let page = &found.pages[0].body;
    let merged = &page.cells.iter().max_by(|a, b| a.rect.height.total_cmp(&b.rect.height)).unwrap().rect;
    let is_covered =
        |fill: &Rect| is_close(fill.x, merged.x) && is_close(fill.y, merged.y) && is_close(fill.height, merged.height);
    let shading: Vec<&Rect> = page.shading.iter().map(|fill| &fill.rect).collect();
    assert!(shading.iter().any(|fill| is_covered(fill)), "{shading:?}");
    assert_eq!(shading.len(), 4);
}

#[test]
fn the_first_page_can_be_different() {
    let page = json!({ "width": 300, "height": 200, "margins": { "top": 30, "right": 10, "bottom": 30, "left": 10 }, "headerDistance": 5, "footerDistance": 10 });
    let number = json!([{ "type": "paragraph", "content": [{ "field": "page-number" }] }]);
    let body: Vec<Value> = (0..12).map(|_| paragraph("text")).collect();
    let found = pages(
        json!({ "page": page, "header": [tight(paragraph("usual"))], "footer": number, "firstPage": { "header": [lines(5)] }, "body": body }),
    );
    assert!(found.pages.len() > 1);
    let texts = |page: usize| {
        let texts = found.pages[page].furniture.text.iter();
        texts.map(|text| (text.story, text.block.text.clone())).collect::<Vec<_>>()
    };
    assert_eq!(texts(0).iter().map(|text| text.0).collect::<Vec<_>>(), [Story::FirstHeader]);
    assert_eq!(texts(1), [(Story::Header, "usual".into()), (Story::Footer, "2".into())]);
    let top = |page: usize| found.pages[page].body.text[0].y;
    assert!(top(0) > 70.0 && is_close(top(1), 30.0), "a high header only takes room on its own page");
}

/// The stories on each page, with their text in one line.
fn furniture_texts(pages: &Pages) -> Vec<Vec<(Story, String)>> {
    let texts = |sheet: &Sheet| {
        let texts = sheet.furniture.text.iter().filter(|text| text.from == 0);
        texts.map(|text| (text.story, text.block.text.replace('\n', " "))).collect()
    };
    pages.pages.iter().map(texts).collect()
}

/// One paragraph on several small pages. Headers of five lines move it down.
fn small_pages(parts: Value) -> Pages {
    let mut document = json!({
        "page": { "width": 300, "height": 200, "margins": { "top": 30, "right": 10, "bottom": 30, "left": 10 }, "headerDistance": 5, "footerDistance": 10 },
        "body": [lines(34)]
    });
    document.as_object_mut().unwrap().extend(parts.as_object().unwrap().clone());
    pages(document)
}

#[test]
fn odd_and_even_pages_can_be_different() {
    let number =
        |text: &str| json!([{ "type": "paragraph", "content": [{ "text": text }, { "field": "page-number" }] }]);
    let parts = json!({
        "header": [tight(paragraph("odd"))], "footer": number("right "),
        "evenPages": { "header": [lines(5)], "footer": number("left ") }
    });
    let five = "line 1 line 2 line 3 line 4 line 5";
    let odd = |footer: &str| vec![(Story::Header, "odd".to_string()), (Story::Footer, footer.to_string())];
    let even = |footer: &str| vec![(Story::EvenHeader, five.to_string()), (Story::EvenFooter, footer.to_string())];
    let tops = |found: &Pages| -> Vec<bool> {
        let tops = found.pages.iter().map(|page| page.body.text[0].y);
        tops.map(|top| if is_close(top, 30.0) { false } else { top > 70.0 }).collect()
    };
    let found = small_pages(parts.clone());
    assert_eq!(
        furniture_texts(&found),
        [odd("right 1"), even("left 2"), odd("right 3"), even("left 4"), odd("right 5")]
    );
    // The text of a single paragraph makes room for the high header on every second page.
    assert_eq!(tops(&found), [false, true, false, true, false]);

    // The first page can still have its own. It counts as a page with an odd number.
    let mut with_first = parts.clone();
    with_first["firstPage"] = json!({ "footer": number("first ") });
    let found = small_pages(with_first.clone());
    let first = vec![(Story::FirstFooter, "first 1".to_string())];
    assert_eq!(furniture_texts(&found)[..3], [first, even("left 2"), odd("right 3")]);

    // Which pages are even depends on the number that they have.
    with_first["pageNumbers"] = json!({ "start": 4 });
    let first = vec![(Story::FirstFooter, "first 4".to_string())];
    assert_eq!(furniture_texts(&small_pages(with_first))[..3], [first, odd("right 5"), even("left 6")]);
    let mut from_two = parts;
    from_two["pageNumbers"] = json!({ "start": 2 });
    let found = small_pages(from_two);
    assert_eq!(furniture_texts(&found)[..3], [even("left 2"), odd("right 3"), even("left 4")]);
    assert_eq!(tops(&found)[..4], [true, false, true, false]);
}

#[test]
fn page_numbers_can_be_letters_and_start_anywhere() {
    let footer = json!([{ "type": "paragraph", "content": [{ "field": "page-number" }, { "text": " of " }, { "field": "page-count" }] }]);
    let texts = |numbers: Value| {
        let found = small_pages(json!({ "footer": footer, "pageNumbers": numbers }));
        furniture_texts(&found).into_iter().map(|texts| texts[0].1.clone()).collect::<Vec<_>>()
    };
    assert_eq!(texts(json!({})), ["1 of 4", "2 of 4", "3 of 4", "4 of 4"]);
    // The number of pages stays what it is.
    assert_eq!(texts(json!({ "format": "i" })), ["i of 4", "ii of 4", "iii of 4", "iv of 4"]);
    assert_eq!(texts(json!({ "format": "A", "start": 25 })), ["Y of 4", "Z of 4", "AA of 4", "BB of 4"]);
    assert_eq!(texts(json!({ "start": 0 })), ["0 of 4", "1 of 4", "2 of 4", "3 of 4"]);
}

#[test]
fn makes_room_for_the_widest_page_number() {
    // There's room for "XII" next to the words, but not for "XVIII".
    let words = [json!({ "text": "Harbour Office " }), json!({ "field": "page-number" })];
    let document = |start: u32, width: f32| {
        json!({
            "page": { "width": width + 20.0, "height": 200, "margins": { "top": 10, "right": 10, "bottom": 30, "left": 10 }, "headerDistance": 5 },
            "header": [{ "type": "paragraph", "spaceAfter": 0, "content": words }],
            "pageNumbers": { "format": "I", "start": start },
            "body": [paragraph("a"), { "type": "page-break" }, paragraph("b"), { "type": "page-break" }, paragraph("c")]
        })
    };
    let rows = |found: &Pages| -> Vec<usize> {
        found.pages.iter().map(|page| page.furniture.text[0].block.lines.len()).collect()
    };
    let width = (70..130)
        .rev()
        .map(|width| width as f32)
        .find(|width| rows(&pages(document(18, *width))) == [2, 1, 1])
        .expect("a width at which only the widest number wraps");
    let found = pages(document(17, width));
    assert_eq!(rows(&found), [1, 2, 1], "XVII, XVIII and XIX");
    // The text starts at the same height on all pages, because it may flow from one to the other.
    let tops: Vec<f32> = found.pages.iter().map(|page| page.body.text[0].y).collect();
    assert!(tops.iter().all(|top| is_close(*top, tops[0])) && tops[0] > 40.0, "{tops:?}");
}

#[test]
fn small_letters_stand_above_and_below_the_line() {
    let t = read(json!({ "body": [{ "type": "paragraph", "content": [
        { "text": "x" }, { "text": "2", "position": "superscript", "underline": true }, { "text": "x", "underline": true, "highlight": "#FFFF00" }, { "text": "2", "position": "subscript", "highlight": "#FFFF00" }
    ] }] }));
    let mut fonts = fonts();
    let block = shape(&mut fonts, &t, 200.0).remove(0);
    let line = block.glyphs(&fonts, 0);
    let y: Vec<f32> = line.clusters.iter().map(|c| line.glyphs[c.glyphs.start].y - line.baseline).collect();
    assert!(y[0] == 0.0 && y[1] < -3.0 && y[2] == 0.0 && y[3] > 1.0, "{y:?}");
    assert!(line.clusters[1].width < 4.0, "smaller than the usual 5.6 points");
    // Underline and highlight are the same as for the text next to it, so each is one piece.
    assert_eq!((line.decorations(&line.clusters).len(), line.highlights().len()), (1, 1));
}

/// Every piece of every paragraph appears once and in order.
fn check_everything_is_there(pages: &[Sheet], blocks: &[Rc<TextBlock>]) {
    let mut seen: BTreeMap<usize, (usize, usize)> = BTreeMap::new();
    for placed in pages.iter().flat_map(|page| &page.body.text).filter(|t| !t.repeated) {
        assert_eq!(placed.block.text, blocks[placed.index].text);
        let (line, byte) = seen.entry(placed.index).or_default();
        assert_eq!(placed.from, *line, "lines are in order");
        for number in placed.from..placed.to {
            let text = placed.block.layout.get(number).map_or(0..0, |line| line.text_range());
            assert_eq!(text.start, *byte, "nothing is left out");
            *byte = text.end;
        }
        *line = placed.to;
        if placed.to == placed.block.lines.len() {
            assert_eq!(*byte, placed.block.text.len(), "all of paragraph {} is there", placed.index);
            *line = usize::MAX;
        }
    }
    for i in 0..blocks.len() {
        assert_eq!(seen.get(&i).map(|(line, _)| *line), Some(usize::MAX), "the end of paragraph {i} is there");
    }
}

/// Nothing reaches below the end of the page, and no text lies where it should go around an object.
fn check_places(page: &Page, bottom: f32, fonts: &Fonts) {
    let is_near = |a: f32, b: f32| (a - b).abs() < 0.1;
    // An image in a table can be as high as the page. If it's under a heading row, the table reaches too far down.
    let is_too_high = |placed: &PlacedText| {
        let mut lines = placed.block.lines[placed.from..placed.to].iter();
        !page.shading.is_empty() && lines.any(|line| line.bottom - line.top > (bottom - 20.0) / 2.0)
    };
    if !page.text.iter().any(is_too_high) {
        for placed in page.text.iter().filter(|placed| placed.container.is_none()) {
            let end = placed.extent(placed.to - 1).1;
            // A field hangs below its line. Next to an image that's as high as the page, that's more than a page.
            let is_one_high_line = placed.to - placed.from == 1 && end - placed.y > bottom - 20.0;
            assert!(end <= bottom + 0.1 || is_one_high_line, "text ends at {end}, below {bottom}");
        }
    }
    for object in &page.objects {
        let Some(placement) = object.object.placement else {
            assert!(object.rect.bottom() <= bottom + 0.1 || is_near(object.rect.y, 20.0), "{:?}", object.rect);
            continue;
        };
        let is_wrapped = matches!(placement.wrap, Wrap::Square | Wrap::TopBottom);
        if !is_wrapped || placement.origin == Origin::Page || object.rect.bottom() > bottom {
            continue;
        }
        for placed in page.text.iter().filter(|placed| placed.container.is_none()) {
            for line in placed.from..placed.to {
                let (top, bottom) = placed.extent(line);
                let clusters = placed.block.glyphs(fonts, line).clusters;
                let ends = clusters.iter().map(|c| (placed.x + c.x, placed.x + c.x + c.width));
                let overlaps = |(left, right): (f32, f32)| {
                    left < object.rect.right() - 0.1
                        && right > object.rect.x + 0.1
                        && top < object.rect.bottom() - 0.1
                        && bottom > object.rect.y + 0.1
                };
                // Spaces at the end of a line can reach into the object, which nobody sees.
                let visible = clusters.iter().map(|c| !placed.block.text[c.text.clone()].trim().is_empty());
                let hit = ends.zip(visible).any(|(ends, visible)| visible && overlaps(ends));
                assert!(!hit, "line {line} of paragraph {} at {top} is under {:?}", placed.index, object.rect);
            }
        }
    }
}

#[test]
fn never_loses_or_repeats_text() {
    let mut dice = Dice(1);
    let mut fonts = fonts();
    for round in 0..600 {
        let height = 90 + dice.roll(400);
        let t = read(json!({
            "version": 6,
            "page": { "width": 260, "height": height, "margins": { "top": 20, "right": 20, "bottom": 20, "left": 20 } },
            "body": dice.body()
        }));
        println!("round {round}"); // only shown if the test fails
        let found = pages_with(&mut fonts, &t, &json!({}));
        let mut blocks = Vec::new();
        found.body.iter().for_each(|b| b.each_text(&mut |b| blocks.push(b.clone())));
        check_everything_is_there(&found.pages, &blocks);
        found.pages.iter().for_each(|page| check_places(&page.body, height as f32 - 20.0, &fonts));
    }
}
