//! Turns text into QR codes and barcodes: which parts of them are dark.

use qrcodegen::{QrCode, QrCodeEcc};
use serde::Deserialize;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum BarcodeKind {
    #[serde(rename = "qr")]
    Qr,
    #[serde(rename = "code-128")]
    Code128,
    #[serde(rename = "code-39")]
    Code39,
    #[serde(rename = "ean-13")]
    Ean13,
    #[serde(rename = "ean-8")]
    Ean8,
    #[serde(rename = "upc-a")]
    UpcA,
    #[serde(rename = "itf-14")]
    Itf14,
}

/// The dark parts of a code, on a grid of equal columns and rows. A barcode has one row.
#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    pub columns: usize,
    pub rows: usize,
    pub bars: Vec<Bar>,
    /// What people read below a barcode. Numbers have their check digit.
    pub text: String,
}

/// Some dark fields next to each other in one row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bar {
    pub column: usize,
    pub row: usize,
    pub width: usize,
}

impl BarcodeKind {
    pub fn name(self) -> &'static str {
        match self {
            BarcodeKind::Qr => "QR code",
            BarcodeKind::Code128 => "Code 128 barcode",
            BarcodeKind::Code39 => "Code 39 barcode",
            BarcodeKind::Ean13 => "EAN-13 barcode",
            BarcodeKind::Ean8 => "EAN-8 barcode",
            BarcodeKind::UpcA => "UPC-A barcode",
            BarcodeKind::Itf14 => "ITF-14 barcode",
        }
    }

    /// Something that such a code can hold. The editor shows it as long as the real content is unknown.
    pub fn example(self) -> &'static str {
        match self {
            BarcodeKind::Qr => "https://example.com",
            BarcodeKind::Code128 | BarcodeKind::Code39 => "EXAMPLE",
            BarcodeKind::Ean13 => "2000000000008",
            BarcodeKind::Ean8 => "20000004",
            BarcodeKind::UpcA => "200000000004",
            BarcodeKind::Itf14 => "20000000000004",
        }
    }

    /// What's wrong with a text for this kind of code.
    pub fn problem(self, text: &str) -> Option<String> {
        self.encode(text).err().map(|reason| format!("The {} {reason}", self.name()))
    }

    /// Makes the code. The error says what's wrong with the text, in words that go after the name of the code.
    pub fn encode(self, text: &str) -> Result<Symbol, String> {
        match self {
            BarcodeKind::Qr => qr(text),
            BarcodeKind::Code128 => code_128(text),
            BarcodeKind::Code39 => code_39(text),
            BarcodeKind::Ean13 => Ok(ean_13(&number::<13>(text)?)),
            BarcodeKind::Ean8 => Ok(ean_8(&number::<8>(text)?)),
            BarcodeKind::UpcA => Ok(upc_a(&number::<12>(text)?)),
            BarcodeKind::Itf14 => Ok(itf_14(&number::<14>(text)?)),
        }
    }
}

fn qr(text: &str) -> Result<Symbol, String> {
    let code = QrCode::encode_text(text, QrCodeEcc::Medium).map_err(|_| "has too much text".to_string())?;
    let size = code.size();
    let mut bars = Vec::new();
    for row in 0..size {
        let dark: Vec<bool> = (0..size).map(|column| code.get_module(column, row)).collect();
        add_row(&mut bars, row as usize, dark.into_iter().map(|is_dark| (is_dark, 1)));
    }
    Ok(Symbol { columns: size as usize, rows: size as usize, bars, text: text.to_string() })
}

/// Adds the dark parts of a row. Neighbours become one bar.
fn add_row(bars: &mut Vec<Bar>, row: usize, parts: impl IntoIterator<Item = (bool, usize)>) -> usize {
    let mut column = 0;
    let mut was_dark = false;
    for (is_dark, width) in parts {
        match bars.last_mut() {
            Some(last) if is_dark && was_dark => last.width += width,
            _ if is_dark => bars.push(Bar { column, row, width }),
            _ => {}
        }
        column += width;
        was_dark = is_dark;
    }
    column
}

/// A barcode from the widths of its bars and the gaps between them, starting with a bar.
fn barcode(widths: impl IntoIterator<Item = usize>, text: String) -> Symbol {
    let mut bars = Vec::new();
    let columns = add_row(&mut bars, 0, widths.into_iter().enumerate().map(|(i, width)| (i % 2 == 0, width)));
    Symbol { columns, rows: 1, bars, text }
}

fn widths(pattern: &str) -> impl Iterator<Item = usize> {
    pattern.bytes().map(|width| usize::from(width - b'0'))
}

fn cannot_contain(letter: char) -> String {
    if letter.is_control() {
        format!("can't contain U+{:04X}", letter as u32)
    } else {
        format!("can't contain \"{letter}\"")
    }
}

