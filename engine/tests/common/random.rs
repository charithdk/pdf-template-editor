//! Documents with a bit of everything, for tests that must hold for any of them.
#![allow(dead_code)]

use serde_json::{Value, json};

pub fn paragraph(text: &str) -> Value {
    json!({ "type": "paragraph", "content": [{ "text": text }] })
}

pub fn heading(text: &str) -> Value {
    json!({ "type": "paragraph", "style": "heading1", "content": [{ "text": text }] })
}

/// The inputs that [`Dice::with_inputs`] uses, and that [`Dice::data`] has values for.
pub fn inputs() -> Value {
    json!([
        { "name": "word", "type": "text" },
        { "name": "flag", "type": "boolean" },
        { "name": "count", "type": "number" },
        { "name": "photo", "type": "image" },
        { "name": "orders", "type": "list", "fields": [
            { "name": "word", "type": "text" },
            { "name": "flag", "type": "boolean" },
            { "name": "items", "type": "list", "fields": [{ "name": "word", "type": "text" }, { "name": "count", "type": "number" }] }
        ] },
        { "name": "days", "type": "list", "fields": [{ "name": "word", "type": "text" }] }
    ])
}

/// Inputs of each type, first those outside of lists.
const TEXTS: [&str; 4] = ["word", "orders.word", "orders.items.word", "days.word"];
const FLAGS: [&str; 2] = ["flag", "orders.flag"];
const COUNTS: [&str; 2] = ["count", "orders.items.count"];
const LISTS: [&str; 3] = ["orders", "orders.items", "days"];

/// The lists that something repeats for, together with those that are repeated around it.
fn with_list(lists: &[&'static str], list: &'static str) -> Vec<&'static str> {
    let outer = LISTS.into_iter().filter(|outer| list.starts_with(&format!("{outer}.")) && !lists.contains(outer));
    lists.iter().copied().chain(outer).chain([list]).collect()
}

/// Numbers that look random but are the same in every run.
pub struct Dice(pub u64);

