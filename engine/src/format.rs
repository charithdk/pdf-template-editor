//! How a template wants numbers, dates and yes or no to be printed.
//!
//! A format says everything itself and has no language with rules of its own, so a template never looks different after an
//! update. Only the names of months and weekdays come from a list.

use crate::dates::{Date, Pattern};
use crate::decimal::Decimal;
use crate::template::InputType;
use serde::de::Error;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, from_value};
use std::borrow::Cow;

const MAX_DECIMALS: u8 = 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Format {
    Number(NumberFormat),
    Date(DateFormat),
    Boolean(BooleanFormat),
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields, default)]
pub struct NumberFormat {
    /// How many digits come after the decimal mark. Without it, there are as many as in the data.
    pub decimals: Option<u8>,
    /// Leaves out zeros at the end, which makes `decimals` the largest number of digits.
    pub drop_zeros: bool,
    pub decimal_mark: String,
    /// What stands between groups of digits, such as the comma in 1,000. Empty for none.
    pub group_mark: String,
    pub grouping: Grouping,
    /// Moves the decimal mark to the right by this many places, or to the left if it's below 0. With 2, a value of 0.2
    /// becomes 20, as for percentages.
    pub shift: i8,
    /// What stands in front of the digits and after them, such as a currency.
    pub prefix: String,
    pub suffix: String,
    /// The same for numbers below 0. Without them, these have a minus in front of everything.
    pub negative_prefix: Option<String>,
    pub negative_suffix: Option<String>,
    /// The digit for 0, if they aren't those from 0 to 9. The others follow it.
    pub zero_digit: ZeroDigit,
}

