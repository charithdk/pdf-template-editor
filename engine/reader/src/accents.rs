//! Letters that are painted in two parts. Older versions of LaTeX paint a "¨", go back, and paint a "u" below it.

use crate::content::{Content, Kind, Letter};

/// How accents can be written on their own, which letters they belong to, and what they are together.
const ACCENTS: [(&str, &str, &str); 13] = [
    ("`\u{300}", "aeinouAEINOU", "àèìǹòùÀÈÌǸÒÙ"),
    ("´\u{301}", "aceilnorsuyzACEILNORSUYZ", "áćéíĺńóŕśúýźÁĆÉÍĹŃÓŔŚÚÝŹ"),
    ("ˆ^\u{302}", "aceghijosuwyACEGHIJOSUWY", "âĉêĝĥîĵôŝûŵŷÂĈÊĜĤÎĴÔŜÛŴŶ"),
    ("˜~\u{303}", "ainouAINOU", "ãĩñõũÃĨÑÕŨ"),
    ("¨\u{308}", "aeiouyAEIOUY", "äëïöüÿÄËÏÖÜŸ"),
    ("¯ˉ\u{304}", "aeiouAEIOU", "āēīōūĀĒĪŌŪ"),
    ("˘\u{306}", "aegiouAEGIOU", "ăĕğĭŏŭĂĔĞĬŎŬ"),
    ("˙\u{307}", "cegzCEGIZ", "ċėġżĊĖĠİŻ"),
    ("˚\u{30A}", "auAU", "åůÅŮ"),
    ("˝\u{30B}", "ouOU", "őűŐŰ"),
    ("ˇ\u{30C}", "cdeglnrstzCDEGLNRSTZ", "čďěǧľňřšťžČĎĚǦĽŇŘŠŤŽ"),
    ("¸\u{327}", "cgklnrstCGKLNRST", "çģķļņŗşţÇĢĶĻŅŖŞŢ"),
    ("˛\u{328}", "aeiuAEIU", "ąęįųĄĘĮŲ"),
];

/// How far the middle of an accent can be from the middle of its letter, in parts of the size. If one just follows the
/// other, it's more than this.
const REACH: f64 = 0.2;

/// All accents, the letters below them, and what they are together.
pub fn all() -> impl Iterator<Item = [char; 3]> {
    let pairs = |letters: &'static str, together: &'static str| letters.chars().zip(together.chars());
    ACCENTS.iter().flat_map(move |(accents, letters, together)| {
        accents.chars().flat_map(move |accent| pairs(letters, together).map(move |(a, b)| [accent, without_dot(a), b]))
    })
}

/// There's no dot below an accent.
fn without_dot(letter: char) -> char {
    match letter {
        'i' => 'ı',
        'j' => 'ȷ',
        _ => letter,
    }
}

/// Makes both parts one letter. What was the accent is empty then, and in the same place.
pub fn join(content: &mut Content) {
    let Content { atoms, letters, .. } = content;
    let words = atoms.iter().filter_map(|atom| match &atom.kind {
        Kind::Word(word) if word.is_upright => Some(word),
        _ => None,
    });
    let mut before: Option<(usize, usize)> = None;
    for word in words {
        for index in word.letters.clone() {
            let other = before.replace((index, word.font)).filter(|(_, font)| *font == word.font);
            let Some((other, _)) =
                other.filter(|(other, _)| are_together(&letters[*other], &letters[index], word.size))
            else {
                continue;
            };
            for (accent, letter) in [(other, index), (index, other)] {
                let Some(together) = combined(&letters[accent].text, &letters[letter].text) else { continue };
                letters[letter].text = together.to_string().into();
                let Letter { x, y, .. } = letters[letter];
                letters[accent] = Letter { text: "".into(), x, y, advance: 0.0, ..letters[accent] };
                break;
            }
        }
    }
}

fn are_together(a: &Letter, b: &Letter, size: f64) -> bool {
    let middle = |letter: &Letter| letter.x + letter.advance / 2.0;
    (middle(a) - middle(b)).abs() < REACH * size && (a.y - b.y).abs() < 0.5 * size
}

fn combined(accent: &str, letter: &str) -> Option<char> {
    let one = |text: &str| text.chars().next().filter(|first| first.len_utf8() == text.len());
    let (accent, letter) = (one(accent)?, without_dot(one(letter)?));
    all().find(|known| known[..2] == [accent, letter]).map(|[.., together]| together)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_letter_has_its_accent() {
        for (accents, letters, together) in ACCENTS {
            assert_eq!(letters.chars().count(), together.chars().count(), "{accents}");
        }
        assert_eq!(combined("´", "ı"), Some('í'));
        assert_eq!(combined("ˆ", "j"), Some('ĵ'));
        assert_eq!(combined("ˇ", "Z"), Some('Ž'));
        assert_eq!(combined("¸", "u"), None);
        assert_eq!(combined("u", "¨"), None);
    }
}
