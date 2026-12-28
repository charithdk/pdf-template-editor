//! What the names of fonts say: which family they belong to, and whether they are bold or italic.

use hayro_interpret::hayro_syntax::object::{Array, Dict, Name, Number, String as Text};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Face {
    pub family: String,
    pub is_bold: bool,
    pub is_italic: bool,
    pub is_mono: bool,
    pub is_serif: bool,
    /// Fonts whose letters are drawings are only the same if this is, whatever they are called. Browsers write variable
    /// fonts like that.
    pub instance: Option<String>,
}

impl Face {
    pub fn new(font: &Dict<'static>) -> Self {
        let inner = font.get::<Array>(b"DescendantFonts").and_then(|fonts| fonts.iter::<Dict>().next());
        let descriptor = inner.as_ref().unwrap_or(font).get::<Dict>(b"FontDescriptor").unwrap_or_default();
        let name = |dict: &Dict, key: &[u8]| {
            dict.get::<Name>(key)
                .map(|name| String::from_utf8_lossy(&name).into_owned())
                .filter(|name| !name.is_empty())
        };
        let full = name(font, b"BaseFont").or_else(|| name(&descriptor, b"FontName")).unwrap_or_default();
        let (instance, full) = match full.split_once('+') {
            Some((prefix, rest)) if prefix.len() == 6 => (Some(prefix.to_owned()), rest.to_owned()),
            _ if full.is_empty() => (font.obj_id().map(|id| format!("{id:?}")), full),
            _ => (None, full),
        };
        // Fonts with many letters often have the name of their encoding at the end.
        let encoding = font.get::<Name>(b"Encoding").map(|name| format!("-{}", String::from_utf8_lossy(&name)));
        let full = encoding.and_then(|encoding| Some(full.strip_suffix(&encoding)?.to_owned())).unwrap_or(full);
        let flags = descriptor.get::<u32>(b"Flags").unwrap_or(0);
        let number = |key: &[u8]| descriptor.get::<Number>(key).map(|number| number.as_f64());
        let has = |bit: u32| flags & (1 << (bit - 1)) != 0;
        let is_drawn = font.get::<Name>(b"Subtype").as_deref() == Some(b"Type3");
        let mut face = parse(&full);
        face.is_bold |= has(19) || number(b"FontWeight").is_some_and(|weight| weight >= 700.0);
        face.is_italic |= has(7) || number(b"ItalicAngle").is_some_and(|angle| angle.abs() > 0.5);
        face.is_mono |= has(1);
        face.is_serif |= has(2) && !has(1);
        let family =
            descriptor.get::<Text>(b"FontFamily").map(|text| String::from_utf8_lossy(text.as_bytes()).into_owned());
        let family = family.filter(|family| family.is_ascii() && family.len() > 1);
        if !is_drawn {
            // The one with spaces is easier to read.
            if let Some(family) = family.filter(|family| plain(family) == plain(&face.family)) {
                face.family = family;
            }
            return face;
        }
        face.instance = instance;
        // The name is the one of the whole variable font. These say which of its weights and widths it is.
        if let (Some(family), Some(weight)) = (family, number(b"FontWeight")) {
            face.is_bold = weight >= 600.0;
            face.family = family;
            let width = name(&descriptor, b"FontStretch").filter(|width| width != "Normal").map(|width| spaced(&width));
            for word in [width.as_deref(), name_of(weight)].into_iter().flatten() {
                face.family.push(' ');
                face.family.push_str(word);
            }
        }
        face
    }
}

/// What a weight is called, except for regular and bold.
fn name_of(weight: f64) -> Option<&'static str> {
    match weight.round() as i64 {
        ..150 => Some("Thin"),
        150..250 => Some("Extra Light"),
        250..350 => Some("Light"),
        350..450 => None,
        450..550 => Some("Medium"),
        550..650 => Some("Semibold"),
        650..750 => None,
        750..850 => Some("Extra Bold"),
        850.. => Some("Black"),
    }
}

