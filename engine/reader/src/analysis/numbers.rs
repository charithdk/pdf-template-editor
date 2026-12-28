//! Finds page numbers, such as the ones in "Page 2 of 5", so that they can count on when there are more pages.

use std::ops::Range;

/// Words in front of page numbers, in the languages of Europe and some others.
const PAGE: &str = "bladzijde blatt blz foglio folha halaman hoja pag page pages pagina pg psl puslapis página pág sayfa \
    seite sida sivu strana stranica strona trang σελ σελίδα лист стран страница сторінка";
/// These can mean something else, such as "street". They only count at the start of a text.
const SHORT: &str = "blad fl folio hal oldal p s sid side str stran стор стр";
/// "Number", which can stand between the word and the number.
const NUMBER: &str = "n no nr nro num number nummer nº";
/// What comes between the number of a page and the number of all.
const OF: &str = "/ | af av dari de di din do iš od of sur van von z ze από от из з";

/// Which page of a PDF it is, counted from 1.
#[derive(Debug, Clone, Copy)]
pub struct Place {
    pub number: usize,
    pub count: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    PageNumber,
    PageCount,
}

/// The numbers that a line has.
#[derive(Debug, PartialEq)]
pub struct Found {
    pub fields: Vec<(Range<usize>, Field)>,
    /// Whether the line says that it's a page.
    pub has_word: bool,
    /// Whether there is nothing else in the line.
    pub is_alone: bool,
}

/// Finds the number of this page in a line of text, and the number of all pages if it's there too.
pub fn find(line: &str, place: Place) -> Option<Found> {
    let numbers = numbers(line);
    let starts = |at: usize| !line[..at].ends_with(is_letter) && !is_joined(line[..at].chars().rev());
    let ends = |at: usize| !line[at..].starts_with(is_letter) && !is_joined(line[at..].chars());
    let mut best: Option<Found> = None;
    for (i, (number, value)) in numbers.iter().enumerate() {
        if *value != place.number || !starts(number.start) {
            continue;
        }
        let next = numbers.get(i + 1).filter(|(next, _)| is_of(&line[number.end..next.start]));
        let mut fields = vec![(number.clone(), Field::PageNumber)];
        let end = match next {
            // Otherwise, the PDF is only a part of a longer one.
            Some((_, count)) if *count != place.count => continue,
            Some((count, _)) => {
                fields.push((count.clone(), Field::PageCount));
                count.end
            }
            None => number.end,
        };
        if !ends(end) {
            continue;
        }
        let others = [&line[..number.start], &line[end..]];
        let is_alone = !others.iter().any(|other| other.chars().any(char::is_alphanumeric));
        let has_word = is_after_word(&line[..number.start]) && (next.is_some() || is_end(&line[end..]));
        if has_word || is_alone || (next.is_some() && best.is_none()) {
            best = Some(Found { fields, has_word, is_alone });
        }
        if has_word {
            break;
        }
    }
    best
}

/// Whether a text only says "Page", so that the number is somewhere else.
pub fn is_label(text: &str) -> bool {
    text.len() < 40 && is_after_word(text) && {
        let words = text.split(|char: char| !char.is_alphanumeric()).filter(|word| !word.is_empty());
        words.count() <= 2
    }
}

/// All numbers in a line that aren't longer than page numbers are.
fn numbers(line: &str) -> Vec<(Range<usize>, usize)> {
    let mut numbers: Vec<(Range<usize>, usize)> = Vec::new();
    let mut start = None;
    for (at, char) in line.char_indices().chain([(line.len(), ' ')]) {
        match (char.is_ascii_digit(), start) {
            (true, None) => start = Some(at),
            (false, Some(from)) => {
                numbers.push((from..at, line[from..at].parse().unwrap_or(usize::MAX)));
                start = None;
            }
            _ => {}
        }
    }
    numbers
}

/// The signs around numbers in Chinese and Japanese stand directly next to them.
fn is_letter(char: char) -> bool {
    char.is_alphanumeric() && !"第共页頁ペー".contains(char)
}

/// Whether a number goes on after a sign, as in dates and amounts.
fn is_joined(mut chars: impl Iterator<Item = char>) -> bool {
    chars.next().is_some_and(|char| ".,/:-'".contains(char)) && chars.next().is_some_and(|char| char.is_ascii_digit())
}

fn is_of(between: &str) -> bool {
    let between = between.trim().to_lowercase();
    let is_eastern = |char: char| "页頁ページ共，,/、 ".contains(char);
    is_one_of(&between, OF) || between == "out of" || (between.contains('共') && between.chars().all(is_eastern))
}

