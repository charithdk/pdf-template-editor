//! What the reader finds on pages. Most of them are written by hand here. The others are in `tests/pdfs`.

use pdf_template_reader::reader::{Opened, Reader};
use serde_json::Value;
use std::fmt::Write;

const WIDTH: f64 = 600.0;
const HEIGHT: f64 = 800.0;

/// Text whose letters are all half as wide as they are high. `y` is where it stands, from the top of the page.
fn text(x: f64, y: f64, size: f64, text: &str) -> String {
    let text = text.replace('\\', r"\\").replace('(', r"\(").replace(')', r"\)");
    format!("BT /F1 {size} Tf {x} {} Td ({text}) Tj ET\n", HEIGHT - y)
}

/// Lines below each other that start at `x`.
fn lines(x: f64, y: f64, size: f64, lines: &[&str]) -> String {
    lines.iter().enumerate().map(|(index, line)| text(x, y + 1.2 * size * index as f64, size, line)).collect()
}

/// The same for lines that end at `x`.
fn lines_before(x: f64, y: f64, size: f64, lines: &[&str]) -> String {
    let start = |line: &str| x - 0.5 * size * line.chars().count() as f64;
    lines.iter().enumerate().map(|(i, line)| text(start(line), y + 1.2 * size * i as f64, size, line)).collect()
}

/// A line that is drawn from one point to another.
fn rule(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!("0.5 w {x0} {} m {x1} {} l S\n", HEIGHT - y0, HEIGHT - y1)
}

/// A light area with lines around it, each drawn on its own.
fn framed(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    let area = format!("0.95 0.95 0.8 rg {x0} {} {} {} re f 0 g\n", HEIGHT - y1, x1 - x0, y1 - y0);
    [area, rule(x0, y0, x1, y0), rule(x0, y0, x0, y1), rule(x1, y0, x1, y1), rule(x0, y1, x1, y1)].concat()
}

/// A font that isn't in the file, as is common for Chinese.
const CHINESE: &str = "<< /Type /Font /Subtype /Type0 /BaseFont /STSong-Light /Encoding /UniGB-UCS2-H /DescendantFonts [\
    << /Type /Font /Subtype /CIDFontType0 /BaseFont /STSong-Light /DW 1000 \
    /CIDSystemInfo << /Registry (Adobe) /Ordering (GB1) /Supplement 2 >> >>] >>";

fn objects(pages: &[&str]) -> Vec<String> {
    let mut objects = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
        format!(
            "<< /Type /Pages /Count {} /Kids [{}] /MediaBox [0 0 {WIDTH} {HEIGHT}] \
             /Resources << /Font << /F1 3 0 R /F2 4 0 R >> >> >>",
            pages.len(),
            (0..pages.len()).map(|index| format!("{} 0 R ", 5 + 2 * index)).collect::<String>()
        ),
        format!(
            "<< /Type /Font /Subtype /TrueType /BaseFont /Helvetica /Encoding /WinAnsiEncoding /FirstChar 32 /LastChar 126 \
             /Widths [{}] >>",
            "500 ".repeat(95)
        ),
        CHINESE.to_owned(),
    ];
    for (index, content) in pages.iter().enumerate() {
        objects.push(format!("<< /Type /Page /Parent 2 0 R /Contents {} 0 R >>", 6 + 2 * index));
        objects.push(format!("<< /Length {} >>\nstream\n{content}\nendstream", content.len()));
    }
    objects
}

