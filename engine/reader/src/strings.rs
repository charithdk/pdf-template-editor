//! Reads text that isn't on a page, such as a title or what someone has filled in. It's in UTF-16, UTF-8 or an encoding of
//! its own that is almost the same as Latin-1.

/// Text in one line.
pub fn one_line(text: &[u8]) -> String {
    text_of(text).chars().filter(|c| !c.is_control()).collect::<String>().trim().to_owned()
}

/// Text that can have several lines.
pub fn text_of(text: &[u8]) -> String {
    let units = |read: fn([u8; 2]) -> u16| -> String {
        let units: Vec<u16> = text[2..].chunks_exact(2).map(|pair| read([pair[0], pair[1]])).collect();
        String::from_utf16_lossy(&units)
    };
    match text {
        [0xFE, 0xFF, ..] => units(u16::from_be_bytes),
        [0xFF, 0xFE, ..] => units(u16::from_le_bytes),
        [0xEF, 0xBB, 0xBF, text @ ..] => String::from_utf8_lossy(text).into_owned(),
        _ => text.iter().map(|byte| special_letter(*byte).unwrap_or(char::from(*byte))).collect(),
    }
}

/// The letters of that encoding which are different from Latin-1.
fn special_letter(byte: u8) -> Option<char> {
    const FROM_18: [char; 8] = ['˘', 'ˇ', 'ˆ', '˙', '˝', '˛', '˚', '˜'];
    const FROM_80: [char; 33] = [
        '•', '†', '‡', '…', '—', '–', 'ƒ', '⁄', '‹', '›', '−', '‰', '„', '“', '”', '‘', '’', '‚', '™', 'ﬁ', 'ﬂ', 'Ł',
        'Œ', 'Š', 'Ÿ', 'Ž', 'ı', 'ł', 'œ', 'š', 'ž', '\u{FFFD}', '€',
    ];
    let place = |from: u8| usize::from(byte.wrapping_sub(from));
    FROM_18.get(place(0x18)).or(FROM_80.get(place(0x80))).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_titles() {
        assert_eq!(one_line(b"\xFE\xFF\0R\0\xE9\x20\xAC"), "Ré€");
        assert_eq!(one_line("\u{FEFF}Größe ".as_bytes()), "Größe");
        assert_eq!(one_line(b"\x8DCaf\xE9\x8E \x84 \xA05\0"), "“Café” — €5");
    }
}
