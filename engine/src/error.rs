//! Everything that can go wrong, in the one form that every language receives.
//!
//! The wording lives here and not in the libraries, so a mistake reads the same in Java as in the browser.

use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Error {
    pub code: Code,
    /// One or more full sentences, enough on their own for a log file.
    pub message: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub problems: Vec<Problem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    /// The file or document isn't a usable template.
    InvalidTemplate,
    /// The template needs a newer version of the library.
    UnsupportedTemplate,
    /// The data doesn't fit the template's inputs.
    InvalidData,
    /// A font can't be used.
    InvalidFont,
    /// An image can't be used.
    InvalidImage,
    /// `render` was called with options that don't make sense.
    InvalidOptions,
}

/// One thing to fix.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Problem {
    /// Where it is: `items[2].price` in data, `body[4].rows[1]` in a template.
    pub path: String,
    pub code: &'static str,
    /// A full sentence without the closing full stop.
    pub message: String,
}

impl Problem {
    pub fn new(path: impl Into<String>, code: &'static str, message: impl Into<String>) -> Self {
        Problem { path: path.into(), code, message: message.into() }
    }

    /// A letter that can't be printed. Without a path, it's in the template itself.
    pub fn missing_letter(path: Option<&str>, letter: &str) -> Self {
        let message = no_font_has(path.unwrap_or("The template's text"), &[letter]);
        Problem::new(path.unwrap_or(""), "missing-letter", message)
    }
}

/// Says that some letters can't be printed. If there are many, only the first ones are listed.
pub fn no_font_has(place: &str, letters: &[impl AsRef<str>]) -> String {
    const LISTED: usize = 5;
    let count = if letters.len() > LISTED + 1 { LISTED } else { letters.len() };
    let describe = |letter: &str| {
        let codes: Vec<String> = letter.chars().map(|c| format!("U+{:04X}", c as u32)).collect();
        format!("\"{letter}\" ({})", codes.join(" "))
    };
    let mut parts: Vec<String> = letters[..count].iter().map(|letter| describe(letter.as_ref())).collect();
    if letters.len() > count {
        parts.push(format!("{} others", letters.len() - count));
    }
    let list = match &*parts {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        _ => parts.concat(),
    };
    format!("{place} contains {list}, which none of the template's fonts has")
}

impl Error {
    pub fn new(code: Code, message: impl Into<String>) -> Self {
        Error { code, message: message.into(), problems: Vec::new() }
    }

    /// An error made of several problems. The message lists the first ten.
    pub fn from_problems(code: Code, intro: &str, problems: Vec<Problem>) -> Self {
        const SHOWN: usize = 10;
        let mut message = String::from(intro);
        for problem in problems.iter().take(SHOWN) {
            message.push(' ');
            message.push_str(&problem.message);
            message.push('.');
        }
        if problems.len() > SHOWN {
            message.push_str(&format!(" And {} more.", problems.len() - SHOWN));
        }
        Error { code, message, problems }
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