/// The digits of a number whose last one checks the others. A missing one isn't added, because there would be no way to
/// tell a number without it from a shorter one of another kind.
fn number<const LENGTH: usize>(text: &str) -> Result<[usize; LENGTH], String> {
    // People write ISBNs and the like in groups.
    let digits = text.chars().filter(|c| !matches!(c, ' ' | '-')).map(|c| c.to_digit(10).map(|digit| digit as usize));
    let digits: Option<[usize; LENGTH]> = digits.collect::<Option<Vec<_>>>().and_then(|all| all.try_into().ok());
    let Some(digits) = digits else {
        return Err(format!("must have {LENGTH} digits, not \"{}\"", shortened(text)));
    };
    // From the right, every other digit counts three times.
    let sum: usize = digits.iter().rev().enumerate().map(|(i, digit)| digit * (1 + i % 2 * 2)).sum();
    let check = (digits[LENGTH - 1] + 10 - sum % 10) % 10;
    if check != digits[LENGTH - 1] {
        return Err(format!("has the wrong check digit: \"{text}\" should end with {check}"));
    }
    Ok(digits)
}

fn shortened(text: &str) -> String {
    let short: String = text.chars().take(40).collect();
    if short.len() < text.len() { format!("{short}...") } else { short }
}

fn spelled(digits: &[usize]) -> String {
    digits.iter().map(|digit| digit.to_string()).collect()
}

/// The widths of gap, bar, gap and bar for each digit on the left side of an EAN code. On the right side, the same
/// widths are bar, gap, bar and gap.
const EAN: [&str; 10] = ["3211", "2221", "2122", "1411", "1132", "1231", "1114", "1312", "1213", "3112"];
/// The first digit of an EAN-13 code isn't drawn. It says which of the next six have their widths the other way round.
const TURNED: [u8; 10] =
    [0b000000, 0b001011, 0b001101, 0b001110, 0b010011, 0b011001, 0b011100, 0b010101, 0b010110, 0b011010];

fn ean_13(digits: &[usize; 13]) -> Symbol {
    ean(&digits[1..7], &digits[7..], TURNED[digits[0]], spelled(digits))
}

/// The same as an EAN-13 code that starts with 0, but without that people see it.
fn upc_a(digits: &[usize; 12]) -> Symbol {
    ean(&digits[..6], &digits[6..], TURNED[0], spelled(digits))
}

fn ean_8(digits: &[usize; 8]) -> Symbol {
    ean(&digits[..4], &digits[4..], TURNED[0], spelled(digits))
}

fn ean(left: &[usize], right: &[usize], turned: u8, text: String) -> Symbol {
    let mut all = String::from("111");
    for (i, digit) in left.iter().enumerate() {
        if turned >> (left.len() - 1 - i) & 1 == 1 {
            all.extend(EAN[*digit].chars().rev());
        } else {
            all.push_str(EAN[*digit]);
        }
    }
    all.push_str("11111");
    right.iter().for_each(|digit| all.push_str(EAN[*digit]));
    all.push_str("111");
    barcode(widths(&all), text)
}

/// The widths of the five bars or gaps of a digit.
const ITF: [&str; 10] = ["22552", "52225", "25225", "55222", "22525", "52522", "25522", "22255", "52252", "25252"];

/// Two digits lie in each other: one is in the bars, the other in the gaps. Wide ones are 2.5 times as wide as others.
fn itf_14(digits: &[usize; 14]) -> Symbol {
    let mut all = String::from("2222");
    for pair in digits.chunks(2) {
        for (bar, gap) in ITF[pair[0]].chars().zip(ITF[pair[1]].chars()) {
            all.extend([bar, gap]);
        }
    }
    all.push_str("522");
    barcode(widths(&all), spelled(digits))
}

const CODE_39: &str = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ-. $/+%";
/// Which of the five bars and four gaps of a character are wide, from left to right.
const CODE_39_WIDE: [u16; 43] = [
    0o064, 0o441, 0o141, 0o540, 0o061, 0o460, 0o160, 0o045, 0o444, 0o144, 0o411, 0o111, 0o510, 0o031, 0o430, 0o130,
    0o015, 0o414, 0o114, 0o034, 0o403, 0o103, 0o502, 0o023, 0o422, 0o122, 0o007, 0o406, 0o106, 0o026, 0o601, 0o301,
    0o700, 0o221, 0o620, 0o320, 0o205, 0o604, 0o304, 0o250, 0o242, 0o212, 0o052,
];
/// The same for the start and the end.
const CODE_39_EDGE: u16 = 0o224;

