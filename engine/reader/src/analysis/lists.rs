//! Turns the numbers and bullets on a page into lists that the engine counts itself.

use serde_json::{Value, json};

/// As many as in the engine.
const LEVELS: usize = 9;
/// Labels that are this close to each other are on the same level.
const NEAR: f64 = 3.0;

/// Counts like the engine, to find out which numbers come back by themselves.
#[derive(Default)]
pub struct Lists {
    numbers: [u32; LEVELS],
    is_open: [bool; LEVELS],
    /// Where the labels on each level start.
    starts: Vec<f64>,
}

/// What makes a paragraph an entry of a list, and the label that the engine gives it.
pub struct Entry {
    pub list: Value,
    pub label: String,
}

impl Lists {
    /// Something else comes between two entries.
    pub fn end(&mut self) {
        self.is_open.fill(false);
    }

    /// The entry that has this label, which starts at `x`. If the engine can't write it, there's none.
    pub fn entry(&mut self, label: &str, x: f64) -> Option<Entry> {
        while self.starts.last().is_some_and(|last| *last > x + NEAR) {
            self.starts.pop();
        }
        if self.starts.last().is_none_or(|last| *last < x - NEAR) && self.starts.len() < LEVELS {
            self.starts.push(x);
        }
        let level = self.starts.len() - 1;
        if !label.contains(char::is_alphanumeric) || is_private(label) {
            let label = if is_private(label) { bullet(label) } else { label.to_owned() };
            self.is_open[level + 1..].fill(false);
            let list = json!({ "type": "bullet", "level": level, "label": label });
            return ((1..=3).contains(&label.chars().count())).then_some(Entry { list, label });
        }

        let mut readings = readings(label);
        readings.retain(|(_, numbers)| {
            let above = &numbers[..numbers.len() - 1];
            numbers.len() <= LEVELS && self.numbers[..above.len()] == *above
        });
        // An `i` can be a letter or a number. What goes on from the entry above is right.
        let follows = |(_, numbers): &(String, Vec<u32>)| {
            let level = if numbers.len() > 1 { numbers.len() - 1 } else { level };
            numbers[numbers.len() - 1] == self.numbers[level] + 1
        };
        let index = readings.iter().position(follows).unwrap_or(0);
        let (pattern, numbers) = readings.into_iter().nth(index)?;
        let level = if numbers.len() > 1 { numbers.len() - 1 } else { level };
        let number = numbers[numbers.len() - 1];
        let following = self.numbers[level] + 1;
        let start = match self.is_open[level] {
            true if number == following => Value::Null,
            false if number == 1 => Value::Null,
            false if number == following => json!("continue"),
            _ => json!(number),
        };
        self.is_open[level + 1..].fill(false);
        self.is_open[level] = true;
        self.numbers[level] = number;
        let mut list = json!({ "type": "number", "level": level, "label": pattern });
        if !start.is_null() {
            list["start"] = start;
        }
        Some(Entry { list, label: label.to_owned() })
    }
}

/// Fonts with symbols often use numbers that only they know.
fn is_private(label: &str) -> bool {
    label.contains(|char| matches!(char, '\u{E000}'..='\u{F8FF}' | '\u{FFFD}'))
}

/// The usual character for one from the fonts Symbol and Wingdings.
fn bullet(label: &str) -> String {
    let known = match label.chars().next() {
        Some('\u{F0A7}' | '\u{F06E}') => "▪",
        Some('\u{F0D8}') => "➢",
        Some('\u{F0FC}') => "✓",
        Some('\u{F0A8}' | '\u{F06F}' | '\u{F071}') => "□",
        Some('\u{F0E0}' | '\u{F0E8}') => "→",
        Some('\u{F02D}') => "–",
        _ => "•",
    };
    known.to_owned()
}

