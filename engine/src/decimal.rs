//! Numbers as people write them: decimal digits, as many as there are. They never become floating point, so nothing gets
//! lost and every language prints the same.

use std::cmp::Ordering;
use std::fmt;

/// Data can say `1e400`, but nobody wants to read that many digits.
const MAX_EXPONENT: i32 = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decimal {
    /// Never set for 0.
    is_negative: bool,
    /// Without zeros in front, apart from 0 itself.
    whole: String,
    /// As many digits as were given, so `12.50` keeps its last zero.
    fraction: String,
}

impl Decimal {
    /// Reads numbers such as `-12.50` or `1.5e3`, which is how JSON writes them.
    pub fn parse(text: &str) -> Option<Decimal> {
        let (is_negative, rest) = match text.strip_prefix('-') {
            Some(rest) => (true, rest),
            None => (false, text),
        };
        let (mantissa, exponent) = match rest.split_once(['e', 'E']) {
            Some((mantissa, exponent)) => (mantissa, exponent.parse::<i32>().ok()?),
            None => (rest, 0),
        };
        let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
        let only_digits = |text: &str| text.bytes().all(|byte| byte.is_ascii_digit());
        let has_all_digits = !whole.is_empty() && (!mantissa.contains('.') || !fraction.is_empty());
        if !has_all_digits || !only_digits(whole) || !only_digits(fraction) || exponent.abs() > MAX_EXPONENT {
            return None;
        }
        Some(Decimal::new(is_negative, whole, fraction).shifted(exponent))
    }

    fn new(is_negative: bool, whole: &str, fraction: &str) -> Decimal {
        let whole = whole.trim_start_matches('0');
        let is_zero = whole.is_empty() && fraction.bytes().all(|digit| digit == b'0');
        let whole = if whole.is_empty() { "0" } else { whole };
        Decimal { is_negative: is_negative && !is_zero, whole: whole.into(), fraction: fraction.into() }
    }

    /// Moves the decimal point to the right, or to the left if `places` is below 0.
    pub fn shifted(self, places: i32) -> Decimal {
        let mut digits = format!("{}{}", self.whole, self.fraction);
        let mut point = self.whole.len() as i32 + places;
        if point < 0 {
            digits.insert_str(0, &"0".repeat(-point as usize));
            point = 0;
        }
        while (digits.len() as i32) < point {
            digits.push('0');
        }
        let (whole, fraction) = digits.split_at(point as usize);
        Decimal::new(self.is_negative, whole, fraction)
    }

    /// The number with exactly this many digits after the point. Halves are rounded away from 0.
    pub fn rounded(self, places: usize) -> Decimal {
        if self.fraction.len() <= places {
            let fraction = format!("{:0<places$}", self.fraction);
            return Decimal { fraction, ..self };
        }
        let (kept, rest) = self.fraction.split_at(places);
        let mut digits = format!("{}{kept}", self.whole).into_bytes();
        if rest.as_bytes()[0] >= b'5' {
            let nines = digits.iter().rev().take_while(|digit| **digit == b'9').count();
            let last = digits.len() - nines;
            digits[last..].fill(b'0');
            match last.checked_sub(1) {
                Some(last) => digits[last] += 1,
                None => digits.insert(0, b'1'),
            }
        }
        let digits: String = digits.into_iter().map(char::from).collect();
        let (whole, fraction) = digits.split_at(digits.len() - places);
        Decimal::new(self.is_negative, whole, fraction)
    }

    pub fn is_negative(&self) -> bool {
        self.is_negative
    }

    /// The digits before and after the point.
    pub fn digits(&self) -> (&str, &str) {
        (&self.whole, &self.fraction)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let Decimal { is_negative, whole, fraction } = self;
        let (sign, point) = (if *is_negative { "-" } else { "" }, if fraction.is_empty() { "" } else { "." });
        write!(f, "{sign}{whole}{point}{fraction}")
    }
}

impl Decimal {
    /// Which number is larger. `1.5` and `1.50` are the same.
    pub fn compare(&self, other: &Decimal) -> Ordering {
        let size = |number: &Decimal| {
            (number.whole.len(), number.whole.clone(), number.fraction.trim_end_matches('0').to_string())
        };
        match (self.is_negative, other.is_negative) {
            (false, true) => Ordering::Greater,
            (true, false) => Ordering::Less,
            (false, false) => size(self).cmp(&size(other)),
            (true, true) => size(other).cmp(&size(self)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(text: &str) -> Decimal {
        Decimal::parse(text).unwrap_or_else(|| panic!("{text}"))
    }

    #[test]
    fn writes_numbers_as_people_do() {
        for (given, printed) in [
            ("12.50", "12.50"),
            ("0", "0"),
            ("-0", "0"),
            ("-0.00", "0.00"),
            ("007", "7"),
            ("1e3", "1000"),
            ("1.5E+3", "1500"),
            ("1.25e1", "12.5"),
            ("1e-7", "0.0000001"),
            ("12.5e-1", "1.25"),
            ("-3.10", "-3.10"),
            ("0.05e1", "0.5"),
            ("123456789012345678901234567890.12", "123456789012345678901234567890.12"),
        ] {
            assert_eq!(decimal(given).to_string(), printed, "{given}");
        }
        for wrong in ["", "-", ".", "1.", ".5", "1,5", "abc", "1e", "1e401", "1e++5", "0x10", "1 2", "NaN", "--1", "+1"]
        {
            assert_eq!(Decimal::parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn rounds_and_shifts_without_losing_anything() {
        for (given, places, printed) in [
            ("1.005", 2, "1.01"),
            ("1.004", 2, "1.00"),
            ("-1.005", 2, "-1.01"),
            ("-0.004", 2, "0.00"),
            ("9.995", 2, "10.00"),
            ("999.5", 0, "1000"),
            ("0.5", 0, "1"),
            ("0.4999", 0, "0"),
            ("12", 3, "12.000"),
            ("0.05", 1, "0.1"),
            ("123456789012345678901234567890.125", 2, "123456789012345678901234567890.13"),
        ] {
            assert_eq!(decimal(given).rounded(places).to_string(), printed, "{given}");
        }
        for (given, places, printed) in
            [("0.2", 2, "20"), ("0.075", 2, "7.5"), ("-1234567", -3, "-1234.567"), ("5", -3, "0.005"), ("0", 2, "0")]
        {
            assert_eq!(decimal(given).shifted(places).to_string(), printed, "{given}");
        }
    }

    #[test]
    fn compares_numbers_and_not_their_spelling() {
        let sorted = ["-10.5", "-9", "-0.5", "0", "0.05", "0.5", "9", "10", "10.01"];
        for (i, a) in sorted.iter().enumerate() {
            for (j, b) in sorted.iter().enumerate() {
                assert_eq!(decimal(a).compare(&decimal(b)), i.cmp(&j), "{a} and {b}");
            }
        }
        assert_eq!(decimal("1.50").compare(&decimal("01.5")), Ordering::Equal);
        assert_eq!(decimal("-0.0").compare(&decimal("0")), Ordering::Equal);
    }
}
