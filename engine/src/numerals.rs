//! Numbers as digits, letters and Roman numerals, as lists and page numbers have them.

use serde::Deserialize;

/// How a number is written. Templates name each kind by its first number.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
pub enum Numerals {
    #[default]
    #[serde(rename = "1")]
    Digits,
    #[serde(rename = "a")]
    SmallLetters,
    #[serde(rename = "A")]
    Letters,
    #[serde(rename = "i")]
    SmallRoman,
    #[serde(rename = "I")]
    Roman,
}

impl Numerals {
    /// The kind whose first number is this one.
    pub fn starting_with(first: char) -> Numerals {
        match first {
            'a' => Numerals::SmallLetters,
            'A' => Numerals::Letters,
            'i' => Numerals::SmallRoman,
            'I' => Numerals::Roman,
            _ => Numerals::Digits,
        }
    }

    /// The same kind, or digits if this number can't be written like this.
    pub fn suited_to(self, number: u32) -> Numerals {
        let is_possible = match self {
            Numerals::Digits => true,
            Numerals::SmallLetters | Numerals::Letters => (1..=26 * 10).contains(&number),
            Numerals::SmallRoman | Numerals::Roman => (1..4000).contains(&number),
        };
        if is_possible { self } else { Numerals::Digits }
    }

    pub fn write(self, number: u32) -> String {
        match self.suited_to(number) {
            Numerals::Digits => number.to_string(),
            Numerals::SmallLetters => letters(number),
            Numerals::Letters => letters(number).to_uppercase(),
            Numerals::SmallRoman => roman(number),
            Numerals::Roman => roman(number).to_uppercase(),
        }
    }
}

/// a to z, then aa, bb and so on, as in Word.
fn letters(number: u32) -> String {
    let index = number - 1;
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

    #[test]
    fn writes_numbers_in_every_kind() {
        let write = |first: char, numbers: &[u32]| {
            let kind = Numerals::starting_with(first);
            numbers.iter().map(|number| kind.write(*number)).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(write('1', &[0, 1, 10, 4000]), "0 1 10 4000");
        assert_eq!(write('a', &[1, 26, 27, 28, 260]), "a z aa bb zzzzzzzzzz");
        assert_eq!(write('I', &[1, 4, 9, 14, 40, 90, 400, 1987, 3999]), "I IV IX XIV XL XC CD MCMLXXXVII MMMCMXCIX");
        assert_eq!(write('i', &[3, 8]), "iii viii");
        // There is no other way to write these.
        assert_eq!((write('A', &[0, 261]), write('i', &[0, 4000])), ("0 261".into(), "0 4000".into()));
    }
}
