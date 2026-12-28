//! The names of months and weekdays in the languages of Unicode's CLDR. `scripts/update-names.mjs` writes the list.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

const LIST: &str = include_str!("names.txt");
/// For languages that aren't on the list.
const USUAL: &str = "en";

thread_local! {
    static KNOWN: RefCell<BTreeMap<String, Rc<Names>>> = RefCell::default();
}

/// How a name is written. Many languages have other forms within a date than for a name on its own: in Polish, December is
/// `grudzień`, but `24 grudnia`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Form {
    pub is_short: bool,
    pub is_alone: bool,
}

pub struct Names {
    /// Months, short months, weekdays and short weekdays, each as in a date and then on their own.
    lists: Vec<Vec<&'static str>>,
    halves: Vec<&'static str>,
}

impl Names {
    /// The names in a language such as `de` or `de-AT`. Without an entry of its own, a language of one country has the
    /// names of the general one.
    pub fn of(language: &str) -> Rc<Names> {
        if let Some(known) = KNOWN.with_borrow(|known| known.get(language).cloned()) {
            return known;
        }
        let mut tag = language;
        let found = loop {
            let line = line_for(tag);
            match (line, tag.rsplit_once('-')) {
                (Some(line), _) => break Some(line),
                (None, Some((general, _))) => tag = general,
                (None, None) => break None,
            }
        };
        let names = Rc::new(Names::read(found.or_else(|| line_for(USUAL)).unwrap_or_default()));
        KNOWN.with_borrow_mut(|known| known.insert(language.to_string(), names.clone()));
        names
    }

    fn read(line: &'static str) -> Names {
        let mut lists: Vec<Vec<&str>> = Vec::new();
        for list in line.split('\t').skip(1) {
            let names = if list.is_empty() { lists.last().cloned() } else { None };
            lists.push(names.unwrap_or_else(|| list.split('|').collect()));
        }
        Names { halves: lists.pop().unwrap_or_default(), lists }
    }

    /// The months count from 1.
    pub fn month(&self, month: u32, form: Form) -> &'static str {
        self.name(0, month as usize - 1, form)
    }

    /// The weekdays count from 0, which is Sunday.
    pub fn weekday(&self, weekday: u32, form: Form) -> &'static str {
        self.name(4, weekday as usize, form)
    }

    fn name(&self, first: usize, index: usize, form: Form) -> &'static str {
        let list = first + 2 * usize::from(form.is_short) + usize::from(form.is_alone);
        self.lists.get(list).and_then(|list| list.get(index)).copied().unwrap_or_default()
    }

    /// AM or PM.
    pub fn half(&self, is_afternoon: bool) -> &'static str {
        self.halves.get(usize::from(is_afternoon)).copied().unwrap_or_default()
    }
}

fn line_for(tag: &str) -> Option<&'static str> {
    let is_same = |other: &str| other.eq_ignore_ascii_case(tag);
    LIST.lines().find(|line| line.split('\t').next().is_some_and(|tags| tags.split(',').any(is_same)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const LONG: Form = Form { is_short: false, is_alone: false };
    const LONG_ALONE: Form = Form { is_short: false, is_alone: true };
    const SHORT: Form = Form { is_short: true, is_alone: false };

    #[test]
    fn knows_many_languages() {
        for (language, month, alone, weekday) in [
            ("en", "December", "December", "Thu"),
            ("en-GB", "December", "December", "Thu"),
            ("DE-ch", "Dezember", "Dezember", "Do."),
            ("pl", "grudnia", "grudzień", "czw."),
            ("nb-NO", "desember", "desember", "tor."),
            ("he-IL", "דצמבר", "דצמבר", "יום ה׳"),
            ("iw", "דצמבר", "דצמבר", "יום ה׳"),
            ("zh-TW", "12月", "12月", "週四"),
            ("zh", "十二月", "十二月", "周四"),
            ("xx-unknown", "December", "December", "Thu"),
        ] {
            let names = Names::of(language);
            let found = [names.month(12, LONG), names.month(12, LONG_ALONE), names.weekday(4, SHORT)];
            assert_eq!(found, [month, alone, weekday], "{language}");
        }
        assert_eq!([false, true].map(|is_afternoon| Names::of("ja").half(is_afternoon)), ["午前", "午後"]);
        assert_eq!(Names::of("en-US").month(1, SHORT), "Jan");
    }

    #[test]
    fn has_all_names_of_all_languages() {
        for line in LIST.lines() {
            let tags = line.split('\t').next().unwrap();
            let names = Names::read(line);
            let lengths: Vec<usize> = names.lists.iter().map(Vec::len).collect();
            assert_eq!((lengths, names.halves.len()), (vec![12, 12, 12, 12, 7, 7, 7, 7], 2), "{tags}");
            assert!(names.lists.iter().flatten().chain(&names.halves).all(|name| !name.is_empty()), "{tags}");
        }
    }
}