fn code_39(text: &str) -> Result<Symbol, String> {
    let mut characters = vec![CODE_39_EDGE];
    for letter in text.chars() {
        let index = CODE_39.find(letter).ok_or_else(|| cannot_contain(letter))?;
        characters.push(CODE_39_WIDE[index]);
    }
    characters.push(CODE_39_EDGE);
    let widths = characters.iter().flat_map(|wide| {
        let parts = (0..9).rev().map(move |part| if wide >> part & 1 == 1 { 3 } else { 1 });
        parts.chain([1]) // the gap to the next character
    });
    Ok(barcode(widths.take(characters.len() * 10 - 1), text.to_string()))
}

/// Three bars and three gaps for each of the 106 values. The end has one more bar.
const CODE_128: [&str; 107] = [
    "212222", "222122", "222221", "121223", "121322", "131222", "122213", "122312", "132212", "221213", "221312",
    "231212", "112232", "122132", "122231", "113222", "123122", "123221", "223211", "221132", "221231", "213212",
    "223112", "312131", "311222", "321122", "321221", "312212", "322112", "322211", "212123", "212321", "232121",
    "111323", "131123", "131321", "112313", "132113", "132311", "211313", "231113", "231311", "112133", "112331",
    "132131", "113123", "113321", "133121", "313121", "211331", "231131", "213113", "213311", "213131", "311123",
    "311321", "331121", "312113", "312311", "332111", "314111", "221411", "431111", "111224", "111422", "121124",
    "121421", "141122", "141221", "112214", "112412", "122114", "122411", "142112", "142211", "241211", "221114",
    "413111", "241112", "134111", "111242", "121142", "121241", "114212", "124112", "124211", "411212", "421112",
    "421211", "212141", "214121", "412121", "111143", "111341", "131141", "114113", "114311", "411113", "411311",
    "113141", "114131", "311141", "411131", "211412", "211214", "211232", "2331112",
];
/// Changes between single characters and pairs of digits, or says with which of them the code starts.
const TO_PAIRS: usize = 99;
const TO_SINGLE: usize = 100;
const START_SINGLE: usize = 104;
const START_PAIRS: usize = 105;
const STOP: usize = 106;

