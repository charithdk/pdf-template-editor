//! A template with all kinds of inputs gives the same PDF as a document in which somebody wrote everything out.

use serde_json::{Value, json};

mod common;
use common::random::{Dice, inputs};
use common::{simple, with_fonts};

/// Writes down what a template says with some data, without inputs, conditions and anything that repeats.
struct Writer<'a> {
    data: &'a Value,
}

/// An entry of a list that something repeats for.
#[derive(Clone, Copy)]
struct Entry<'a> {
    list: &'a str,
    value: &'a Value,
    /// Its place in the list, counted from 1.
    index: usize,
    /// How many are shown up to this one.
    number: usize,
}

type Entries<'a> = Vec<Entry<'a>>;

impl<'a> Writer<'a> {
    fn blocks(&self, blocks: &'a Value, around: &Entries<'a>) -> Vec<Value> {
        let mut written = Vec::new();
        self.go_on(&mut written, blocks, around);
        written
    }

    fn go_on(&self, written: &mut Vec<Value>, blocks: &'a Value, around: &Entries<'a>) {
        for block in blocks.as_array().unwrap() {
            if block["type"] != "section" {
                written.extend(self.block(block, around));
                continue;
            }
            let mut count = 0;
            for mut around in self.entries(&self.lists(block, around), around) {
                set_number(&mut around, count + 1);
                if self.is_shown(block, &around) {
                    count += 1;
                    let is_at_break = written.last().is_some_and(|last| last["type"] == "page-break");
                    if block["newPage"] == true && count > 1 && !is_at_break {
                        written.push(json!({ "type": "page-break" }));
                    }
                    self.go_on(written, &block["content"], &around);
                }
            }
        }
    }

    /// What somebody would write for a block, if anything.
    fn block(&self, block: &'a Value, around: &Entries<'a>) -> Option<Value> {
        if !self.is_shown(block, around) {
            return None;
        }
        let mut written = without(block, &["when"]);
        if block["type"] == "image" && block["variable"] == "photo" {
            written = without(&written, &["variable"]);
            written["source"] = self.data["photo"].clone();
            written["fit"] = json!("contain");
        }
        if !block["alt"].is_null() {
            written["alt"] = self.words(&block["alt"], around);
        }
        let content = &block["content"];
        match block["type"].as_str().unwrap() {
            "paragraph" => {
                let pieces = content.as_array().unwrap();
                let shown: Vec<_> = pieces.iter().filter(|piece| self.is_shown(piece, around)).collect();
                // Inputs stay, even if they are empty.
                let is_blank = |piece: &&Value| piece["text"].as_str().is_some_and(|text| text.trim().is_empty());
                if shown.len() < pieces.len() && shown.iter().all(is_blank) {
                    return None;
                }
                written["content"] = shown.into_iter().map(|piece| self.piece(piece, around)).collect();
            }
            "shape" => written["content"] = json!(self.blocks(content, around)),
            "table" => {
                let (heading, others) =
                    block["rows"].as_array().unwrap().split_at(block["headerRows"].as_u64().unwrap() as usize);
                let mut rows = self.rows(heading, around);
                written["headerRows"] = json!(rows.len());
                rows.extend(self.rows(others, around));
                written["rows"] = json!(rows);
            }
            "form-field" => written = self.field(&written, block, around),
            _ => {}
        }
        Some(written)
    }

    fn words(&self, words: &'a Value, around: &Entries<'a>) -> Value {
        let texts = words.as_array().unwrap().iter().map(|part| match part["variable"].as_str() {
            Some(name) => self.value(name, around).as_str().unwrap_or_default(),
            None => part["text"].as_str().unwrap(),
        });
        json!(texts.collect::<String>())
    }

    /// Each entry of a list has a field of its own, with the entry's place in the list in its name.
    fn field(&self, written: &Value, field: &'a Value, around: &Entries<'a>) -> Value {
        let mut written = written.clone();
        let entries: String = around.iter().map(|entry| format!(".{}", entry.index)).collect();
        written["name"] = json!(field["name"].as_str().unwrap().to_string() + &entries);
        for key in ["label", "value"].into_iter().filter(|key| !field[key].is_null()) {
            written[key] = self.words(&field[key], around);
        }
        if !field["checked"].is_null() {
            written["checked"] = json!(self.is_met(&field["checked"], around));
        }
        written
    }

    fn piece(&self, piece: &'a Value, around: &Entries<'a>) -> Value {
        let mut written = without(piece, &["when", "variable", "field"]);
        if let Some(name) = piece["variable"].as_str() {
            written["text"] = json!(match self.value(name, around) {
                Value::String(text) => text.clone(),
                Value::Bool(is_yes) => (if *is_yes { "Yes" } else { "No" }).to_string(),
                Value::Number(number) => number.to_string(),
                _ => String::new(),
            });
        } else if piece["field"] == "entry-number" {
            written["text"] = json!(around.last().unwrap().number.to_string());
        } else if !piece["formField"].is_null() {
            written["formField"] = self.field(&piece["formField"], &piece["formField"], around);
        }
        written
    }