/// A name without anything that people write in different ways.
pub fn plain(family: &str) -> String {
    family.chars().filter(|char| char.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// Takes the name of a font apart, such as `TimesNewRomanPS-BoldItalicMT`.
fn parse(name: &str) -> Face {
    let mut face = Face {
        family: String::new(),
        is_bold: false,
        is_italic: false,
        is_mono: false,
        is_serif: false,
        instance: None,
    };
    let name = name.trim_start_matches(|char: char| !char.is_alphanumeric());
    // Variable fonts can have the values of their axes behind their names. And old programs don't use Unicode.
    let name = name.split_once('_').filter(|(_, axes)| axes.contains("wght")).map_or(name, |(name, _)| name);
    let name = if name.contains('\u{FFFD}') { "Font" } else { name };
    // Some programs put a number at the end, so that no two fonts have the same name.
    let name = match name.rsplit_once('-') {
        Some((rest, number)) if !rest.is_empty() && number.chars().all(|char| char.is_ascii_digit()) => rest,
        _ => name,
    };
    let (family, mut style) = match name.split_once([',', '-']) {
        Some((family, style)) if !family.is_empty() => (family.to_owned(), style.to_owned()),
        _ => (name.to_owned(), String::new()),
    };
    let mut family = family.strip_suffix("PSMT").or(family.strip_suffix("PS")).unwrap_or(&family).to_owned();
    family = family.strip_suffix("MT").filter(|rest| rest.len() > 3).unwrap_or(&family).to_owned();
    if let Some(tex) = tex(&family) {
        return tex;
    }
    // Without a separator, the style can be at the end of the family.
    if style.is_empty() {
        for word in ["BoldItalic", "BoldOblique", "Bold", "Italic", "Oblique", "Regular"] {
            if let Some(rest) = family.strip_suffix(word).filter(|rest| rest.len() > 2) {
                style = word.to_owned();
                family = rest.trim_end().to_owned();
                break;
            }
        }
    }
    let mut rest = style.strip_suffix("MT").unwrap_or(&style).to_owned();
    for word in ["Italic", "Oblique", "Kursiv", "Slanted", "Ital", "It"] {
        if rest.ends_with(word) || rest.contains("Italic") || rest.contains("Oblique") {
            face.is_italic = true;
            rest = rest.replace(word, "");
        }
    }
    // Other weights are families of their own, but the heavy ones still count as bold.
    let other = ["Semi", "Demi", "Extra", "Ultra", "Black", "Heavy"];
    let has_other = other.iter().any(|word| rest.contains(word)) && !rest.contains("Light");
    face.is_bold = has_other;
    if rest.contains("Bold") && !has_other {
        face.is_bold = true;
        rest = rest.replace("Bold", "");
    } else if rest == "Bd" || (rest.starts_with("Medi") && family.starts_with("Nimbus")) {
        face.is_bold = true;
        rest.clear();
    }
    let rest = ["Regular", "Roman", "Normal", "Book", "Reg"].iter().fold(rest, |rest, word| rest.replace(word, ""));
    let rest = rest.trim_matches(|char: char| !char.is_alphanumeric()).to_owned();
    face.family = spaced(&family);
    if rest.len() > 2 {
        face.family = format!("{} {}", face.family, spaced(&rest));
    }
    let known = plain(&face.family);
    face.is_mono = ["courier", "mono", "consol", "typewriter", "menlo", "code"].iter().any(|word| known.contains(word));
    let serifs = [
        "times",
        "serif",
        "garamond",
        "georgia",
        "cambria",
        "palatino",
        "bookman",
        "century",
        "caladea",
        "minion",
        "baskerville",
        "roman",
        "caslon",
        "didot",
        "merriweather",
        "playfair",
        "lora",
    ];
    face.is_serif = !known.contains("sans") && serifs.iter().any(|word| known.contains(word));
    face
}

/// The fonts of TeX have short names, such as `CMBX12`.
fn tex(name: &str) -> Option<Face> {
    let letters: String = name.chars().take_while(char::is_ascii_alphabetic).collect::<String>().to_uppercase();
    let digits = &name[letters.len()..];
    // The size that the letters were made for. Some have it in hundredths.
    let size: u32 = digits.parse().ok()?;
    let size = if digits.len() > 3 { size / 100 } else { size };
    let kind = ["CM", "SF", "EC", "LM"].iter().find_map(|start| letters.strip_prefix(start))?;
    let (is_bold, is_italic, is_mono, is_sans) = match kind {
        "R" | "RM" | "CSC" | "CC" => (false, false, false, false),
        "BX" | "B" | "RB" => (true, false, false, false),
        "TI" | "SL" | "RI" | "MI" => (false, true, false, false),
        "BXTI" | "BXSL" | "BI" | "MIB" => (true, true, false, false),
        "TT" | "SLTT" => (false, false, true, false),
        "SS" | "SSI" => (false, kind == "SSI", false, true),
        "SSBX" | "SSDC" | "SX" => (true, false, false, true),
        _ => return None,
    };
    let family = match (is_mono, is_sans) {
        (true, _) => "Computer Modern Typewriter",
        (_, true) => "Computer Modern Sans",
        _ => "Computer Modern",
    };
    let is_serif = !is_mono && !is_sans;
    Some(Face { family: format!("{family} {size}"), is_bold, is_italic, is_mono, is_serif, instance: None })
}

/// Puts spaces between the words of a name that is written like `LiberationSans`.
fn spaced(name: &str) -> String {
    let chars: Vec<char> = name.replace(['_', '-'], " ").chars().collect();
    let mut out = String::new();
    for (i, char) in chars.iter().enumerate() {
        let before = i.checked_sub(1).map(|i| chars[i]);
        let after = chars.get(i + 1);
        let starts_word = char.is_uppercase() && before.is_some_and(|before| before.is_lowercase())
            || (char.is_uppercase()
                && before.is_some_and(char::is_uppercase)
                && after.is_some_and(|c| c.is_lowercase()));
        if starts_word && !out.ends_with(' ') {
            out.push(' ');
        }
        out.push(*char);
    }
    out.replace("Deja Vu", "DejaVu").trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(name: &str, family: &str, is_bold: bool, is_italic: bool) {
        let face = parse(name);
        assert_eq!((face.family.as_str(), face.is_bold, face.is_italic), (family, is_bold, is_italic), "{name}");
    }

    #[test]
    fn reads_the_names_of_fonts() {
        check("ArialMT", "Arial", false, false);
        check("Arial-BoldItalicMT", "Arial", true, true);
        check("Arial,Bold", "Arial", true, false);
        check("TimesNewRomanPSMT", "Times New Roman", false, false);
        check("TimesNewRomanPS-BoldMT", "Times New Roman", true, false);
        check("Helvetica-Oblique", "Helvetica", false, true);
        check("LiberationSans-Bold", "Liberation Sans", true, false);
        check("OpenSans-Semibold", "Open Sans Semibold", true, false);
        check("OpenSans-ExtraLight", "Open Sans Extra Light", false, false);
        check("OpenSans-Regular", "Open Sans", false, false);
        check("Calibri-Light", "Calibri Light", false, false);
        check("SegoeUI", "Segoe UI", false, false);
        check("DejaVuSansCondensed-Bold", "DejaVu Sans Condensed", true, false);
        check("CMBX12", "Computer Modern 12", true, false);
        check("SFRM1000", "Computer Modern 10", false, false);
        check("NimbusRomNo9L-Medi", "Nimbus Rom No9L", true, false);
        check("NimbusRomNo9L-ReguItal", "Nimbus Rom No9L", false, true);
        check("Roboto-MediumItalic", "Roboto Medium", false, true);
        check("F1", "F1", false, false);
        check(".SFUI-Regular_wdth_opsz133333_GRAD_wght", "SFUI", false, false);
        check("*Arial-4313", "Arial", false, false);
        check("*Arial-BoldMT-7974", "Arial", true, false);
    }
}