fn code_128(text: &str) -> Result<Symbol, String> {
    if let Some(letter) = text.chars().find(|c| !matches!(c, ' '..='~')) {
        return Err(cannot_contain(letter));
    }
    let bytes = text.as_bytes();
    let is_pair = |i: usize| bytes.get(i..i + 2).is_some_and(|pair| pair.iter().all(u8::is_ascii_digit));
    // How many values it takes from each place to the end, if a single character comes next and if it's a pair.
    let mut needed = vec![[0, 0]; bytes.len() + 2];
    let going_on = |[single, pair]: [usize; 2]| [single.min(pair + 1), pair.min(single + 1)];
    for i in (0..bytes.len()).rev() {
        let [single, _] = going_on(needed[i + 1]);
        let [_, pair] = going_on(needed[i + 2]);
        needed[i] = [1 + single, if is_pair(i) { 1 + pair } else { usize::MAX / 2 }];
    }
    let mut in_pairs = needed[0][1] < needed[0][0];
    let mut values = vec![if in_pairs { START_PAIRS } else { START_SINGLE }];
    let mut i = 0;
    while i < bytes.len() {
        let [single, pair] = needed[i];
        let is_shorter = if in_pairs { single + 1 < pair } else { pair + 1 < single };
        if is_shorter {
            values.push(if in_pairs { TO_SINGLE } else { TO_PAIRS });
            in_pairs = !in_pairs;
        }
        if in_pairs {
            values.push(usize::from(bytes[i] - b'0') * 10 + usize::from(bytes[i + 1] - b'0'));
            i += 2;
        } else {
            values.push(usize::from(bytes[i] - b' '));
            i += 1;
        }
    }
    let sum: usize = values.iter().enumerate().map(|(i, value)| i.max(1) * value).sum();
    values.extend([sum % 103, STOP]);
    Ok(barcode(values.iter().flat_map(|value| widths(CODE_128[*value])), text.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dark fields as 1 and light ones as 0.
    fn drawn(kind: BarcodeKind, text: &str) -> String {
        let symbol = kind.encode(text).unwrap();
        let is_dark = |column: usize| symbol.bars.iter().any(|b| (b.column..b.column + b.width).contains(&column));
        (0..symbol.columns).map(|column| if is_dark(column) { '1' } else { '0' }).collect()
    }

    /// The reader of another project, zxing-cpp, was used to check that these codes hold these texts.
    #[test]
    fn draws_known_barcodes() {
        let known = [
            (
                BarcodeKind::Code128,
                "EXAMPLE",
                "1101001000010001101000111000101101010001100010111011000111011101101000110111010001101000111000110101100011101011",
            ),
            (
                BarcodeKind::Code39,
                "EXAMPLE",
                "10001011101110101110101110001010100010111010111011101010001011101110111010100010101110111010001010111010100011101110101110001010100010111011101",
            ),
            (
                BarcodeKind::Ean13,
                "2000000000008",
                "10100011010001101010011101001110001101010011101010111001011100101110010111001011100101001000101",
            ),
            (BarcodeKind::Ean8, "20000004", "1010010011000110100011010001101010101110010111001011100101011100101"),
            (
                BarcodeKind::UpcA,
                "200000000004",
                "10100100110001101000110100011010001101000110101010111001011100101110010111001011100101011100101",
            ),
            (
                BarcodeKind::Itf14,
                "20000000000004",
                "1100110011001111100110000011000001111100110011001111100000111110000011001100110011111000001111100000110011001100111110000011111000001100110011001111100000111110000011001100110011111000001111100000110011001100111110000011111001100000111110011",
            ),
        ];
        for (kind, text, expected) in known {
            assert_eq!(drawn(kind, text), expected, "{kind:?}");
        }
    }

    #[test]
    fn draws_qr_codes_as_rows_of_bars() {
        let symbol = BarcodeKind::Qr.encode("https://example.com").unwrap();
        assert_eq!((symbol.columns, symbol.rows), (25, 25));
        // The square in the top left corner.
        let corner = symbol.bars.iter().filter(|bar| bar.row < 7 && bar.column < 7).map(|bar| (bar.column, bar.width));
        let [edge, sides, middle] = [vec![(0, 7)], vec![(0, 1), (6, 1)], vec![(0, 1), (2, 3), (6, 1)]];
        assert_eq!(
            corner.collect::<Vec<_>>(),
            [&edge, &sides, &middle, &middle, &middle, &sides, &edge].map(|row| row.clone()).concat()
        );
        assert!(BarcodeKind::Qr.encode("Grüße 你好 🙂").is_ok());
    }

    #[test]
    fn makes_code_128_as_short_as_possible() {
        // A start, a check character and the end take 35 columns, and everything else 11.
        let characters = |text: &str| (BarcodeKind::Code128.encode(text).unwrap().columns - 35) / 11;
        assert_eq!(characters("AB"), 2);
        assert_eq!(characters("123456"), 3);
        assert_eq!(characters("12345"), 4, "pairs, a change, and one digit");
        assert_eq!(characters("A12B"), 4, "changing takes more than it saves");
        assert_eq!(characters("A12345678B"), 8);
        assert_eq!(characters(""), 0);
    }

    #[test]
    fn checks_the_last_digit() {
        let read = |kind: BarcodeKind, text: &str| kind.encode(text).map(|symbol| symbol.text);
        assert_eq!(read(BarcodeKind::Ean13, "978-3-16-148410-0").unwrap(), "9783161484100");
        assert_eq!(read(BarcodeKind::UpcA, "0 36000 29145 2").unwrap(), "036000291452");
        assert_eq!(
            read(BarcodeKind::Ean13, "4006381333932").unwrap_err(),
            "has the wrong check digit: \"4006381333932\" should end with 1"
        );
        // It would be a different number with a check digit added to it.
        assert_eq!(read(BarcodeKind::Ean13, "036000291452").unwrap_err(), "must have 13 digits, not \"036000291452\"");
        assert_eq!(read(BarcodeKind::Itf14, "abc").unwrap_err(), "must have 14 digits, not \"abc\"");
        for example in ["2000000000008", "٤٠٠٦٣٨١٣٣٣٩٣١"] {
            assert_eq!(read(BarcodeKind::Ean13, example).is_ok(), example.is_ascii(), "{example}");
        }
    }

    #[test]
    fn says_what_a_code_cannot_hold() {
        let reason = |kind: BarcodeKind, text: &str| kind.encode(text).unwrap_err();
        assert_eq!(reason(BarcodeKind::Code39, "ab"), "can't contain \"a\"");
        assert_eq!(reason(BarcodeKind::Code39, "A*"), "can't contain \"*\"");
        assert_eq!(reason(BarcodeKind::Code128, "Café"), "can't contain \"é\"");
        assert_eq!(reason(BarcodeKind::Code128, "a\tb"), "can't contain U+0009");
        assert_eq!(reason(BarcodeKind::Qr, &"long ".repeat(1000)), "has too much text");
        assert_eq!(
            reason(BarcodeKind::Ean8, &"9".repeat(50)),
            format!("must have 8 digits, not \"{}...\"", "9".repeat(40))
        );
    }

    #[test]
    fn has_an_example_of_every_kind() {
        use BarcodeKind::*;
        for kind in [Qr, Code128, Code39, Ean13, Ean8, UpcA, Itf14] {
            assert_eq!(kind.encode(kind.example()).unwrap().text, kind.example());
        }
    }
}