/// A file with the objects 1, 2 and so on. The first one is the catalog.
fn file(objects: &[String]) -> Vec<u8> {
    let mut file = "%PDF-1.4\n".to_owned();
    let mut places = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        places.push(file.len());
        write!(file, "{} 0 obj\n{object}\nendobj\n", index + 1).unwrap();
    }
    let start = file.len();
    write!(file, "xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).unwrap();
    places.iter().for_each(|place| writeln!(file, "{place:010} 00000 n ").unwrap());
    write!(file, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", objects.len() + 1).unwrap();
    file.into_bytes()
}

fn pdf(pages: &[&str]) -> Vec<u8> {
    file(&objects(pages))
}

/// A page with form fields. They only say what is in them, not what that looks like.
fn form(fields: &[&str]) -> Vec<u8> {
    let mut objects = objects(&[""]);
    let fields = fields.join("\n");
    objects[0] =
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [] /NeedAppearances true /DA (/F1 10 Tf 0 0 1 rg) \
        /DR << /Font << /F1 3 0 R >> >> >> >>"
            .to_owned();
    objects[4] = format!("<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Annots [{fields}] >>");
    file(&objects)
}

fn open(file: Vec<u8>) -> Reader {
    Reader::open(file, "", "PDF", Vec::new()).unwrap()
}

fn saved(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/../../tests/pdfs/{name}.pdf", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    value[name].as_array().map_or(&[], Vec::as_slice)
}

fn number(value: &Value, name: &str) -> f64 {
    value[name].as_f64().unwrap_or(0.0)
}

fn words(paragraph: &Value) -> String {
    let run = |run: &Value| run["text"].as_str().map_or_else(|| format!("<{}>", run["field"]), str::to_owned);
    list(paragraph, "content").iter().map(run).collect::<String>().replace('"', "")
}

/// The blocks of a page in a short form. Lines are separated by `|`, the paragraphs of a block by `/`.
fn blocks(page: &Value) -> Vec<String> {
    let paragraph = |paragraph: &Value| {
        let text: Vec<u16> = words(paragraph).encode_utf16().collect();
        let mut lines = list(&paragraph["original"], "lines").iter().map(|line| {
            let (from, to) = (line["from"].as_u64().unwrap() as usize, line["to"].as_u64().unwrap() as usize);
            String::from_utf16_lossy(text.get(from..to).unwrap_or(&text)).trim().to_owned()
        });
        let align = paragraph["align"].as_str().map_or(String::new(), |align| format!("{align}: "));
        let lines: Vec<String> =
            if words(paragraph).contains('<') { vec![words(paragraph)] } else { lines.by_ref().collect() };
        align + &lines.join("|")
    };
    let all = |block: &Value| list(block, "content").iter().map(paragraph).collect::<Vec<_>>().join(" / ");
    let row = |row: &Value| list(row, "cells").iter().map(all).collect::<Vec<_>>().join(" & ");
    let frame = |frame: &Value| {
        let first = &list(frame, "content")[0];
        let content = if first["type"] == "table" {
            format!("[{}]", list(first, "rows").iter().map(row).collect::<Vec<_>>().join(" ; "))
        } else {
            all(frame)
        };
        if frame["repeat"] == true { format!("(every page) {content}") } else { content }
    };
    list(page, "frames").iter().map(frame).collect()
}

fn first_page(content: &str) -> Value {
    open(pdf(&[content])).page(0, false).unwrap().page.expect("the page can be edited")
}

#[test]
fn lines_that_end_at_the_same_place_are_aligned_there() {
    let page = first_page(
        &(lines_before(550.0, 60.0, 10.0, &["Unit 4, Mill Lane", "Skipton BD23 1LP", "hello@northfold.example"])
            + &lines(50.0, 60.0, 10.0, &["Northfold Joinery"])),
    );
    let sender = "end: Unit 4, Mill Lane / end: Skipton BD23 1LP / end: hello@northfold.example";
    assert_eq!(blocks(&page), ["Northfold Joinery", sender]);
}

#[test]
fn a_paragraph_with_an_indented_first_line_is_not_aligned_on_the_right() {
    let content = text(70.0, 60.0, 10.0, "Thank you for asking us about the new shelves for the shop,")
        + &lines(
            50.0,
            72.0,
            10.0,
            &["which we would like to build for you before the end of winter,", "with doors made of glass."],
        )
        + &text(70.0, 96.0, 10.0, "The work takes two weeks, because the wood has to dry well,")
        + &text(50.0, 108.0, 10.0, "and we come by to measure everything once more before we begin");
    let page = first_page(&content);
    let aligned = blocks(&page).into_iter().filter(|block| block.contains("end:"));
    assert_eq!(aligned.collect::<Vec<_>>(), Vec::<String>::new());
}

#[test]
fn further_lines_of_the_last_row_belong_to_a_table_without_lines() {
    let content = lines(50.0, 60.0, 10.0, &["Name:"])
        + &lines(150.0, 60.0, 10.0, &["Harbour Books"])
        + &lines(50.0, 76.0, 10.0, &["City:"])
        + &lines(150.0, 76.0, 10.0, &["Whitby"])
        + &lines(50.0, 92.0, 10.0, &["Work:"])
        + &lines(
            150.0,
            92.0,
            10.0,
            &[
                "New shelves for the shop and for the room above it, with doors",
                "made of glass and a light in each of them, and a bench to sit",
                "on next to the window.",
            ],
        );
    let work = "New shelves for the shop and for the room above it, with doors|made of glass and a light in each of \
                them, and a bench to sit|on next to the window.";
    let expected = format!("[Name: & Harbour Books ; City: & Whitby ; Work: & {work}]");
    assert_eq!(blocks(&first_page(&content)), [expected]);
}

#[test]
fn text_side_by_side_does_not_become_a_table() {
    let left = &[
        "Correlation of the amount of training",
        "with the result. The amount of data",
        "for a language is very predictive of",
    ];
    let right = &[
        "Correlation of the amount of reading",
        "with the result. The number of books",
        "for a language says a little less on",
    ];
    let content =
        lines(50.0, 60.0, 10.0, left) + &lines(320.0, 60.0, 10.0, right) + &text(320.0, 96.0, 10.0, "how it ends.");
    assert!(blocks(&first_page(&content)).iter().all(|block| !block.starts_with('[')));
}

#[test]
fn the_last_line_of_a_box_is_not_a_footer() {
    let content = lines(50.0, 640.0, 10.0, &["Something"])
        + &framed(50.0, 660.0, 550.0, 745.0)
        + &lines(65.0, 690.0, 10.0, &["This is a note.", "It goes on on the next page."]);
    let page = first_page(&content);
    assert_eq!(list(&page, "shapes").len(), 5);
    assert!(list(&page, "shapes").iter().all(|shape| shape["repeat"] != true));
    assert!(number(&page, "bottom") >= 745.0);
}

#[test]
fn a_page_with_nothing_but_text_at_the_bottom_has_no_footer() {
    let page = first_page(&lines(50.0, 740.0, 10.0, &["All rights reserved", "Printed in York"]));
    assert_eq!(blocks(&page), ["All rights reserved / Printed in York"]);
    // It's another matter if there's a page number.
    let page = first_page(&lines(50.0, 740.0, 10.0, &["This page is empty", "Page 1"]));
    assert_eq!(blocks(&page), ["(every page) This page is empty / Page <page-number>"]);
}

#[test]
fn a_footer_and_a_header_with_page_numbers_are_on_every_page() {
    let page = |number: usize| {
        text(50.0, 40.0, 9.0, "Statement of account")
            + &lines_before(550.0, 40.0, 9.0, &[&format!("Page {number} of 2")])
            + &rule(50.0, 50.0, 550.0, 50.0)
            + &lines(50.0, 100.0, 10.0, &["Dear customer,", "this is what has happened."])
            + &rule(50.0, 750.0, 550.0, 750.0)
            + &text(50.0, 765.0, 8.0, "Northfold Joinery Ltd, registered in England")
    };
    let mut reader = open(pdf(&[&page(1), &page(2)]));
    for index in 0..2 {
        let Opened { page, .. } = reader.page(index, false).unwrap();
        let page = page.unwrap();
        assert_eq!(
            blocks(&page),
            [
                "(every page) Statement of account",
                "(every page) end: Page <page-number> of <page-count>",
                "Dear customer, / this is what has happened.",
                "(every page) Northfold Joinery Ltd, registered in England",
            ]
        );
        assert!(list(&page, "shapes").iter().all(|shape| shape["repeat"] == true));
        assert!((51.0..=100.0).contains(&number(&page, "top")), "{}", page["top"]);
        assert!((number(&page, "bottom") - 749.75).abs() < 0.1, "{}", page["bottom"]);
    }
}

#[test]
fn the_browser_draws_all_letters_of_a_chinese_font_that_is_missing() {
    let chinese = "地址、电话：100元。";
    let codes: String = chinese.encode_utf16().map(|unit| format!("{unit:04X}")).collect();
    let mut reader = open(pdf(&[&format!("BT /F2 12 Tf 50 700 Td <{codes}> Tj ET\n")]));
    let Opened { page, drawing, .. } = reader.page(0, true).unwrap();
    assert_eq!(blocks(&page.unwrap()), [chinese]);
    let drawing = serde_json::to_value(drawing.unwrap().pieces).unwrap();
    let mut drawn = String::new();
    each_node(&drawing, &mut |tag, attributes| match tag {
        "text" => drawn += attributes["#"].as_str().unwrap(),
        "path" => panic!("a letter of another font: {attributes}"),
        _ => {}
    });
    assert_eq!(drawn, chinese);
}

/// Goes through all elements of a drawing, which are arrays with a name and attributes at the start.
fn each_node(value: &Value, f: &mut impl FnMut(&str, &Value)) {
    let Some(parts) = value.as_array() else { return };
    match &parts[..] {
        [Value::String(tag), attributes, children @ ..] => {
            f(tag, attributes);
            children.iter().for_each(|child| each_node(child, f));
        }
        others => others.iter().for_each(|other| each_node(other, f)),
    }
}

#[test]
fn accents_that_are_painted_on_their_own_belong_to_their_letter() {
    // In a line, as pieces of their own, and higher because of a large letter.
    let content = "BT /F1 10 Tf 50 700 Td [(voil`)500(a, la fen^)500(etre)]TJ 91 0 Td [(~)]TJ -1 0 Td [(no )]TJ \
        15 2.5 Td [(`)]TJ 0 -2.5 Td [(A `quoted` ~word)]TJ ET\n";
    let mut reader = open(pdf(&[content]));
    let Opened { page, drawing, .. } = reader.page(0, true).unwrap();
    let page = page.unwrap();
    assert_eq!(blocks(&page), ["voilà, la fenêtre ño À `quoted` ~word"]);
    // The line consists of everything on the page.
    let mut pieces = Vec::new();
    paragraphs(&page, &mut |paragraph| {
        pieces.extend(list(&list(&paragraph["original"], "lines")[0], "pieces").to_vec())
    });
    assert_eq!(pieces, (0..drawing.unwrap().pieces.len()).map(Value::from).collect::<Vec<_>>());
}

#[test]
fn a_font_whose_letters_are_drawings_can_be_used() {
    let mut reader = open(saved("variable-font"));
    let Opened { page, fonts, .. } = reader.page(0, false).unwrap();
    let mut families: Vec<&str> = fonts.iter().map(|font| font.family.as_str()).collect();
    families.sort_unstable();
    assert_eq!(families.len(), 3, "{families:?}");
    assert!(families.iter().all(|family| family.starts_with("Inter") && family.ends_with("(from PDF)")));
    assert!(fonts.iter().all(|font| reader.font(font.number).starts_with(b"OTTO")));
    let blocks = blocks(&page.unwrap());
    assert_eq!(blocks.join("\n"), "Closed on Monday / The workshop is closed on Monday. Orders are sent on Tuesday.");
}

#[test]
fn an_invoice_is_read_as_people_see_it() {
    let mut reader = open(saved("invoice"));
    let info = reader.info();
    assert_eq!((info.title.as_str(), info.language.as_str(), info.pages.len()), ("Invoice 2026-118", "en", 1));
    let page = reader.page(0, false).unwrap().page.unwrap();
    let expected = [
        "end: Unit 4, Mill Lane / end: Skipton BD23 1LP / end: hello@northfold.example",
        "Northfold Joinery",
        "Invoice / BILLED TO / Harbour Books Ltd / 14 Quay Street / Whitby YO21 3PU",
        "[Invoice number & end: 2026-118 ; Date & end: 4 December 2026 ; Due & end: 3 January 2027]",
        "Thank you for asking us to fit the new shelves in your shop. This invoice covers the|work that we finished \
         last week, as agreed in our offer from October.",
        "[Description & end: Quantity & end: Price & end: Amount ; \
         Oak shelves, oiled, 240 × 30 cm & end: 12 & end: 86.00 & end: 1,032.00 ; \
         Reading bench with a drawer below the seat and a back that folds down & end: 2 & end: 340.00 & end: 680.00 ; \
         Fitting, two days & end: 2 & end: 420.00 & end: 840.00]",
        "[Subtotal & end: 2,552.00 ; VAT 20% & end: 510.40 ; Total & end: £3,062.40]",
        "Please pay within 30 days and mention the invoice number. If something isn’t right|with the shelves, tell \
         us, and we’ll come by.",
        "(every page) Northfold Joinery Ltd, registered in England",
        "(every page) end: Account 1200 4471, sort code 00-00-00",
    ];
    assert_eq!(blocks(&page), expected);
}

/// Calls a function for every paragraph, also for those in tables.
fn paragraphs(value: &Value, f: &mut impl FnMut(&Value)) {
    match value {
        Value::Object(object) if object.contains_key("lineHeight") => f(value),
        Value::Object(object) => object.values().for_each(|value| paragraphs(value, f)),
        Value::Array(list) => list.iter().for_each(|value| paragraphs(value, f)),
        _ => {}
    }
}

/// The texts of a page with where they start and stand, from the top left corner.
fn places(page: &Value) -> Vec<(String, f64, f64)> {
    let mut places = Vec::new();
    for frame in list(page, "frames") {
        for paragraph in list(frame, "content") {
            let text: Vec<u16> = words(paragraph).encode_utf16().collect();
            for line in list(&paragraph["original"], "lines") {
                let (from, to) = (line["from"].as_u64().unwrap() as usize, line["to"].as_u64().unwrap() as usize);
                let line_text = String::from_utf16_lossy(&text[from..to]).trim().to_owned();
                places.push((line_text, number(frame, "x") + number(line, "x"), number(line, "y")));
            }
        }
    }
    places
}

#[test]
fn values_of_form_fields_are_part_of_the_page_even_if_the_file_has_no_picture_of_them() {
    let file = form(&[
        "<< /Subtype /Widget /FT /Tx /V (Jo Smith) /Rect [50 700 250 720] >>",
        "<< /Subtype /Widget /FT /Tx /V (120.00) /Q 2 /Rect [300 700 400 720] >>",
        "<< /Subtype /Widget /FT /Tx /V (2041) /Ff 16777216 /MaxLen 4 /Rect [49 600 151 620] >>",
        r"<< /Subtype /Widget /FT /Tx /V (12 Mill Lane\rSkipton BD23 1LP) /Ff 4096 /Rect [50 500 250 560] >>",
        "<< /Subtype /Widget /FT /Ch /V (gb) /Ff 131072 /Opt [[(fr) (France)] [(gb) (United Kingdom)]] /Rect [50 400 250 420] >>",
        "<< /Subtype /Widget /FT /Ch /V (Red) /Opt [(Blue) (Red)] /Rect [50 300 250 360] >>",
        "<< /Subtype /Widget /FT /Tx /V (Hidden) /F 2 /Rect [50 200 250 220] >>",
        "<< /Subtype /Widget /FT /Tx /Rect [50 100 250 120] /MK << /BC [1 0 0] >> >>",
        "<< /Subtype /Widget /FT /Btn /AS /Off /AP << /N << >> >> /Rect [300 100 312 112] /MK << /BC [1 0 0] >> >>",
    ]);
    let mut reader = open(file);
    let page = reader.page(0, false).unwrap().page.unwrap();
    let texts = places(&page);
    let find = |text: &str| {
        let place = texts.iter().find(|(other, ..)| other == text).unwrap_or_else(|| panic!("no {text} in {texts:?}"));
        (place.1.round(), place.2.round())
    };
    // All letters are 5 points wide. Text in the middle of a field stands 3.6 points below its centre.
    assert_eq!(find("Jo Smith"), (51.0, 94.0));
    assert_eq!(find("120.00"), (399.0 - 30.0, 94.0));
    assert_eq!(find("2"), (50.0 + 12.5 - 2.5, 194.0));
    assert_eq!(find("1"), (50.0 + 87.5 - 2.5, 194.0));
    let (first, second) = (find("12 Mill Lane"), find("Skipton BD23 1LP"));
    assert_eq!((first.0, second.0), (51.0, 51.0));
    assert!(first.1 > 240.0 && second.1 > first.1 + 10.0 && second.1 < 300.0, "{texts:?}");
    assert_eq!(find("United Kingdom").0, 51.0);
    assert_eq!((find("Blue").0, find("Red").0), (51.0, 51.0));
    assert!(!texts.iter().any(|(text, ..)| text == "Hidden"));
    // The frames around the empty field and the box to tick.
    let below: Vec<f64> = list(&page, "shapes")
        .iter()
        .filter(|shape| number(shape, "y") > 670.0)
        .map(|shape| number(shape, "x"))
        .collect();
    assert!(below.contains(&50.0) && below.contains(&300.0), "{:?}", page["shapes"]);
}

#[test]
fn pictures_of_form_fields_count_unless_the_form_says_otherwise() {
    let stored = |needs: bool| {
        let mut objects = objects(&[""]);
        let needs = if needs { "/NeedAppearances true" } else { "" };
        objects[0] = format!(
            "<< /Type /Catalog /Pages 2 0 R /AcroForm << /DA (/F1 10 Tf 0 g) {needs} /DR << /Font << /F1 3 0 R >> >> >> >>"
        );
        objects[4] = "<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Annots [<< /Subtype /Widget /FT /Tx /V (New) \
            /AP << /N 7 0 R >> /Rect [50 700 250 720] >>] >>"
            .to_owned();
        let look = "BT /F1 10 Tf 2 6 Td (Old) Tj ET";
        objects.push(format!(
            "<< /Subtype /Form /BBox [0 0 200 20] /Resources << /Font << /F1 3 0 R >> >> /Length {} >>\nstream\n{look}\nendstream",
            look.len()
        ));
        let page = open(file(&objects)).page(0, false).unwrap().page.unwrap();
        blocks(&page)
    };
    assert_eq!(stored(false), ["Old"]);
    assert_eq!(stored(true), ["New"]);
}

#[test]
fn form_fields_show_their_values_on_pages_that_stay_whole() {
    let mut objects = objects(&[&(text(50.0, 100.0, 10.0, "Name") + "/Missing Do\n")]);
    objects[0] =
        "<< /Type /Catalog /Pages 2 0 R /AcroForm << /DA (/F1 10 Tf 0 g) /DR << /Font << /F1 3 0 R >> >> >> >>"
            .to_owned();
    objects[1] = objects[1].replace("/Font <<", "/XObject << /Missing 7 0 R >> /Font <<");
    objects[4] = "<< /Type /Page /Parent 2 0 R /Contents 6 0 R \
        /Annots [<< /Subtype /Widget /FT /Tx /V (Jo Smith) /Rect [50 650 250 670] >>] >>"
        .to_owned();
    objects.push("<< /Length 10 >>".to_owned());
    // The editor only has the file that this writes.
    let mut reader = open(open(file(&objects)).save("w"));
    let Opened { page, drawing, .. } = reader.page(0, true).unwrap();
    assert!(page.is_none());
    let drawing = serde_json::to_value(drawing.unwrap().pieces).unwrap();
    // Letters are drawn in hundredths of a point.
    let mut starts = Vec::new();
    each_node(&drawing, &mut |_, attributes| {
        let place =
            attributes["d"].as_str().and_then(|path| path.strip_prefix('M')?.split_once('m')).map(|(place, _)| place);
        starts.extend(place.map(str::to_owned));
    });
    assert_eq!(starts, ["5000-10000", "5100-14360.5"]);
}

#[test]
fn a_file_is_signed_if_a_field_has_a_signature() {
    let is_signed = |field: &str| {
        let mut objects = objects(&[&text(50.0, 100.0, 10.0, "Contract")]);
        objects[0] = "<< /Type /Catalog /Pages 2 0 R /AcroForm << /Fields [7 0 R] >> >>".to_owned();
        // It can be in a group of fields.
        objects.push("<< /T (group) /Kids [8 0 R] >>".to_owned());
        objects.push(field.to_owned());
        open(file(&objects)).info().is_signed
    };
    assert!(is_signed("<< /T (signature) /FT /Sig /V << /Type /Sig /Filter /Adobe.PPKLite /Contents <00> >> >>"));
    assert!(!is_signed("<< /T (signature) /FT /Sig >>"));
    assert!(!is_signed("<< /T (name) /FT /Tx /V (Jo Smith) >>"));
}

#[test]
fn words_that_are_cut_off_are_not_on_the_page() {
    let cut = format!(
        "q 40 600 100 200 re W n\n{}{}Q\n",
        text(50.0, 100.0, 10.0, "This is seen"),
        text(300.0, 100.0, 10.0, "and this isn't"),
    );
    // Text that has no colour is only there for searching.
    let hidden = format!("3 Tr {}0 Tr\n", text(50.0, 200.0, 10.0, "Scanned words"));
    assert_eq!(
        blocks(&first_page(&(cut + &hidden + &text(50.0, 300.0, 10.0, "The end")))),
        ["This is seen", "The end"]
    );
}

#[test]
fn text_in_a_box_has_room_up_to_its_edge() {
    let content = framed(300.0, 80.0, 500.0, 200.0)
        + &lines(310.0, 100.0, 10.0, &["Bill to", "Harbour Books Ltd", "14 Quay Street"])
        + &text(50.0, 100.0, 10.0, "Invoice 2041");
    let page = first_page(&content);
    let boxed = list(&page, "frames").iter().find(|frame| number(frame, "x") > 290.0).unwrap();
    // On the right, there's as much space as on the left.
    assert_eq!((number(boxed, "x"), number(boxed, "width").round()), (310.0, 180.0));
}

#[test]
fn pages_that_do_not_say_their_size_are_letters() {
    let sizes = |entries: &str| {
        let mut objects = objects(&["", ""]);
        objects[1] = "<< /Type /Pages /Count 2 /Kids [5 0 R 7 0 R] >>".to_owned();
        objects[4] = format!("<< /Type /Page /Parent 2 0 R /Contents 6 0 R {entries} >>");
        let info = serde_json::to_value(open(file(&objects)).info()).unwrap();
        info["pages"].clone()
    };
    assert_eq!(sizes(""), serde_json::json!([[612.0, 792.0], [612.0, 792.0]]));
    assert_eq!(sizes("/CropBox [100 100 300 200]"), serde_json::json!([[200.0, 100.0], [612.0, 792.0]]));
    assert_eq!(sizes("/MediaBox [0 0 595.276 841.89]"), serde_json::json!([[595.28, 841.89], [612.0, 792.0]]));
    assert_eq!(sizes("/MediaBox [0 0 0 0]"), serde_json::json!([[612.0, 792.0], [612.0, 792.0]]));
}

#[test]
fn a_heading_in_a_table_can_be_aligned_in_another_way_than_what_is_below() {
    // The columns end at 200, 300 and 400.
    let mut content =
        framed(50.0, 60.0, 400.0, 80.0) + &text(55.0, 73.0, 10.0, "Item") + &text(205.0, 73.0, 10.0, "Class code");
    content += &text(342.5, 73.0, 10.0, "Sum");
    for (i, (item, code, sum)) in
        [("Shelf", "12", "80.00"), ("Table", "7", "1,240.00"), ("Lamp", "345", "9.50")].iter().enumerate()
    {
        let y = 80.0 + 20.0 * i as f64;
        content += &[framed(50.0, y, 400.0, y + 20.0), text(55.0, y + 13.0, 10.0, item)].concat();
        content += &text(250.0 - 2.5 * code.len() as f64, y + 13.0, 10.0, code);
        content += &text(395.0 - 5.0 * sum.len() as f64, y + 13.0, 10.0, sum);
    }
    content += &[rule(200.0, 60.0, 200.0, 140.0), rule(300.0, 60.0, 300.0, 140.0)].concat();
    let page = first_page(&content);
    assert_eq!(
        blocks(&page),
        ["[Item & Class code & center: Sum ; Shelf & center: 12 & end: 80.00 ; \
          Table & center: 7 & end: 1,240.00 ; Lamp & center: 345 & end: 9.50]"]
    );
}

#[test]
fn lines_are_never_much_lower_than_their_letters() {
    // Two texts that are almost on the same line, and small letters right above large ones.
    let content = framed(50.0, 60.0, 250.0, 120.0)
        + &rule(150.0, 60.0, 150.0, 120.0)
        + &text(55.0, 80.0, 14.0, "Total")
        + &text(155.0, 80.0, 14.0, "1,240.00")
        + &text(155.0, 84.0, 14.0, "EUR")
        + &text(155.0, 100.0, 10.0, "incl. tax");
    let page = first_page(&content);
    let mut heights = Vec::new();
    paragraphs(&page["frames"], &mut |paragraph| {
        let size = list(paragraph, "content").iter().map(|run| number(run, "size")).fold(0.0, f64::max);
        heights.push(number(paragraph, "lineHeight") / size);
    });
    assert!(heights.len() >= 4, "{page}");
    assert!(heights.iter().all(|height| *height > 0.8), "{heights:?}");
}

#[test]
fn rows_end_where_the_lines_between_the_columns_do() {
    // Three rows without lines between them, whose vertical lines are drawn row by row. In the last two, the first cell is
    // one, with its text in the middle.
    let walls = |x: &[f64], y0: f64, y1: f64| x.iter().map(|x| rule(*x, y0, *x, y1)).collect::<String>();
    let page = first_page(
        &[
            rule(50.0, 100.0, 450.0, 100.0),
            rule(50.0, 220.0, 450.0, 220.0),
            walls(&[50.0, 150.0, 350.0, 450.0], 100.0, 140.0),
            walls(&[50.0, 150.0, 350.0, 450.0], 140.0, 180.0),
            walls(&[50.0, 150.0, 350.0, 450.0], 180.0, 220.0),
            lines(55.0, 115.0, 10.0, &["Tea", "(green)"]),
            lines(155.0, 115.0, 10.0, &["From the hills", "in the north"]),
            text(355.0, 115.0, 10.0, "2.10"),
            text(55.0, 183.0, 10.0, "Coffee"),
            lines(155.0, 155.0, 10.0, &["Very dark, for people", "who sleep too much"]),
            text(355.0, 155.0, 10.0, "3.20"),
            text(155.0, 195.0, 10.0, "Light"),
            text(355.0, 195.0, 10.0, "3.40"),
        ]
        .concat(),
    );
    let table = &page["frames"][0]["content"][0];
    let rows = list(table, "rows");
    let places = rows.iter().map(|row| (number(&row["original"], "y"), number(&row["original"], "height")));
    assert_eq!(places.collect::<Vec<_>>(), [(100.0, 40.0), (140.0, 40.0), (180.0, 40.0)]);
    assert_eq!(
        blocks(&page),
        [
            "[Tea / (green) & From the hills / in the north & 2.10 ; Coffee & Very dark, for people / who sleep too much \
            & 3.20 ; Light & 3.40]"
        ]
    );
    assert_eq!(rows[1]["cells"][0]["rowspan"], 2);
    // Each line belongs to its row, only the last one to the whole table.
    let spans = list(&table["original"], "spans");
    assert_eq!((spans.len(), list(&spans[0], "shapes").len(), number(&spans[0], "height")), (1, 1, 120.0));
}

#[test]
fn lines_over_several_rows_say_which_these_are() {
    let page = first_page(
        &[
            framed(50.0, 100.0, 450.0, 180.0),
            rule(50.0, 120.0, 450.0, 120.0),
            rule(150.0, 140.0, 450.0, 140.0),
            rule(50.0, 160.0, 450.0, 160.0),
            rule(150.0, 100.0, 150.0, 180.0),
            rule(300.0, 120.0, 300.0, 160.0),
            text(55.0, 114.0, 10.0, "Room"),
            text(155.0, 114.0, 10.0, "Times"),
            text(55.0, 143.0, 10.0, "Kitchen"),
            text(155.0, 134.0, 10.0, "Monday"),
            text(305.0, 134.0, 10.0, "8:00"),
            text(155.0, 154.0, 10.0, "Friday"),
            text(305.0, 154.0, 10.0, "9:00"),
            text(55.0, 174.0, 10.0, "Garden"),
            text(155.0, 174.0, 10.0, "Always"),
        ]
        .concat(),
    );
    let table = &page["frames"][0]["content"][0];
    assert_eq!(blocks(&page), ["[Room & Times ; Kitchen & Monday & 8:00 ; Friday & 9:00 ; Garden & Always]"]);
    let spans = list(&table["original"], "spans").iter();
    let spans: Vec<(f64, f64)> = spans.map(|span| (number(span, "y"), number(span, "height"))).collect();
    // What is beside all rows, and the line between the days and the times.
    assert_eq!(spans, [(100.0, 80.0), (120.0, 40.0)]);
}

#[test]
fn text_of_a_table_in_a_cell_is_only_there_once() {
    let mut content = String::new();
    for i in 0..4 {
        let at = 60.0 + 60.0 * f64::from(i);
        content += &rule(50.0, at, 500.0, at);
        content += &rule(50.0 + 150.0 * f64::from(i), 60.0, 50.0 + 150.0 * f64::from(i), 240.0);
    }
    for (index, name) in ["one", "two", "three", "four", "", "six", "seven", "eight", "nine"].iter().enumerate() {
        content += &text(55.0 + 150.0 * (index % 3) as f64, 80.0 + 60.0 * (index / 3) as f64, 10.0, name);
    }
    // In the cell in the middle.
    for i in 0..3 {
        content += &rule(210.0, 130.0 + 20.0 * f64::from(i), 330.0, 130.0 + 20.0 * f64::from(i));
        content += &rule(210.0 + 60.0 * f64::from(i), 130.0, 210.0 + 60.0 * f64::from(i), 170.0);
    }
    for (index, name) in ["a1", "a2", "b1", "b2"].iter().enumerate() {
        content += &text(215.0 + 60.0 * (index % 2) as f64, 144.0 + 20.0 * (index / 2) as f64, 10.0, name);
    }
    let table = "[one & two & three ; four & a1 / a2 / b1 / b2 & six ; seven & eight & nine]";
    assert_eq!(blocks(&first_page(&content)), [table]);
}

#[test]
fn short_lines_are_not_wider_than_the_column_that_they_are_in() {
    // The first lines on the left have nothing next to them, but the paragraph below has.
    let left = [
        "The shelves for the shop and for the room above it",
        "have doors made of glass, and a light in each one,",
        "which can be turned on from the desk.",
    ];
    let content = text(50.0, 60.0, 10.0, "What we build")
        + &text(50.0, 72.0, 10.0, "First the shelves")
        + &lines(50.0, 84.0, 10.0, &left)
        + &lines(320.0, 90.0, 10.0, &["The wood comes from the hills around the town, and", "it dries for two years."]);
    let page = first_page(&content);
    let [column, beside] = list(&page, "frames") else { panic!("{page}") };
    assert_eq!(list(column, "content").len(), 3);
    assert!(number(column, "x") + number(column, "width") <= number(beside, "x"), "{page}");
}

#[test]
fn forms_that_contain_themselves_are_drawn_once() {
    let mut objects = objects(&["BT /F1 10 Tf 50 700 Td (Before) Tj ET /X Do"]);
    let resources = "<< /Font << /F1 3 0 R >> /XObject << /X 7 0 R >> >>";
    objects[4] = format!("<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Resources {resources} >>");
    let content = "BT /F1 10 Tf 50 600 Td (Once) Tj ET /X Do /X Do";
    objects.push(format!(
        "<< /Subtype /Form /BBox [0 0 600 800] /Length {} >>\nstream\n{content}\nendstream",
        content.len()
    ));
    let mut reader = open(file(&objects));
    let Opened { page, drawing, .. } = reader.page(0, true).unwrap();
    assert_eq!(blocks(&page.unwrap()), ["Before", "Once"]);
    assert!(drawing.is_some());
}

#[test]
fn a_page_stays_whole_if_its_pieces_would_be_far_too_long() {
    // Each piece has to say on its own what cuts it off, which is an outline with thousands of points here.
    let mut outline = "10 10 m 590 10 l 590 790 l\n".to_owned();
    (0..9000).for_each(|i| writeln!(outline, "{} {} l", 580.0 - 0.06 * i as f64, 780 + 7 * (i % 2)).unwrap());
    let is_apart = |rows: usize| {
        let words = (0..rows * 8).map(|i| text(20.0 + 70.0 * (i % 8) as f64, 40.0 + 7.0 * (i / 8) as f64, 5.0, "word"));
        let mut reader = open(pdf(&[&format!("q {outline} h W n\n{} Q", words.collect::<String>())]));
        let Opened { page, drawing, .. } = reader.page(0, true).unwrap();
        let drawing = serde_json::to_string(&drawing.unwrap().pieces).unwrap();
        assert!(drawing.matches('M').count() >= 4 * 8 * rows, "all letters are drawn");
        let file = String::from_utf8_lossy(&reader.save("p")).into_owned();
        assert_eq!(page.is_some(), file.contains("/Pieces"));
        page.is_some()
    };
    assert!(is_apart(10));
    assert!(!is_apart(100));
}

#[test]
fn links_lead_to_addresses_that_work() {
    let cases = [
        ("https://example.com/a?b=C", Some("https://example.com/a?b=C")),
        ("HTTP://EXAMPLE.COM/A", Some("http://EXAMPLE.COM/A")),
        ("WWW.example.com", Some("http://WWW.example.com")),
        ("Mailto:Jo@example.com", Some("mailto:Jo@example.com")),
        ("javascript:alert\\(1\\)", None),
        ("file:///C:/notes.txt", None),
        ("contract.pdf", None),
    ];
    let content: String = (0..cases.len()).map(|i| text(50.0, 60.0 + 50.0 * i as f64, 10.0, "Read more")).collect();
    let mut objects = objects(&[&content]);
    let links = cases.iter().enumerate().map(|(i, (address, _))| {
        let y = HEIGHT - 60.0 - 50.0 * i as f64;
        format!("<< /Subtype /Link /Rect [50 {} 95 {}] /A << /S /URI /URI ({address}) >> >>", y - 3.0, y + 9.0)
    });
    objects[4] = format!("<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Annots [{}] >>", links.collect::<String>());
    let page = open(file(&objects)).page(0, false).unwrap().page.unwrap();
    let mut found = Vec::new();
    paragraphs(&page, &mut |paragraph| {
        assert_eq!(words(paragraph), "Read more");
        found.push(paragraph["content"][0]["link"].as_str().map(str::to_owned));
    });
    assert_eq!(found, cases.map(|(_, link)| link.map(str::to_owned)));
}

#[test]
fn images_with_far_too_many_pixels_become_a_grey_area() {
    let drawn = |length: usize| {
        let mut objects = objects(&["q 300 0 0 200 50 500 cm /I Do Q"]);
        objects[4] =
            "<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Resources << /XObject << /I 7 0 R >> >> >>".to_owned();
        objects.push(format!(
            "<< /Subtype /Image /Width {length} /Height {length} /BitsPerComponent 8 /ColorSpace /DeviceGray \
             /Length 1 >>\nstream\n0\nendstream"
        ));
        let drawing = open(file(&objects)).page(0, true).unwrap().drawing.unwrap();
        (drawing.pictures.len(), serde_json::to_string(&drawing.pieces).unwrap())
    };
    assert_eq!(drawn(10).0, 1);
    let (pictures, pieces) = drawn(100_000);
    assert_eq!(pictures, 0);
    assert!(pieces.contains(r##""fill":"#d9d9d9""##), "{pieces}");
}

/// Changes a few things in a file. The same number always leads to the same changes.
fn damaged(file: &[u8], number: u64) -> Vec<u8> {
    let mut state = number.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
    let mut random = |below: usize| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 11) as usize % below
    };
    let mut file = file.to_vec();
    for _ in 0..=random(3) {
        let at = random(file.len());
        let end = (at + random(300)).min(file.len());
        // The next number, and whether it's that of another object.
        let digits = |from: usize| {
            let start = from + file[from..].iter().position(u8::is_ascii_digit)?;
            let length = file[start..].iter().position(|byte| !byte.is_ascii_digit())?;
            Some((start..start + length, file[start + length..].starts_with(b" 0 R")))
        };
        let value = match random(3) {
            0 => ["0", "-1", "65536", "2147483647", "4294967295", "0.00001", "1e30"][random(7)].as_bytes().to_vec(),
            _ => (1 + random(12)).to_string().into_bytes(),
        };
        match (random(5), digits(at)) {
            (0, _) => drop(file.drain(at..end)),
            (1, _) => {
                let copy = file[at..end].to_vec();
                file.splice(at..at, copy);
            }
            (2, _) => file[at] = random(256) as u8,
            (_, Some((place, is_object))) if is_object || random(2) == 0 => drop(file.splice(place, value)),
            _ => {}
        }
    }
    file
}

#[test]
fn damaged_files_do_no_harm() {
    let content = "q 100 0 0 50 50 700 cm /I Do Q /X Do 0.5 w 50 600 m 550 600 l S 50 500 500 60 re W n \
        BT /F1 12 Tf 14 TL 50 540 Td (Dear customer,) Tj T* [(thank) -250 (you)] TJ /F2 10 Tf <4e00> Tj ET";
    let mut objects = objects(&[content, &lines(50.0, 60.0, 10.0, &["1 First line", "2 Second line"])]);
    objects[0] = "<< /Type /Catalog /Pages 2 0 R /Lang (en) /AcroForm << /Fields [9 0 R] /DA (/F1 10 Tf 0 g) \
        /DR << /Font << /F1 3 0 R >> >> >> /OCProperties << /OCGs [10 0 R] /D << /OFF [10 0 R] >> >> >>"
        .to_owned();
    objects[4] = "<< /Type /Page /Parent 2 0 R /Contents 6 0 R /Annots [9 0 R 11 0 R] /Resources << \
        /Font << /F1 3 0 R /F2 4 0 R >> /XObject << /I 13 0 R /X 12 0 R >> >> >>"
        .to_owned();
    let look = "BT /F1 9 Tf 50 650 Td (Copy) Tj ET /G gs 300 640 40 20 re f";
    objects.extend([
        "<< /Subtype /Widget /FT /Tx /T (name) /V (Jo Smith) /Rect [50 400 250 420] /MK << /BC [1 0 0] >> >>".to_owned(),
        "<< /Type /OCG /Name (Notes) >>".to_owned(),
        "<< /Subtype /Link /Rect [50 530 200 550] /Dest [7 0 R /Fit] >>".to_owned(),
        format!(
            "<< /Subtype /Form /BBox [0 0 600 800] /Matrix [1 0 0 1 0 0] /OC 10 0 R /Resources << /Font << /F1 3 0 R >> \
             /ExtGState << /G << /ca 0.5 >> >> >> /Length {} >>\nstream\n{look}\nendstream",
            look.len()
        ),
        "<< /Subtype /Image /Width 4 /Height 2 /BitsPerComponent 8 /ColorSpace /DeviceGray /Length 8 >>\n\
         stream\n01234567\nendstream"
            .to_owned(),
    ]);
    let file = file(&objects);
    assert!(open(file.clone()).page(0, true).unwrap().page.is_some());
    let mut opened = 0;
    for number in 0..600 {
        let Ok(mut reader) = Reader::open(damaged(&file, number), "", "PDF", Vec::new()) else { continue };
        opened += 1;
        let count = reader.info().pages.len();
        for index in 0..count.min(3) {
            reader.page(index, true).unwrap();
        }
        // What the reader writes is never damaged.
        let mut again = open(reader.save("pp"));
        assert_eq!(again.info().pages.len(), count);
        again.draw_as_it_is(0);
    }
    assert!(opened > 400, "{opened}");
}