/// What a label can mean: an example of its notation, and the number on each level that it names. The likely one comes
/// first.
fn readings(label: &str) -> Vec<(String, Vec<u32>)> {
    let is_part = |char: char| char.is_ascii_alphanumeric();
    let (Some(from), Some(to)) = (label.find(is_part), label.rfind(is_part)) else { return Vec::new() };
    let (before, inner, after) = (&label[..from], &label[from..=to], &label[to + 1..]);
    if before.chars().count() + after.chars().count() > 3 {
        return Vec::new();
    }
    let with = |pattern: &str, number: u32| (format!("{before}{pattern}{after}"), vec![number]);
    let parts: Option<Vec<u32>> = inner.split('.').map(|part| part.parse().ok()).collect();
    if let Some(parts) = parts {
        let is_same = parts.iter().map(u32::to_string).collect::<Vec<_>>().join(".") == inner;
        return match parts[..] {
            _ if !is_same => Vec::new(),
            [number] => vec![with("1", number)],
            _ if before.is_empty() => vec![(format!("1.1{after}"), parts)],
            _ => Vec::new(),
        };
    }
    let small = inner.to_ascii_lowercase();
    let is_small = inner == small;
    if !is_small && inner != inner.to_ascii_uppercase() {
        return Vec::new();
    }
    let letters = (1..=52).find(|number| letters(*number) == small);
    let letters = letters.map(|number| with(if is_small { "a" } else { "A" }, number));
    let roman = (1..=50).find(|number| roman(*number) == small);
    let roman = roman.map(|number| with(if is_small { "i" } else { "I" }, number));
    let is_likely_letter = small.len() == 1 && small != "i";
    let (first, second) = if is_likely_letter { (letters, roman) } else { (roman, letters) };
    first.into_iter().chain(second).collect()
}

/// a to z, then aa, bb and so on, like the engine.
fn letters(number: u32) -> String {
    let letter = (b'a' + ((number - 1) % 26) as u8) as char;
    std::iter::repeat_n(letter, ((number - 1) / 26 + 1) as usize).collect()
}

fn roman(mut number: u32) -> String {
    let mut out = String::new();
    for (value, letters) in [(50, "l"), (40, "xl"), (10, "x"), (9, "ix"), (5, "v"), (4, "iv"), (1, "i")] {
        while number >= value {
            out.push_str(letters);
            number -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The level, notation and start that each label gets.
    fn entries(labels: &[(&str, f64)]) -> Vec<String> {
        let mut lists = Lists::default();
        let entry = |(label, x): &(&str, f64)| {
            if label.is_empty() {
                lists.end();
                return String::new();
            }
            let Some(Entry { list, label: written }) = lists.entry(label, *x) else { return "text".to_owned() };
            assert!(written == *label || is_private(label));
            let start = list.get("start").map_or(String::new(), |start| format!(" from {start}"));
            format!("{} {}{start}", list["level"], list["label"].as_str().unwrap())
        };
        labels.iter().map(entry).collect()
    }

    #[test]
    fn finds_numbers_and_levels() {
        let found =
            entries(&[("1.", 0.0), ("a)", 20.0), ("b)", 20.5), ("2.", 0.0), ("", 0.0), ("3.", 0.0), ("7.", 0.0)]);
        assert_eq!(found, ["0 1.", "1 a)", "1 a)", "0 1.", "", "0 1. from \"continue\"", "0 1. from 7"]);
        assert_eq!(entries(&[("1", 0.0), ("1.1", 0.0), ("1.2", 0.0), ("2", 0.0)]), ["0 1", "1 1.1", "1 1.1", "0 1"]);
        // Nothing says that this is in the second part.
        assert_eq!(entries(&[("2.1", 0.0), ("007", 0.0), ("Ab)", 0.0)]), ["text"; 3]);
    }

    #[test]
    fn tells_letters_from_roman_numbers() {
        assert_eq!(entries(&[("(i)", 0.0), ("(ii)", 0.0), ("(v)", 0.0)]), ["0 (i)", "0 (i)", "0 (a) from 22"]);
        assert_eq!(entries(&[("H.", 0.0), ("I.", 0.0), ("J.", 0.0)]), ["0 A. from 8", "0 A.", "0 A."]);
        assert_eq!(entries(&[("iv.", 0.0), ("v.", 0.0)]), ["0 i. from 4", "0 i."]);
    }

    #[test]
    fn keeps_bullets() {
        assert_eq!(entries(&[("•", 0.0), ("–", 10.0), ("\u{F0B7}", 0.0)]), ["0 •", "1 –", "0 •"]);
    }
}
