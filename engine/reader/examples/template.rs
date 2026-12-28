//! Makes templates out of a PDF and generates a PDF from each: with all pages as they are, and with all of them in pieces.
//! Also opens the second one in an editing session. In both, everything has to be where it was in the PDF.
//! Usage: template <file.pdf> <whole.pdf> <pieces.pdf>. With JSON=<file>, it also writes the
//! template's text, and with SAVE=<file> all of the template.

use pdf_template_engine::editor::Story;
use pdf_template_engine::engine::Engine;
use pdf_template_reader::reader::Reader;
use serde_json::{Map, Value, json};
use std::time::Instant;

const FAMILIES: [&str; 5] = ["Carlito", "Caladea", "LiberationSans", "LiberationSerif", "LiberationMono"];
const SOURCE: &str = "pdf/original.pdf";

fn main() {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    let [from, whole, pieces] = &paths[..] else { panic!("usage: template <file.pdf> <whole.pdf> <pieces.pdf>") };
    let families = ["Carlito", "Caladea", "Liberation Sans", "Liberation Serif", "Liberation Mono"];
    let start = Instant::now();
    let file = std::fs::read(from).unwrap();
    let mut reader = match Reader::open(file, "", "original", families.map(str::to_owned).to_vec()) {
        Ok(reader) => reader,
        Err(error) => {
            println!("{}", json!({ "error": error.message }));
            return;
        }
    };
    let sizes = reader.info().pages;
    let open_ms = start.elapsed().as_millis();
    let start = Instant::now();
    let mut engine = Engine::default();
    for family in FAMILIES {
        for look in ["Regular", "Bold", "Italic", "BoldItalic"] {
            let folder = concat!(env!("CARGO_MANIFEST_DIR"), "/../../packages/pdf-template-editor/fonts");
            engine.add_font(std::fs::read(format!("{folder}/{family}-{look}.ttf")).unwrap()).unwrap();
        }
    }
    let (mut in_pieces, mut substitutes, mut forms, mut failed) = (Vec::new(), Map::new(), String::new(), 0);
    for (index, size) in sizes.iter().enumerate() {
        let opened = reader.page(index, true).unwrap();
        for font in &opened.fonts {
            engine.add_font(reader.font(font.number).to_vec()).unwrap();
            substitutes.insert(font.family.clone(), json!(font.similar));
        }
        forms.push(if opened.page.is_some() { 'p' } else { 'w' });
        failed += usize::from(opened.page.is_none());
        let mut page = opened.page.unwrap_or_else(|| plain(*size, index));
        page["source"] = json!(SOURCE);
        page["page"] = json!(index);
        in_pieces.push(page);
    }
    let apart_ms = start.elapsed().as_millis();
    let as_they_are = sizes.iter().enumerate().map(|(index, size)| plain(*size, index));
    let mut ms = Vec::new();
    let mut last = String::new();
    for (pages, forms, to) in [(as_they_are.collect(), "", whole), (in_pieces, &*forms, pieces)] {
        let start = Instant::now();
        engine.add_pdf(SOURCE.to_owned(), reader.save(forms)).unwrap();
        let saved = start.elapsed().as_millis();
        let document = written(&template(pages, &substitutes));
        if let Ok(path) = std::env::var("JSON") {
            std::fs::write(path, &document).unwrap();
        }
        last.clone_from(&document);
        let pdf =
            engine.open_document(document).and_then(|()| engine.render("{}", r#"{"date":"2026-01-01T00:00:00Z"}"#));
        match pdf {
            Ok(pdf) => std::fs::write(to, pdf).unwrap(),
            Err(error) => panic!("{error}"),
        }
        if let Ok(path) = std::env::var("SAVE") {
            std::fs::write(path, engine.save_file().unwrap()).unwrap();
        }
        ms.push((saved, start.elapsed().as_millis() - saved));
    }
    let is_same_from_file =
        is_same_from_file(&mut engine, &last) && is_same_from_file(&mut engine, &without_half(&last));
    let start = Instant::now();
    let count = engine.editor_open(&last, false).unwrap();
    let edit_ms = start.elapsed().as_millis();
    let mut moved = Vec::new();
    for index in 0..count {
        let page: Value = serde_json::from_str(&engine.editor_page(index, false).unwrap()).unwrap();
        for run in page["pdf"]["pieces"].as_array().into_iter().flatten() {
            if run[3] != 0.0 || run[4] != 0.0 {
                moved.push(json!([index, run]));
            }
        }
    }
    // What happens for every key that somebody presses.
    let body: Value = serde_json::from_str(&last).unwrap();
    let slowest = body["body"].as_array().into_iter().flatten().enumerate().map(|(index, page)| {
        let page = written(&json!([page]));
        let start = Instant::now();
        engine.editor_splice(Story::Body, index, 1, &page).unwrap();
        engine.editor_page(index, false).unwrap();
        (start.elapsed().as_micros() as f64 / 1000.0, index, page.len())
    });
    let slowest = slowest.max_by(|a, b| a.0.total_cmp(&b.0));
    println!(
        "{}",
        json!({
            "pages": sizes.len(), "failed": failed, "atoms": 0, "open_ms": open_ms, "apart_ms": apart_ms,
            "save_ms": ms[1].0, "render_ms": ms[1].1, "edit_ms": edit_ms, "edited": count, "moved": moved,
            "slowest": slowest, "same_from_file": is_same_from_file
        })
    );
}

/// Whether a template makes the same PDF after it was saved, although the file only has what the template uses.
fn is_same_from_file(engine: &mut Engine, document: &str) -> bool {
    let options = r#"{"date":"2026-01-01T00:00:00Z"}"#;
    engine.open_document(document.to_owned()).unwrap();
    let file = engine.save_file().unwrap();
    let mut other = Engine::default();
    other.open_file(&file).unwrap();
    let (first, second) = (engine.render("{}", options).unwrap(), other.render("{}", options).unwrap());
    if let Ok(folder) =
        std::env::var("DIFFERENT").map_err(|_| ()).and_then(|path| if first == second { Err(()) } else { Ok(path) })
    {
        std::fs::write(format!("{folder}/first.pdf"), &first).unwrap();
        std::fs::write(format!("{folder}/second.pdf"), &second).unwrap();
    }
    first == second && other.save_file().unwrap() == file
}

/// The template without every second page, and without every second text and shape on the others.
fn without_half(document: &str) -> String {
    let half = |list: &mut Value| {
        let list = list.as_array_mut().unwrap();
        let kept = list.drain(..).step_by(2).collect();
        *list = kept;
    };
    let mut document: Value = serde_json::from_str(document).unwrap();
    half(&mut document["body"]);
    for page in document["body"].as_array_mut().unwrap() {
        for part in ["frames", "shapes"] {
            page.get_mut(part).into_iter().for_each(half);
        }
    }
    written(&document)
}

/// Writes JSON as the editor does, with the type of each block first.
fn written(value: &Value) -> String {
    match value {
        Value::Array(list) => format!("[{}]", list.iter().map(written).collect::<Vec<_>>().join(",")),
        Value::Object(fields) => {
            let (kind, others): (Vec<_>, Vec<_>) = fields.iter().partition(|(name, _)| *name == "type");
            let fields = kind.into_iter().chain(others).map(|(name, value)| format!("{name:?}:{}", written(value)));
            format!("{{{}}}", fields.collect::<Vec<_>>().join(","))
        }
        other => other.to_string(),
    }
}

/// A page that stays as it is.
fn plain([width, height]: [f64; 2], index: usize) -> Value {
    json!({ "type": "pdf-page", "source": SOURCE, "page": index, "width": width, "height": height })
}

fn template(pages: Vec<Value>, substitutes: &Map<String, Value>) -> Value {
    let style = json!({ "name": "Normal", "font": "Carlito", "size": 11, "color": "#000000", "lineSpacing": 1 });
    let mut from_pdf = style.clone();
    from_pdf["name"] = json!("Text from a PDF");
    json!({
        "format": "pdf-template", "version": 3,
        "styles": { "normal": style, "pdf": from_pdf },
        "fontSubstitutes": substitutes,
        "body": pages,
    })
}