    fn rows(&self, rows: &'a [Value], around: &Entries<'a>) -> Vec<Value> {
        let mut written = Vec::new();
        let mut from = 0;
        while from < rows.len() {
            let lists = self.lists(&rows[from], around);
            let Some(first) = lists.first() else {
                if self.is_shown(&rows[from], around) {
                    written.push(self.row(&rows[from], around));
                }
                from += 1;
                continue;
            };
            // Rows below each other repeat together for the lists that they have in common.
            let is_other = |row: &Value| self.lists(row, around).first() != Some(first);
            let to = rows[from..].iter().position(is_other).map_or(rows.len(), |count| from + count);
            let in_common = |list: &&str| rows[from..to].iter().all(|row| self.lists(row, around).contains(list));
            let mut count = 0;
            for mut around in self.entries(&lists.iter().copied().filter(in_common).collect::<Vec<_>>(), around) {
                set_number(&mut around, count + 1);
                let entry = self.rows(&rows[from..to], &around);
                count += usize::from(!entry.is_empty());
                written.extend(entry);
            }
            from = to;
        }
        written
    }

    fn row(&self, row: &'a Value, around: &Entries<'a>) -> Value {
        let mut written = without(row, &["repeat", "when"]);
        for (cell, written) in row["cells"].as_array().unwrap().iter().zip(written["cells"].as_array_mut().unwrap()) {
            let mut content = self.blocks(&cell["content"], around);
            if let (true, Some(first)) = (content.is_empty(), cell["content"].get(0)) {
                // The cell stays as high as a line.
                content.push(without(first, &["when", "content"]));
            }
            written["content"] = json!(content);
        }
        written
    }

    /// The lists that something repeats for, without those that already repeat around it.
    fn lists(&self, part: &'a Value, around: &Entries<'a>) -> Vec<&'a str> {
        let Some(list) = part["repeat"].as_str() else { return Vec::new() };
        let outer = list.match_indices('.').map(|(at, _)| &list[..at]);
        outer.chain([list]).filter(|list| around.iter().all(|entry| entry.list != *list)).collect()
    }

    /// All entries of lists that are inside each other, each with those around it.
    fn entries(&self, lists: &[&'a str], around: &Entries<'a>) -> Vec<Entries<'a>> {
        let Some((list, inner)) = lists.split_first() else { return vec![around.clone()] };
        let values = self.value(list, around).as_array().unwrap();
        let with = |index, value| [&around[..], &[Entry { list, value, index: index + 1, number: 0 }]].concat();
        values.iter().enumerate().flat_map(|(index, value)| self.entries(inner, &with(index, value))).collect()
    }

    fn value(&self, name: &str, around: &Entries<'a>) -> &'a Value {
        let Some((list, field)) = name.rsplit_once('.') else { return &self.data[name] };
        &around.iter().find(|entry| entry.list == list).unwrap().value[field]
    }

    fn is_shown(&self, part: &Value, around: &Entries<'a>) -> bool {
        self.is_met(&part["when"], around)
    }

    fn is_met(&self, when: &Value, around: &Entries<'a>) -> bool {
        let is_true = |test: &Value| {
            let value = self.value(test["input"].as_str().unwrap(), around);
            match test["is"].as_str().unwrap() {
                "given" => value.as_str().is_some_and(|text| !text.is_empty()),
                "missing" => value.as_str().is_none_or(str::is_empty),
                "yes" => value == true,
                "no" => value != true,
                _ => value.as_u64() > test["value"].as_u64(),
            }
        };
        when["all"].as_array().is_none_or(|tests| tests.iter().all(is_true))
            && when["any"].as_array().is_none_or(|tests| tests.iter().any(is_true))
    }
}

/// Of lists that are inside each other, all entries together have one number.
fn set_number(around: &mut Entries, number: usize) {
    for entry in around.iter_mut().filter(|entry| entry.number == 0) {
        entry.number = number;
    }
}

fn without(part: &Value, keys: &[&str]) -> Value {
    let mut rest = part.clone();
    rest.as_object_mut().unwrap().retain(|key, _| !keys.contains(&key.as_str()));
    rest
}

#[test]
fn prints_what_somebody_would_write_out() {
    let mut dice = Dice(4);
    let mut engine = with_fonts();
    let mut render = |template: &Value, data: &Value| {
        engine.open_document(template.to_string().replace("images/a.png", "images/logo.png")).unwrap();
        engine.render(&data.to_string(), r#"{"date":"2026-12-25T10:00:00Z"}"#).map_err(|error| error.code)
    };
    let mut printed = 0;
    for round in 0..800 {
        println!("round {round}"); // only shown if the test fails
        let body = dice.body();
        let mut body = dice.in_sections(&body, &[]);
        dice.with_inputs(&mut body, &[]);
        let mut template = simple(json!(body));
        template["version"] = json!(5);
        template["inputs"] = inputs();
        let data = dice.data();
        let mut written = simple(json!(Writer { data: &data }.blocks(&template["body"], &Vec::new())));
        written["version"] = json!(5);
        let (pdf, expected) = (render(&template, &data), render(&written, &json!({})));
        assert!(pdf == expected, "{:?} {data:#}\n{template:#}\n{written:#}", (pdf.err(), expected.err()));
        printed += usize::from(pdf.is_ok());
    }
    // In the others, there is a text box that is longer than a page.
    assert!(printed > 750, "{printed}");
}