/// Whether a text ends with the word for a page, which doesn't belong to a sentence.
fn is_after_word(text: &str) -> bool {
    let is_sign = |char: char| char.is_whitespace() || ".:#°º№-–".contains(char);
    let without_signs = |text: &str| text.trim_end_matches(is_sign).len();
    let last_word = |text: &str| text.char_indices().rev().take_while(|(_, char)| char.is_alphabetic()).last();
    let mut text = &text[..without_signs(text)];
    if text.ends_with('第') {
        return true;
    }
    let mut word = last_word(text).map_or("", |(at, _)| &text[at..]);
    if is_one_of(&word.to_lowercase(), NUMBER) {
        text = &text[..text.len() - word.len()];
        text = &text[..without_signs(text)];
        word = last_word(text).map_or("", |(at, _)| &text[at..]);
    }
    let before = text[..text.len() - word.len()].trim_end();
    let is_start = before.is_empty() || before.ends_with(|char: char| "|•·-–—".contains(char));
    let is_capital = word.starts_with(char::is_uppercase);
    let word = word.to_lowercase();
    if is_one_of(&word, SHORT) {
        return is_start;
    }
    let is_in_sentence = before.ends_with(|char: char| char.is_alphabetic() || char == '(');
    is_one_of(&word, PAGE) && (is_start || is_capital || !is_in_sentence)
}

fn is_one_of(word: &str, words: &str) -> bool {
    words.split(' ').any(|other| other == word)
}

/// Whether what comes after a page number has nothing to do with it.
fn is_end(text: &str) -> bool {
    let text = text.trim_start();
    text.is_empty() || text.starts_with(|char: char| "|•·-–—)]/页頁ペ".contains(char)) || text == "."
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The line with the fields that were found, and whether it's clear that they are page numbers.
    fn found(line: &str, number: usize, count: usize) -> String {
        let Some(Found { fields, has_word, is_alone }) = find(line, Place { number, count }) else {
            return "nothing".to_owned();
        };
        let mut text = line.to_owned();
        for (range, field) in fields.into_iter().rev() {
            text.replace_range(range, if field == Field::PageNumber { "#" } else { "##" });
        }
        text + if has_word { " (word)" } else { "" } + if is_alone { " (alone)" } else { "" }
    }

    #[test]
    fn finds_page_numbers() {
        let cases = [
            ("Page 2 of 5", "Page # of ## (word)"),
            ("page 2/5", "page #/## (word)"),
            ("Seite: 2 von 5", "Seite: # von ## (word)"),
            ("Facture n° 2022089083 - Page 2/5", "Facture n° 2022089083 - Page #/## (word)"),
            ("12345 - PAGE 2 OF 5", "12345 - PAGE # OF ## (word)"),
            ("Página 2 de 5 | 12.02.2024", "Página # de ## | 12.02.2024 (word)"),
            ("Page No. 2", "Page No. # (word)"),
            ("Page n° 02", "Page n° # (word)"),
            ("Стр. 2 из 5", "Стр. # из ## (word)"),
            ("Statement 07 | S. 2", "Statement 07 | S. # (word)"),
            ("Monthly Statement Page 2", "Monthly Statement Page # (word)"),
            ("第 2 页 共 5 页", "第 # 页 共 ## 页 (word)"),
            ("第2页/共5页", "第#页/共##页 (word)"),
            ("2 | 5", "# | ## (alone)"),
            ("– 2 –", "– # – (alone)"),
            ("Invoice 2024 2 of 5", "Invoice 2024 # of ##"),
            ("Invoice 2 for ACME, page 2 of 5", "Invoice 2 for ACME, page # of ## (word)"),
        ];
        for (line, expected) in cases {
            assert_eq!(found(line, 2, 5), expected, "{line}");
        }
    }

    #[test]
    fn leaves_other_numbers_alone() {
        // The last ones are from a part of a longer PDF.
        let lines = [
            "2/5/2024",
            "12.2 of 5",
            "2.5",
            "Page 2.5",
            "This is page 2",
            "Page 2 has more",
            "Section 2 (page 2)",
            "A2",
            "Room 2",
            "3 of 5",
            "-2.00",
            "Page 2 of 20",
            "Page 2/9",
            "Berliner Str. 2",
            "д. 5, стр. 2",
        ];
        for line in lines {
            assert_eq!(found(line, 2, 5), "nothing", "{line}");
        }
    }

    #[test]
    fn knows_labels() {
        assert!(["Page", "Page:", "Page No.", "Seite Nr.", "PAGE"].into_iter().all(is_label));
        assert!(!["", "Pages in this document", "Date", "See page", "Webpage"].into_iter().any(is_label));
    }
}
