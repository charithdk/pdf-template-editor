//! Dates with or without a time, as the data gives them, and the patterns that they are printed in.
//!
//! They are those of the Gregorian calendar. Time zones don't count: a moment is printed as it's written, because nobody
//! here knows where the reader is.

use crate::names::{Form, Names};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub time: Option<Time>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Time {
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Date {
    /// Reads `2026-12-24`, `2026-12-24T14:30` or `2026-12-24T14:30:05.25+01:00`.
    pub fn parse(text: &str) -> Option<Date> {
        let (date, rest) = (text.get(..10)?, text.get(10..)?);
        let mut parts = date.split('-');
        let [year, month, day] = [4, 2, 2].map(|length| parts.next().and_then(|part| digits(part, length)));
        let (year, month, day) = (year?, month?, day?);
        let is_leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let days = match month {
            2 => 28 + u32::from(is_leap),
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        if parts.next().is_some() || year == 0 || !(1..=12).contains(&month) || !(1..=days).contains(&day) {
            return None;
        }
        let time = if rest.is_empty() { None } else { Some(Time::parse(rest.strip_prefix(['T', 't', ' '])?)?) };
        Some(Date { year, month, day, time })
    }

    /// The weekday, where 0 is Sunday.
    fn weekday(&self) -> u32 {
        const SHIFTS: [u32; 12] = [0, 3, 2, 5, 0, 3, 5, 1, 4, 6, 2, 4];
        let year = self.year - u32::from(self.month < 3);
        (year + year / 4 - year / 100 + year / 400 + SHIFTS[self.month as usize - 1] + self.day) % 7
    }
}

/// Only the day, as the data has it.
impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

impl Time {
    fn parse(text: &str) -> Option<Time> {
        let (clock, zone) = text.split_at(text.find(['Z', 'z', '+', '-']).unwrap_or(text.len()));
        let mut parts = clock.split(':');
        let mut next = |length: usize| parts.next().map(|part| digits(part, length));
        let (hour, minute) = (next(2)??, next(2)??);
        let second = match parts.next() {
            None => 0,
            Some(seconds) => {
                let (second, fraction) = seconds.split_once('.').unwrap_or((seconds, "0"));
                digits(fraction, fraction.len().max(1))?;
                digits(second, 2)?
            }
        };
        let is_time = parts.next().is_none() && hour < 24 && minute < 60 && second < 60;
        (is_time && is_zone(zone)).then_some(Time { hour, minute, second })
    }
}

/// Whether this is the end of a time such as `Z`, `+01:00` or `+01:00[Europe/Paris]`, or nothing.
fn is_zone(zone: &str) -> bool {
    // Java adds the name of the zone.
    let zone = match zone.strip_suffix(']').and_then(|zone| zone.split_once('[')) {
        Some((offset, name)) if !offset.is_empty() && !name.is_empty() => offset,
        _ => zone,
    };
    match zone.strip_prefix(['+', '-']) {
        Some(hours) => {
            let hours = hours.replacen(':', "", 1);
            matches!(hours.len(), 2 | 4) && digits(&hours, hours.len()).is_some()
        }
        None => zone.is_empty() || zone.eq_ignore_ascii_case("z"),
    }
}

/// Reads a number that has exactly this many digits.
fn digits(text: &str, length: usize) -> Option<u32> {
    let is_number = text.len() == length && text.bytes().all(|byte| byte.is_ascii_digit());
    if is_number { text.get(..length.min(9))?.parse().ok() } else { None }
}

/// How a date is printed, such as `d MMMM yyyy`. The letters mean the same as in Java and in Unicode's CLDR.
#[derive(Debug, Clone, PartialEq)]
pub struct Pattern(Vec<Part>);

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Text(String),
    /// A letter and how often it's there.
    Field(char, usize),
}

/// The letters that mean something, and how often each can be there.
const FIELDS: [(char, &[usize]); 11] = [
    ('y', &[1, 2, 4]),
    ('M', &[1, 2, 3, 4]),
    ('L', &[1, 2, 3, 4]),
    ('d', &[1, 2]),
    ('E', &[1, 2, 3, 4]),
    ('c', &[3, 4]),
    ('H', &[1, 2]),
    ('h', &[1, 2]),
    ('m', &[1, 2]),
    ('s', &[1, 2]),
    ('a', &[1]),
];

impl Pattern {
    /// Reads a pattern. The error says what's wrong with it, as a sentence without the full stop.
    pub fn parse(pattern: &str) -> Result<Pattern, String> {
        let wrong = |reason: String| Err(format!("The date format \"{pattern}\" {reason}"));
        let mut parts: Vec<Part> = Vec::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            let mut text = String::new();
            if c == '\'' && chars.next_if_eq(&'\'').is_some() {
                text.push('\'');
            } else if c == '\'' {
                loop {
                    match chars.next() {
                        Some('\'') if chars.next_if_eq(&'\'').is_none() => break,
                        Some(c) => text.push(c),
                        None => return wrong("has a ' without a second one".into()),
                    }
                }
            } else if c.is_ascii_alphabetic() {
                let mut count = 1;
                while chars.next_if_eq(&c).is_some() {
                    count += 1;
                }
                let letters = c.to_string().repeat(count);
                match FIELDS.iter().find(|(letter, _)| *letter == c) {
                    Some((_, counts)) if counts.contains(&count) => parts.push(Part::Field(c, count)),
                    Some(_) => return wrong(format!("has {letters} in it, which means nothing")),
                    None => {
                        let hint = "Text goes between two ' signs";
                        return wrong(format!("has {letters} in it, which means nothing. {hint}"));
                    }
                }
                continue;
            } else {
                text.push(c);
            }
            match parts.last_mut() {
                Some(Part::Text(last)) => last.push_str(&text),
                _ => parts.push(Part::Text(text)),
            }
        }
        if !parts.iter().any(|part| matches!(part, Part::Field(..))) {
            return wrong("has nothing of a date in it. An example is d MMMM yyyy".into());
        }
        Ok(Pattern(parts))
    }

    /// Prints a date. `number` writes digits, which aren't the same in all languages.
    pub fn print(&self, date: Date, language: &str, number: impl Fn(&str) -> String) -> String {
        let names = Names::of(language);
        let Time { hour, minute, second } = date.time.unwrap_or_default();
        let mut out = String::new();
        for part in &self.0 {
            let (letter, count) = match part {
                Part::Text(text) => {
                    out.push_str(text);
                    continue;
                }
                Part::Field(letter, count) => (*letter, *count),
            };
            let form = Form { is_short: count < 4, is_alone: matches!(letter, 'L' | 'c') };
            let value = match letter {
                'M' | 'L' if count > 2 => {
                    out.push_str(names.month(date.month, form));
                    continue;
                }
                'E' | 'c' => {
                    out.push_str(names.weekday(date.weekday(), form));
                    continue;
                }
                'a' => {
                    out.push_str(names.half(hour >= 12));
                    continue;
                }
                'y' if count == 2 => date.year % 100,
                'y' => date.year,
                'M' | 'L' => date.month,
                'd' => date.day,
                'H' => hour,
                'h' => (hour + 11) % 12 + 1,
                'm' => minute,
                _ => second,
            };
            out.push_str(&number(&format!("{value:0count$}")));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> Date {
        Date::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn reads_dates_and_times() {
        let day = Date { year: 2026, month: 12, day: 24, time: None };
        assert_eq!(date("2026-12-24"), day);
        let at = |hour, minute, second| Date { time: Some(Time { hour, minute, second }), ..day };
        for (text, read) in [
            ("2026-12-24T14:30", at(14, 30, 0)),
            ("2026-12-24 14:30:05", at(14, 30, 5)),
            ("2026-12-24T14:30:05.123Z", at(14, 30, 5)),
            ("2026-12-24t00:00z", at(0, 0, 0)),
            ("2026-12-24T23:59:59.9999999+01:00", at(23, 59, 59)),
            ("2026-12-24T14:30-0800", at(14, 30, 0)),
            ("2026-12-24T14:30+05", at(14, 30, 0)),
            ("2026-12-24T14:30:05+01:00[Europe/Paris]", at(14, 30, 5)),
            ("2026-12-24T14:30Z[UTC]", at(14, 30, 0)),
        ] {
            assert_eq!(date(text), read, "{text}");
        }
        assert!(Date::parse("2028-02-29").is_some() && Date::parse("2000-02-29").is_some());
        for wrong in [
            "",
            "24.12.2026",
            "2026-13-01",
            "2026-00-10",
            "2026-04-31",
            "2027-02-29",
            "1900-02-29",
            "0000-01-01",
            "2026-1-1",
            "26-12-24",
            "2026-12-24T",
            "2026-12-24T24:00",
            "2026-12-24T12:60",
            "2026-12-24T12",
            "20261224",
            "2026-12-24T12:00:61",
            "2026-12-24T1:00",
            "2026-12-24T12:00:",
            "2026-12-24T12:00:00.",
            "2026-12-24T12:00+1",
            "2026-12-24T12:00+",
            "2026-12-24X12:00",
            "2026-12-24T12:00Zz",
            "2026-12-24T12:00Z01",
            "+026-12-24",
            "2026-12-24T12:00[Europe/Paris]",
            "2026-12-24T12:00+01:00[]",
            "2026-12-24T12:00+01:00[Europe/Paris",
            "２０２６-12-24",
        ] {
            assert_eq!(Date::parse(wrong), None, "{wrong}");
        }
        assert!(date("2026-12-24") < date("2026-12-25") && date("2026-12-24T14:30") < date("2026-12-24T14:31"));
    }

    #[test]
    fn knows_the_weekday() {
        // Sunday is 0.
        for (text, weekday) in [
            ("2026-12-24", 4),
            ("2000-01-01", 6),
            ("1970-01-01", 4),
            ("2024-02-29", 4),
            ("1900-03-01", 4),
            ("9999-12-31", 5),
        ] {
            assert_eq!(date(text).weekday(), weekday, "{text}");
        }
        assert_eq!(date("0001-01-01").weekday(), 1);
    }

    fn print(pattern: &str, text: &str, language: &str) -> String {
        Pattern::parse(pattern).unwrap().print(date(text), language, str::to_string)
    }

    #[test]
    fn prints_dates() {
        for (pattern, language, printed) in [
            ("d MMMM yyyy", "en-GB", "5 January 2026"),
            ("EEEE, MMMM d, y", "en-US", "Monday, January 5, 2026"),
            ("dd.MM.yy", "de", "05.01.26"),
            ("d. LLLL (LLL, L, LL)", "pl", "5. styczeń (sty, 1, 01)"),
            ("d MMMM y 'г.'", "ru", "5 января 2026 г."),
            ("y年M月d日(EEE)", "ja", "2026年1月5日(月)"),
            ("h:mm a, HH:mm:ss, H, hh", "en", "2:07 PM, 14:07:09, 14, 02"),
            ("yyyy-MM-dd'T'HH''mm 'o''clock'", "en", "2026-01-05T14'07 o'clock"),
            ("cccc, ccc, E", "fi", "maanantai, ma, ma"),
        ] {
            assert_eq!(print(pattern, "2026-01-05T14:07:09", language), printed, "{pattern}");
        }
        assert_eq!(print("h a H", "2026-01-05", "en"), "12 AM 0");
        assert_eq!(print("h a H", "2026-01-05T12:00", "en"), "12 PM 12");
        assert_eq!(print("yyyy y yy", "0987-01-05", "en"), "0987 987 87");
    }

    #[test]
    fn explains_mistakes_in_patterns() {
        for (pattern, message) in [
            (
                "dd.MM.jjjj",
                "The date format \"dd.MM.jjjj\" has jjjj in it, which means nothing. Text goes between two ' signs",
            ),
            ("ddd", "The date format \"ddd\" has ddd in it, which means nothing"),
            ("d 'of", "The date format \"d 'of\" has a ' without a second one"),
            ("", "The date format \"\" has nothing of a date in it. An example is d MMMM yyyy"),
        ] {
            assert_eq!(Pattern::parse(pattern).unwrap_err(), message);
        }
    }
}