impl Dice {
    pub fn roll(&mut self, sides: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) % sides
    }

    fn text(&mut self, words: u64) -> String {
        let count = self.roll(words + 1);
        (0..count)
            .map(|_| ["a", "word", "sentence", "\n", "incomprehensibilities", "\t"][self.roll(6) as usize])
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn one_of(&mut self, choices: &[Value]) -> Value {
        choices[self.roll(choices.len() as u64) as usize].clone()
    }

    pub fn paragraph(&mut self, words: u64) -> Value {
        let mut p = paragraph(&self.text(words));
        if self.roll(4) == 0 {
            let kind = self.one_of(&[json!("bullet"), json!("number"), json!("plain")]);
            p["list"] = json!({ "type": kind, "level": self.roll(3) });
        }
        if self.roll(8) == 0 {
            p["indent"] =
                json!({ "start": self.roll(80), "end": self.roll(80), "firstLine": self.roll(80) as i64 - 40 });
        }
        if self.roll(8) == 0 {
            let (width, height) = (1 + self.roll(300), 1 + self.roll(600));
            let image = json!({ "image": { "source": "images/a.png", "width": width, "height": height } });
            p["content"].as_array_mut().unwrap().push(image);
        }
        if self.roll(8) == 0 {
            let content = p["content"].as_array_mut().unwrap();
            content.insert(self.roll(2) as usize, json!({ "formField": self.field() }));
        }
        p
    }

    /// A field with a name of its own.
    pub fn field(&mut self) -> Value {
        let kind = ["text", "checkbox", "radio", "dropdown", "signature"][self.roll(5) as usize];
        let (width, height) = (8 + self.roll(200), 8 + self.roll(40));
        let name = format!("{}{}", ["a.", ""][self.roll(2) as usize], self.roll(1 << 32));
        let mut field = json!({ "kind": kind, "name": name, "width": width, "height": height });
        if self.roll(2) == 0 {
            field["border"] = json!({ "color": "#808080", "width": self.roll(3) });
        }
        match kind {
            "text" => field["multiline"] = json!(self.roll(2) == 0),
            "radio" => field["option"] = json!("one"),
            "dropdown" => {
                field["editable"] = json!(true);
                field["options"] = json!([{ "text": "Ada", "value": "a" }, "two words", "c"]);
            }
            _ => {}
        }
        match kind {
            "text" | "dropdown" => field["value"] = json!(self.text(4)),
            "checkbox" | "radio" => field["checked"] = json!(self.roll(2) == 0),
            _ => {}
        }
        field
    }

    /// A few paragraphs, or none.
    pub fn paragraphs(&mut self, words: u64) -> Vec<Value> {
        (0..self.roll(3)).map(|_| self.paragraph(words)).collect()
    }

    /// Cells of random sizes that fill the table without gaps.
    pub fn table(&mut self) -> Value {
        let columns = 1 + self.roll(4) as usize;
        let count = 1 + self.roll(7) as usize;
        let header_rows = self.roll(3).min(count as u64) as usize;
        let words = [4, 30, 150][self.roll(3) as usize];
        let mut taken = vec![vec![false; columns]; count];
        let mut rows = Vec::new();
        for r in 0..count {
            let mut cells = Vec::new();
            for c in 0..columns {
                if taken[r][c] {
                    continue;
                }
                let free = (c..columns).take_while(|c| !taken[r][*c]).count() as u64;
                let colspan = if self.roll(4) == 0 { 1 + self.roll(free) as usize } else { 1 };
                let below = if r < header_rows { header_rows - r } else { count - r } as u64;
                let rowspan = if self.roll(3) == 0 { 1 + self.roll(below) as usize } else { 1 };
                taken[r..r + rowspan].iter_mut().for_each(|row| row[c..c + colspan].fill(true));
                let align = self.one_of(&[json!("top"), json!("middle"), json!("bottom")]);
                cells.push(json!({ "colspan": colspan, "rowspan": rowspan, "verticalAlign": align, "background": "#EEEEEE", "content": self.paragraphs(words) }));
            }
            rows.push(json!({ "cells": cells }));
        }
        json!({ "type": "table", "columns": vec![1; columns], "headerRows": header_rows, "borders": "grid", "rows": rows })
    }

    fn placement(&mut self) -> Value {
        let wrap =
            self.one_of(&[json!("square"), json!("square"), json!("top-bottom"), json!("behind"), json!("front")]);
        let (x, y) = (self.roll(200) as i64 - 20, self.roll(60));
        json!({ "wrap": wrap, "x": x, "y": y, "origin": self.one_of(&[json!("text"), json!("text"), json!("page")]) })
    }

    pub fn object(&mut self) -> Value {
        let (width, height) = (10 + self.roll(200), 10 + self.roll(200));
        let mut object = match self.roll(5) {
            0 | 1 => json!({ "type": "image", "source": "images/a.png", "width": width, "height": height }),
            2 | 3 => {
                let shape = self.one_of(&[json!("rectangle"), json!("ellipse"), json!("triangle")]);
                json!({ "type": "shape", "shape": shape, "width": width, "height": height, "content": self.paragraphs(8) })
            }
            _ => {
                let mut field = self.field();
                field["type"] = json!("form-field");
                field
            }
        };
        if self.roll(4) > 0 {
            object["placement"] = self.placement();
        }
        object
    }

    pub fn body(&mut self) -> Vec<Value> {
        (0..1 + self.roll(9))
            .map(|_| match self.roll(8) {
                0 => heading(&self.text(6)),
                1 => json!({ "type": "page-break" }),
                2 | 3 => self.table(),
                4 | 5 => self.object(),
                _ => self.paragraph(80),
            })
            .collect()
    }

    /// A header or footer with a page number in it, or none.
    pub fn furniture(&mut self) -> Vec<Value> {
        let number = json!({ "field": self.one_of(&[json!("page-number"), json!("page-count")]) });
        (0..self.roll(3)).map(|_| json!({ "type": "paragraph", "content": [{ "text": "Page " }, number] })).collect()
    }

    /// A list that can still repeat in something that repeats for others.
    fn list(&mut self, lists: &[&str]) -> Option<&'static str> {
        let free: Vec<_> = LISTS.into_iter().filter(|list| !lists.contains(list)).collect();
        (!free.is_empty()).then(|| free[self.roll(free.len() as u64) as usize])
    }

    /// One of these inputs that has a value where something repeats for these lists.
    fn input(&mut self, names: &[&'static str], lists: &[&str]) -> &'static str {
        let has_value = |name: &&str| name.rsplit_once('.').is_none_or(|(list, _)| lists.contains(&list));
        let usable: Vec<_> = names.iter().copied().filter(has_value).collect();
        usable[self.roll(usable.len() as u64) as usize]
    }

    fn condition(&mut self, lists: &[&str]) -> Value {
        let mut test = || match self.roll(4) {
            0 => json!({ "input": self.input(&TEXTS, lists), "is": self.one_of(&[json!("given"), json!("missing")]) }),
            1 => json!({ "input": self.input(&COUNTS, lists), "is": "more-than", "value": self.roll(9) }),
            _ => json!({ "input": self.input(&FLAGS, lists), "is": self.one_of(&[json!("yes"), json!("no")]) }),
        };
        let tests = [test(), test()];
        match self.roll(3) {
            0 => json!({ "all": tests }),
            1 => json!({ "any": tests }),
            _ => json!({ "all": tests[..1] }),
        }
    }

    /// Lets some of the blocks repeat for lists.
    pub fn in_sections(&mut self, blocks: &[Value], lists: &[&'static str]) -> Vec<Value> {
        let mut rest = blocks;
        let mut all = Vec::new();
        while let Some((first, others)) = rest.split_first() {
            let Some(list) = self.list(lists).filter(|_| self.roll(5) == 0) else {
                all.push(first.clone());
                rest = others;
                continue;
            };
            let count = 1 + self.roll(rest.len().min(4) as u64) as usize;
            let inner = with_list(lists, list);
            let content = self.in_sections(&rest[..count], &inner);
            let mut section =
                json!({ "type": "section", "repeat": list, "newPage": self.roll(5) == 0, "content": content });
            if self.roll(3) == 0 {
                section["when"] = self.condition(&inner);
            }
            all.push(section);
            rest = &rest[count..];
        }
        all
    }

    /// Puts inputs into the blocks, lets rows of tables repeat, and gives some of everything a condition.
    pub fn with_inputs(&mut self, blocks: &mut [Value], lists: &[&'static str]) {
        for block in blocks {
            if block["type"] == "section" {
                let list = LISTS.into_iter().find(|list| block["repeat"] == *list).unwrap();
                self.with_inputs(block["content"].as_array_mut().unwrap(), &with_list(lists, list));
                continue;
            }
            if self.roll(5) == 0 {
                block["when"] = self.condition(lists);
            }
            if block["type"] == "image" && self.roll(2) == 0 {
                block["source"].take();
                block["variable"] = json!("photo");
            }
            if block["type"] == "image" || block["type"] == "shape" {
                block["alt"] = self.words(lists);
            }
            match block["type"].as_str().unwrap() {
                "paragraph" => self.pieces(block["content"].as_array_mut().unwrap(), lists),
                "shape" => self.with_inputs(block["content"].as_array_mut().unwrap(), lists),
                "table" => self.rows(block, lists),
                "form-field" => self.field_with_inputs(block, lists),
                _ => {}
            }
        }
    }

    fn pieces(&mut self, content: &mut Vec<Value>, lists: &[&str]) {
        for _ in 0..self.roll(3) {
            let piece = match self.roll(9) {
                0 => json!({ "text": self.text(3) }),
                7 | 8 => json!({ "formField": self.field() }),
                1 | 2 if !lists.is_empty() => json!({ "field": "entry-number" }),
                3 => json!({ "variable": self.input(&FLAGS, lists) }),
                4 => json!({ "variable": self.input(&COUNTS, lists) }),
                _ => json!({ "variable": self.input(&TEXTS, lists) }),
            };
            content.insert(self.roll(content.len() as u64 + 1) as usize, piece);
        }
        for piece in content {
            piece["bold"] = json!(self.roll(4) == 0);
            if !piece["formField"].is_null() {
                self.field_with_inputs(&mut piece["formField"], lists);
            }
            if self.roll(6) == 0 {
                piece["when"] = self.condition(lists);
            }
        }
    }

    /// Text with an input in it.
    fn words(&mut self, lists: &[&str]) -> Value {
        json!([{ "text": self.text(2) }, { "variable": self.input(&TEXTS, lists) }])
    }

    fn field_with_inputs(&mut self, field: &mut Value, lists: &[&str]) {
        field["label"] = self.words(lists);
        for (key, value) in [("value", self.words(lists)), ("checked", self.condition(lists))] {
            if !field[key].is_null() {
                field[key] = value;
            }
        }
    }

    fn rows(&mut self, table: &mut Value, lists: &[&'static str]) {
        let heading = table["headerRows"].as_u64().unwrap() as usize;
        let rows = table["rows"].as_array_mut().unwrap();
        let mut from = 0;
        while from < rows.len() {
            // Rows that a cell reaches across stay together.
            let mut to = from + 1;
            let mut row = from;
            while row < to {
                let cells = rows[row]["cells"].as_array().unwrap();
                let reach = cells.iter().map(|cell| cell["rowspan"].as_u64().unwrap() as usize).max().unwrap_or(1);
                to = to.max(row + reach);
                row += 1;
            }
            let list = self.list(lists).filter(|_| from >= heading && self.roll(3) == 0);
            let inner = list.map_or(lists.to_vec(), |list| with_list(lists, list));
            let is_sometimes_there = self.roll(if list.is_some() { 2 } else { 4 }) == 0;
            let when = if is_sometimes_there { self.condition(&inner) } else { Value::Null };
            for row in &mut rows[from..to] {
                row["repeat"] = json!(list);
                row["when"] = when.clone();
                for cell in row["cells"].as_array_mut().unwrap() {
                    self.with_inputs(cell["content"].as_array_mut().unwrap(), &inner);
                }
            }
            from = to;
        }
    }

    /// Values for [`inputs`]. Some are missing.
    pub fn data(&mut self) -> Value {
        json!({
            "word": self.value(),
            "flag": self.flag(),
            "count": self.count(),
            "photo": self.one_of(&[json!("images/logo.png"), json!("images/hills.jpg")]),
            "orders": self.entries(|dice| json!({
                "word": dice.value(),
                "flag": dice.flag(),
                "items": dice.entries(|dice| json!({ "word": dice.value(), "count": dice.count() }))
            })),
            "days": self.entries(|dice| json!({ "word": dice.value() }))
        })
    }

    fn entries(&mut self, entry: fn(&mut Dice) -> Value) -> Value {
        (0..self.roll(4)).map(|_| entry(self)).collect()
    }

    fn value(&mut self) -> Value {
        self.one_of(&[json!("Ada"), json!("two words"), json!("a\nb"), json!(""), Value::Null])
    }

    fn flag(&mut self) -> Value {
        self.one_of(&[json!(true), json!(false), Value::Null])
    }

    fn count(&mut self) -> Value {
        if self.roll(4) == 0 { Value::Null } else { json!(self.roll(12)) }
    }
}