impl Default for NumberFormat {
    fn default() -> Self {
        NumberFormat {
            decimals: None,
            drop_zeros: false,
            decimal_mark: ".".into(),
            group_mark: String::new(),
            grouping: Grouping::default(),
            shift: 0,
            prefix: String::new(),
            suffix: String::new(),
            negative_prefix: None,
            negative_suffix: None,
            zero_digit: ZeroDigit::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grouping {
    /// 1,234,567
    #[default]
    Thousands,
    /// 12,34,567
    Indian,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DateFormat {
    /// For example `d MMMM yyyy`.
    #[serde(deserialize_with = "pattern")]
    pub pattern: Result<Pattern, String>,
    /// The language of the names in it. Without one, it's that of the document.
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub zero_digit: ZeroDigit,
}

/// A mistake in the pattern doesn't keep the rest of the document from being read.
fn pattern<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Result<Pattern, String>, D::Error> {
    Ok(Pattern::parse(&String::deserialize(deserializer)?))
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BooleanFormat {
    pub yes: String,
    pub no: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct ZeroDigit(char);

impl Default for ZeroDigit {
    fn default() -> Self {
        ZeroDigit('0')
    }
}

impl ZeroDigit {
    /// Writes digits as this format has them.
    fn write(self, digits: &str) -> String {
        let digit = |c: char| match c.to_digit(10) {
            Some(digit) => char::from_u32(self.0 as u32 + digit).unwrap_or(c),
            None => c,
        };
        if self == ZeroDigit::default() { digits.to_string() } else { digits.chars().map(digit).collect() }
    }

    fn is_digit(self) -> bool {
        let last = char::from_u32(self.0 as u32 + 9);
        let before = char::from_u32((self.0 as u32).saturating_sub(1));
        self.0.is_numeric() && last.is_some_and(char::is_numeric) && !before.is_some_and(char::is_numeric)
    }
}

impl<'de> Deserialize<'de> for Format {
    // Written by hand because serde's tagged enums can't hold the decimal numbers that serde_json produces here.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let mut fields = Map::<String, Value>::deserialize(deserializer)?;
        let kind = fields.remove("type").unwrap_or_default();
        let fields = Value::Object(fields);
        let format = match kind.as_str() {
            Some("number") => from_value(fields).map(Format::Number),
            Some("date") => from_value(fields).map(Format::Date),
            Some("boolean") => from_value(fields).map(Format::Boolean),
            Some(other) => return Err(D::Error::custom(format!("unknown format type \"{other}\""))),
            None => return Err(D::Error::custom("a format has no \"type\"")),
        };
        format.map_err(D::Error::custom)
    }
}

impl Format {
    /// The type of the inputs that it's for.
    pub fn kind(&self) -> InputType {
        match self {
            Format::Number(_) => InputType::Number,
            Format::Date(_) => InputType::Date,
            Format::Boolean(_) => InputType::Boolean,
        }
    }

    /// What's wrong with it, as a sentence without the full stop.
    pub fn problem(&self) -> Option<String> {
        match self {
            Format::Number(format) => format.problem(),
            Format::Date(DateFormat { pattern, zero_digit, .. }) => match pattern {
                Err(problem) => Some(problem.clone()),
                Ok(_) => (!zero_digit.is_digit()).then(|| zero_digit.problem()),
            },
            Format::Boolean(_) => None,
        }
    }
}

impl ZeroDigit {
    fn problem(self) -> String {
        format!("\"{}\" isn't the digit for 0 in any language", self.0)
    }
}

impl NumberFormat {
    fn problem(&self) -> Option<String> {
        let has_digit = |text: &str| text.contains(|c: char| c.is_ascii_digit());
        if self.decimals.is_some_and(|decimals| decimals > MAX_DECIMALS) {
            return Some(format!("A number can have at most {MAX_DECIMALS} digits after the decimal mark"));
        }
        if self.shift.unsigned_abs() > MAX_DECIMALS {
            return Some(format!("The decimal mark can move by at most {MAX_DECIMALS} places"));
        }
        if self.decimal_mark.is_empty() || has_digit(&self.decimal_mark) || has_digit(&self.group_mark) {
            return Some("The marks in a number can't be digits, and there has to be a decimal mark".into());
        }
        if self.decimal_mark == self.group_mark {
            return Some("The decimal mark of a number can't be the same as the one between groups of digits".into());
        }
        if !self.zero_digit.is_digit() {
            return Some(self.zero_digit.problem());
        }
        let (prefix, suffix) = self.around(true);
        (*prefix == self.prefix && *suffix == self.suffix)
            .then(|| "Numbers below 0 would look the same as those above".into())
    }

    /// What stands in front of the digits and after them.
    fn around(&self, is_negative: bool) -> (Cow<'_, str>, Cow<'_, str>) {
        if !is_negative {
            return (self.prefix.as_str().into(), self.suffix.as_str().into());
        }
        let prefix = self.negative_prefix.as_deref().map_or_else(|| format!("-{}", self.prefix).into(), Cow::Borrowed);
        (prefix, self.negative_suffix.as_deref().unwrap_or(&self.suffix).into())
    }

    pub fn print(&self, number: &Decimal) -> String {
        let mut number = number.clone().shifted(self.shift.into());
        if let Some(decimals) = self.decimals {
            number = number.rounded(decimals.into());
        }
        let (whole, mut fraction) = number.digits();
        if self.drop_zeros {
            fraction = fraction.trim_end_matches('0');
        }
        let (prefix, suffix) = self.around(number.is_negative());
        let mut out = prefix.into_owned();
        let larger_groups = if self.grouping == Grouping::Indian { 2 } else { 3 };
        for (i, digit) in whole.char_indices() {
            let left = whole.len() - i;
            if i > 0 && left >= 3 && (left - 3).is_multiple_of(larger_groups) {
                out.push_str(&self.group_mark);
            }
            out.push_str(&self.zero_digit.write(digit.encode_utf8(&mut [0; 4])));
        }
        if !fraction.is_empty() {
            out.push_str(&self.decimal_mark);
            out.push_str(&self.zero_digit.write(fraction));
        }
        out.push_str(&suffix);
        out
    }
}

impl DateFormat {
    /// `language` is that of the document. With a mistake in the pattern, nothing is printed.
    pub fn print(&self, date: Date, language: &str) -> String {
        let language = self.language.as_deref().unwrap_or(language);
        self.pattern
            .as_ref()
            .map(|pattern| pattern.print(date, language, |digits| self.zero_digit.write(digits)))
            .unwrap_or_default()
    }
}

impl BooleanFormat {
    /// Whether one of the two values is printed as nothing.
    pub fn is_silent(&self) -> bool {
        [&self.yes, &self.no].iter().any(|word| word.trim().is_empty())
    }

    pub fn print(&self, value: bool) -> &str {
        if value { &self.yes } else { &self.no }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn format(mut parts: Value, kind: &str) -> Format {
        parts["type"] = kind.into();
        from_value(parts).unwrap()
    }

    fn print(parts: Value, numbers: &[&str]) -> Vec<String> {
        let Format::Number(format) = format(parts, "number") else { panic!() };
        assert_eq!(format.problem(), None);
        numbers.iter().map(|number| format.print(&Decimal::parse(number).unwrap())).collect()
    }

    #[test]
    fn prints_numbers() {
        let numbers = ["1234567.891", "-1234.5", "0", "999.995", "-0.001", "12"];
        for (format, printed) in [
            (json!({}), ["1234567.891", "-1234.5", "0", "999.995", "-0.001", "12"]),
            (
                json!({ "decimals": 2, "groupMark": ",", "prefix": "£" }),
                ["£1,234,567.89", "-£1,234.50", "£0.00", "£1,000.00", "£0.00", "£12.00"],
            ),
            (
                json!({ "decimals": 2, "decimalMark": ",", "groupMark": ".", "suffix": " €" }),
                ["1.234.567,89 €", "-1.234,50 €", "0,00 €", "1.000,00 €", "0,00 €", "12,00 €"],
            ),
            (
                json!({ "decimals": 2, "dropZeros": true, "groupMark": "\u{a0}" }),
                ["1\u{a0}234\u{a0}567.89", "-1\u{a0}234.5", "0", "1\u{a0}000", "0", "12"],
            ),
            (
                json!({ "decimals": 0, "groupMark": ",", "grouping": "indian", "prefix": "₹" }),
                ["₹12,34,568", "-₹1,235", "₹0", "₹1,000", "₹0", "₹12"],
            ),
            (
                json!({ "decimals": 1, "shift": 2, "suffix": "%", "negativePrefix": "(", "negativeSuffix": "%)" }),
                ["123456789.1%", "(123450.0%)", "0.0%", "99999.5%", "(0.1%)", "1200.0%"],
            ),
            (
                json!({ "decimals": 0, "shift": -3, "negativePrefix": "", "negativeSuffix": "-" }),
                ["1235", "1-", "0", "1", "0", "0"],
            ),
            (
                json!({ "decimals": 2, "decimalMark": "٫", "groupMark": "٬", "zeroDigit": "٠" }),
                ["١٬٢٣٤٬٥٦٧٫٨٩", "-١٬٢٣٤٫٥٠", "٠٫٠٠", "١٬٠٠٠٫٠٠", "٠٫٠٠", "١٢٫٠٠"],
            ),
        ] {
            assert_eq!(print(format.clone(), &numbers), printed, "{format}");
        }
        let indian = json!({ "groupMark": ",", "grouping": "indian" });
        assert_eq!(
            print(indian, &["100", "1000", "100000", "1234567890"]),
            ["100", "1,000", "1,00,000", "1,23,45,67,890"]
        );
    }

    #[test]
    fn prints_dates_and_yes_or_no() {
        let print = |parts: Value| {
            let Format::Date(format) = format(parts, "date") else { panic!() };
            format.print(Date::parse("2026-12-24").unwrap(), "de")
        };
        assert_eq!(print(json!({ "pattern": "d. MMMM yyyy" })), "24. Dezember 2026");
        assert_eq!(print(json!({ "pattern": "d MMMM yyyy", "language": "ar-EG", "zeroDigit": "٠" })), "٢٤ ديسمبر ٢٠٢٦");
        let Format::Boolean(paid) = format(json!({ "yes": "paid", "no": "open" }), "boolean") else { panic!() };
        assert_eq!([paid.print(true), paid.print(false)], ["paid", "open"]);
    }

    #[test]
    fn explains_mistakes() {
        for (kind, parts, problem) in [
            ("number", json!({ "decimals": 21 }), "A number can have at most 20 digits after the decimal mark"),
            ("number", json!({ "shift": -21 }), "The decimal mark can move by at most 20 places"),
            (
                "number",
                json!({ "decimalMark": "," , "groupMark": "," }),
                "The decimal mark of a number can't be the same as the one between groups of digits",
            ),
            (
                "number",
                json!({ "decimalMark": "" }),
                "The marks in a number can't be digits, and there has to be a decimal mark",
            ),
            ("number", json!({ "negativePrefix": "" }), "Numbers below 0 would look the same as those above"),
            ("number", json!({ "zeroDigit": "x" }), "\"x\" isn't the digit for 0 in any language"),
            ("date", json!({ "pattern": "d", "zeroDigit": "1" }), "\"1\" isn't the digit for 0 in any language"),
            (
                "date",
                json!({ "pattern": "x" }),
                "The date format \"x\" has x in it, which means nothing. Text goes between two ' signs",
            ),
        ] {
            assert_eq!(format(parts, kind).problem().as_deref(), Some(problem));
        }
        for (wrong, message) in [
            (json!({ "type": "money" }), "unknown format type \"money\""),
            (json!({ "decimals": 2 }), "a format has no \"type\""),
            (json!({ "type": "number", "currency": "EUR" }), "unknown field `currency`"),
            (json!({ "type": "boolean", "yes": "x" }), "missing field `no`"),
        ] {
            let error = from_value::<Format>(wrong).unwrap_err().to_string();
            assert!(error.contains(message), "{error}");
        }
    }
}
