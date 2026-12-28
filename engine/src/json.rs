//! Reads the JSON that the libraries pass on.

use serde::de::DeserializeOwned;
use std::borrow::Cow;

/// Reads JSON, also if there are halves of letters in it. Strings in JavaScript and Java can have those, mostly at the
/// end after they were cut off. They can't be printed, so they become the character for broken text, which isn't either.
pub fn read<T: DeserializeOwned>(json: &str) -> serde_json::Result<T> {
    serde_json::from_str(&mend(json))
}

/// Letters such as emojis are written as a pair of escapes: `\ud83d\ude00`. One alone isn't valid. The length stays the
/// same, because the editor counts positions in the text.
fn mend(json: &str) -> Cow<'_, str> {
    let escape = |at: usize| {
        let digits = json.get(at..at + 6)?.strip_prefix("\\u")?;
        u16::from_str_radix(digits, 16).ok()
    };
    let mut halves = Vec::new();
    let mut at = 0;
    while let Some(distance) = json.as_bytes().get(at..).and_then(|rest| rest.iter().position(|&byte| byte == b'\\')) {
        at += distance;
        match (escape(at), escape(at + 6)) {
            (Some(0xd800..=0xdbff), Some(0xdc00..=0xdfff)) => at += 12,
            (Some(0xd800..=0xdfff), _) => {
                halves.push(at);
                at += 6;
            }
            _ => at += 2,
        }
    }
    if halves.is_empty() {
        return Cow::Borrowed(json);
    }
    let mut mended = json.to_string();
    for at in halves {
        mended.replace_range(at..at + 6, "\\ufffd");
    }
    Cow::Owned(mended)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mends_halves_of_letters() {
        for (json, text) in [
            (r#""\ud83d\ude00 a\\ud83d é\n""#, "😀 a\\ud83d é\n"),
            (r#""cut \ud83d""#, "cut \u{fffd}"),
            (r#""\uDE00\ud83d\uD83D\ude00\ud83d\n""#, "\u{fffd}\u{fffd}😀\u{fffd}\n"),
        ] {
            assert_eq!(read::<String>(json).unwrap(), text);
        }
        for wrong in [r#""\ud83"#, r#""\"#, r#""\ud83d"#, r#""\é""#, "\"\\u+d83\"", r#""\ud83d\u""#] {
            assert!(read::<String>(wrong).is_err(), "{wrong}");
        }
    }
}
