//! The numbers and bullets of lists.

use crate::template::{LIST_LEVELS, ListItem, ListKind, Role, Start};

const LEVELS: usize = LIST_LEVELS as usize;
const BULLETS: [&str; 3] = ["•", "◦", "▪"];
const NUMBERS: [&str; 3] = ["1.", "a.", "i."];

/// Counts through the lists of a text, from top to bottom.
#[derive(Debug, Default)]
pub struct Numbering {
    lists: Counter,
    /// Headings have numbers of their own, which go on through the whole text.
    headings: Counter,
}

#[derive(Debug, Default)]
struct Counter {
    /// The last number on each level.
    numbers: [u32; LEVELS],
    /// Whether an entry on this level goes on counting from there.
    is_open: [bool; LEVELS],
}

impl Numbering {
    /// The label of the next paragraph. Paragraphs that aren't in a list have none, and end the list before them.
    pub fn next(&mut self, item: Option<&ListItem>, role: Role) -> Option<String> {
        if role != Role::Paragraph {
            self.end();
            return self.headings.next(item?);
        }
        if item.is_none() {
            self.end();
        }
        self.lists.next(item?)
    }

    pub fn end(&mut self) {
        self.lists.is_open.fill(false);
    }
}

impl Counter {
    fn next(&mut self, item: &ListItem) -> Option<String> {
        let level = usize::from(item.level).min(LEVELS - 1);
        if item.kind == ListKind::Plain {
            return None;
        }
        self.is_open[level + 1..].fill(false);
        let label = pattern(item);
        if item.kind == ListKind::Bullet {
            return Some(label.to_string());
        }
        let following = self.numbers[level].saturating_add(1);
        self.numbers[level] = match item.start {
            Some(Start::At(number)) => number,
            Some(Start::Continue) => following,
            None if self.is_open[level] => following,
            None => 1,
        };
        self.is_open[level] = true;
        Some(write_label(label, &self.numbers[..=level]))
    }
}

/// The bullet, or an example of the numbers.
pub fn pattern(item: &ListItem) -> &str {
    let defaults = if item.kind == ListKind::Bullet { BULLETS } else { NUMBERS };
    item.label.as_deref().unwrap_or(defaults[usize::from(item.level) % 3])
}

/// Puts a number in the place of the one in the example. `numbers` has one for each level.
fn write_label(pattern: &str, numbers: &[u32]) -> String {
    let number = numbers.last().copied().unwrap_or(1);
    if let Some(end) = pattern.strip_prefix("1.1") {
        let all: Vec<String> = numbers.iter().map(|number| number.max(&1).to_string()).collect();
        return format!("{}{end}", all.join("."));
    }
    let Some(at) = pattern.find(char::is_alphanumeric) else { return pattern.to_string() };
    let kind = pattern[at..].chars().next().unwrap_or('1');
    let number = match kind {
        'a' => letters(number),
        'A' => letters(number).to_uppercase(),
        'i' => roman(number),
        'I' => roman(number).to_uppercase(),
        _ => number.to_string(),
    };
    format!("{}{number}{}", &pattern[..at], &pattern[at + kind.len_utf8()..])
}

/// a to z, then aa, bb and so on, as in Word.
fn letters(number: u32) -> String {
    let Some(index) = number.checked_sub(1).filter(|index| *index < 26 * 10) else { return number.to_string() };
    let letter = (b'a' + (index % 26) as u8) as char;
    std::iter::repeat_n(letter, (index / 26 + 1) as usize).collect()
}

fn roman(number: u32) -> String {
    const PARTS: [(u32, &str); 13] = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    if !(1..4000).contains(&number) {
        return number.to_string();
    }
    let mut rest = number;
    let mut out = String::new();
    for (value, letters) in PARTS {
        while rest >= value {
            out.push_str(letters);
            rest -= value;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(kind: ListKind, level: u8, label: Option<&str>, start: Option<Start>) -> Option<ListItem> {
        Some(ListItem { kind, level, label: label.map(str::to_string), start })
    }

    fn labels(items: &[Option<ListItem>]) -> Vec<String> {
        let mut numbering = Numbering::default();
        items.iter().map(|item| numbering.next(item.as_ref(), Role::Paragraph).unwrap_or_default()).collect()
    }

    #[test]
    fn headings_count_on_their_own() {
        let mut numbering = Numbering::default();
        let mut next = |level, role| {
            let item = ListItem { kind: ListKind::Number, level, label: Some("1.1.".into()), start: None };
            numbering.next(Some(&item), role).unwrap()
        };
        let found = [
            next(0, Role::Heading1),
            next(0, Role::Paragraph),
            next(0, Role::Paragraph),
            next(1, Role::Heading2),
            next(0, Role::Paragraph),
            next(0, Role::Heading1),
        ];
        assert_eq!(found, ["1.", "1.", "2.", "1.1.", "1.", "2."]);
    }

    #[test]
    fn counts_like_word() {
        use ListKind::*;
        let one = || item(Number, 0, None, None);
        let two = || item(Number, 1, None, None);
        assert_eq!(
            labels(&[one(), two(), two(), item(Plain, 1, None, None), two(), one(), two(), None, one()]),
            ["1.", "a.", "b.", "", "c.", "2.", "a.", "", "1."]
        );
        assert_eq!(
            labels(&[one(), one(), None, item(Number, 0, None, Some(Start::Continue)), one()]),
            ["1.", "2.", "", "3.", "4."]
        );
        assert_eq!(labels(&[item(Number, 0, None, Some(Start::At(7))), one()]), ["7.", "8."]);
        let bullets = [0, 1, 2, 3].map(|level| item(Bullet, level, None, None));
        assert_eq!(labels(&bullets), ["•", "◦", "▪", "•"]);
        assert_eq!(labels(&[one(), item(Bullet, 0, Some("–"), None), one()]), ["1.", "–", "2."]);
        let deep = |level| item(Number, level, Some("1.1."), None);
        assert_eq!(labels(&[deep(0), deep(1), deep(1), deep(2), deep(0)]), ["1.", "1.1.", "1.2.", "1.2.1.", "2."]);
    }

    #[test]
    fn writes_numbers_in_many_ways() {
        let label = |pattern, number| write_label(pattern, &[number]);
        assert_eq!([1, 26, 27, 53].map(|n| label("(a)", n)), ["(a)", "(z)", "(aa)", "(aaa)"]);
        assert_eq!(
            [1, 4, 9, 14, 1994, 4000].map(|n| label("I.", n)),
            ["I.", "IV.", "IX.", "XIV.", "MCMXCIV.", "4000."]
        );
        assert_eq!([label("1)", 12), label("A)", 3), label("a", 0)], ["12)", "C)", "0"]);
    }
}
