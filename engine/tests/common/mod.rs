//! Fonts and templates for the tests.
#![allow(dead_code)]

use pdf_template_engine::editor::{Caret, Place, Step, Stepped, Story};
use pdf_template_engine::engine::Engine;
use serde_json::{Value, json};
use std::fs;

pub mod random;
#[allow(unused_imports)]
pub use random::paragraph;

pub fn read(path: &str) -> Vec<u8> {
    fs::read(format!("{}/../{path}", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

pub fn with_fonts() -> Engine {
    let mut engine = Engine::default();
    let fonts = ["Regular", "Bold", "Italic", "BoldItalic"].map(|style| format!("Carlito-{style}"));
    for font in fonts.iter().map(String::as_str).chain(["TemplateSymbols-Regular", "TemplateSymbols-Bold"]) {
        engine.add_font(read(&format!("packages/pdf-template-editor/fonts/{font}.ttf"))).unwrap();
    }
    for font in ["Tajawal-Regular.ttf", "NotoSansDevanagari-Regular.ttf", "SourceSansPro-Regular.otf"] {
        engine.add_font(read(&format!("parity/fonts/{font}"))).unwrap();
    }
    for image in ["logo.png", "hills.jpg"] {
        engine.add_image(Some(format!("images/{image}")), read(&format!("parity/images/{image}"))).unwrap();
    }
    engine
}

pub fn template(name: &str) -> Value {
    serde_json::from_slice(&read(&format!("parity/templates/{name}.json"))).unwrap()
}

/// A small template without header, footer and inputs.
pub fn simple(body: Value) -> Value {
    let mut t = template("invoice");
    for (key, value) in [("header", json!([])), ("footer", json!([])), ("inputs", json!([])), ("sample", json!({}))] {
        t[key] = value;
    }
    t["body"] = body;
    t["version"] = json!(6);
    t
}

/// What the editor draws on a page.
pub fn page(engine: &mut Engine, page: usize) -> Value {
    serde_json::from_str(&engine.editor_page(page, false).unwrap()).unwrap()
}

/// The stories in the order of their numbers, and where they are in a template.
pub const STORIES: [(Story, &str); 7] = [
    (Story::Body, "/body"),
    (Story::Header, "/header"),
    (Story::Footer, "/footer"),
    (Story::FirstHeader, "/firstPage/header"),
    (Story::FirstFooter, "/firstPage/footer"),
    (Story::EvenHeader, "/evenPages/header"),
    (Story::EvenFooter, "/evenPages/footer"),
];

pub fn story(number: &Value) -> Story {
    STORIES[number.as_u64().unwrap() as usize].0
}

/// What to draw for one of the lines in [`page`].
pub fn line(engine: &mut Engine, page: usize, item: &Value) -> Value {
    let number = |key: &str| item[key].as_u64().unwrap() as usize;
    let drawn = engine.editor_line(story(&item["story"]), page, number("paragraph"), number("line")).unwrap();
    serde_json::from_str(&drawn).unwrap()
}

/// Everything on all pages, without the numbers that only tell lines apart.
pub fn picture(engine: &mut Engine, pages: usize) -> Vec<Value> {
    (0..pages)
        .map(|p| {
            let mut content = page(engine, p);
            for layer in content["layers"].as_array_mut().unwrap() {
                for item in layer["text"].as_array_mut().unwrap() {
                    let drawn = line(engine, p, item);
                    assert_ne!(drawn, Value::Null);
                    item["drawn"] = drawn;
                    item.as_object_mut().unwrap().remove("id");
                }
            }
            content
        })
        .collect()
}

pub fn caret(engine: &mut Engine, page: usize, place: Place) -> Caret {
    engine.editor_caret(Story::Body, page, place).unwrap().unwrap()
}

/// Presses a key until the cursor stays where it is.
pub fn walk(engine: &mut Engine, start: Place, page: usize, step: Step) -> Vec<Stepped> {
    let mut walked = vec![Stepped { place: start, page, goal: 0.0 }];
    let mut goal = None;
    loop {
        let last = walked[walked.len() - 1];
        let Some(next) = engine.editor_step(Story::Body, last.page, last.place, step, goal).unwrap() else { break };
        if matches!(step, Step::Up | Step::Down) {
            goal = Some(next.goal);
        }
        assert_ne!(next.place, last.place, "{step:?} gets stuck");
        walked.push(next);
        assert!(walked.len() < 100_000);
    }
    walked
}

/// Every place in the body, or in a text box if it starts in one. In an Arabic paragraph the way forward is to the left.
pub fn every_place(engine: &mut Engine, start: Place) -> Vec<Stepped> {
    let page = caret(engine, 0, start).page;
    let mut places = vec![Stepped { place: start, page, goal: 0.0 }];
    loop {
        let last = places[places.len() - 1];
        let step = if caret(engine, last.page, last.place).rtl { Step::Left } else { Step::Right };
        let Some(next) = engine.editor_step(Story::Body, last.page, last.place, step, None).unwrap() else { break };
        places.push(next);
        assert!(places.len() < 100_000, "{:?}", &places[places.len() - 12..]);
    }
    places
}
