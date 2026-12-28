//! How well a colour can be told from what is behind it.

use crate::template::Color;

/// The least contrast of text that people with weak eyesight can still read, and that of large text, as in the Web
/// Content Accessibility Guidelines (WCAG).
const TEXT: f64 = 4.5;
const LARGE_TEXT: f64 = 3.0;
/// From this size on, text is large. Bold text is so earlier.
const LARGE: f32 = 18.0;
const LARGE_BOLD: f32 = 14.0;
/// How much more light than the bars of a barcode the ground has to throw back. Paper and ink take some of the 40 % away
/// that good barcodes have to have.
const BARS: f64 = 0.5;
/// How finely shades of a colour are tried out.
const STEPS: u8 = 100;

/// How much contrast text needs.
pub fn needed(size: f32, is_bold: bool) -> f64 {
    if size >= if is_bold { LARGE_BOLD } else { LARGE } { LARGE_TEXT } else { TEXT }
}

/// How much light a colour throws back, from 0 to 1.
fn luminance(color: Color) -> f64 {
    let [red, green, blue] = color.0.map(linear);
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

fn linear(part: u8) -> f64 {
    let part = f64::from(part) / 255.0;
    if part <= 0.040_45 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) }
}

/// The contrast of two colours, from 1 for the same one to 21 for black and white.
pub fn contrast(color: Color, other: Color) -> f64 {
    let (one, other) = (luminance(color), luminance(other));
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

/// The nearest shade of a colour that has enough contrast. Against every ground, either black or white has.
pub fn shade(color: Color, ground: Color, needed: f64) -> Color {
    let towards = |end: u8, step: u8| {
        let share = f64::from(step) / f64::from(STEPS);
        Color(color.0.map(|part| (f64::from(part) + (f64::from(end) - f64::from(part)) * share).round() as u8))
    };
    let mut shades = (0..=STEPS).flat_map(|step| [towards(0, step), towards(255, step)]);
    shades.find(|shade| contrast(*shade, ground) >= needed).unwrap_or_default()
}

/// Whether scanners can tell the bars of a barcode from the ground. Those that aren't cameras often use red light.
pub fn can_be_scanned(bars: Color, ground: Color, in_red_light: bool) -> bool {
    let red = |color: Color| linear(color.0[0]);
    let difference = luminance(ground) - luminance(bars);
    let difference = if in_red_light { difference.min(red(ground) - red(bars)) } else { difference };
    difference >= BARS
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color([255; 3]);
    const BLACK: Color = Color([0; 3]);

    fn grey(part: u8) -> Color {
        Color([part; 3])
    }

    #[test]
    fn compares_colours_like_the_guidelines() {
        assert!((contrast(BLACK, WHITE) - 21.0).abs() < 1e-9);
        assert_eq!(contrast(WHITE, WHITE), 1.0);
        // The lightest grey that is enough on white is well known.
        assert!(contrast(grey(0x76), WHITE) >= 4.5 && contrast(grey(0x77), WHITE) < 4.5);
        assert!(contrast(grey(0x94), WHITE) >= 3.0 && contrast(grey(0x95), WHITE) < 3.0);
        assert_eq!(
            [needed(17.9, false), needed(18.0, false), needed(13.9, true), needed(14.0, true)],
            [4.5, 3.0, 4.5, 3.0]
        );
    }

    #[test]
    fn finds_the_nearest_readable_shade() {
        assert_eq!(shade(grey(0x76), WHITE, 4.5), grey(0x76), "it's readable already");
        assert_eq!(shade(grey(0x99), WHITE, 4.5), grey(0x76));
        assert_eq!(shade(WHITE, grey(0xEE), 4.5), grey(0x6B));
        for ground in 0..=255 {
            for color in [grey(ground), Color([255, 200, 0]), Color([0x1A, 0x56, 0xDB])] {
                assert!(contrast(shade(color, grey(ground), 4.5), grey(ground)) >= 4.5, "{color:?} on {ground}");
            }
        }
        // It keeps its hue.
        let Color([red, green, blue]) = shade(Color([0xF2, 0x99, 0x4A]), WHITE, 4.5);
        assert!(red > green && green > blue, "{red} {green} {blue}");
    }

    #[test]
    fn knows_what_scanners_see() {
        assert!(can_be_scanned(BLACK, WHITE, true) && can_be_scanned(BLACK, grey(0xCC), true));
        assert!(!can_be_scanned(BLACK, grey(0x99), false) && !can_be_scanned(WHITE, BLACK, false), "too dark");
        let red = Color([0xE0, 0x10, 0x10]);
        assert!(can_be_scanned(red, WHITE, false) && !can_be_scanned(red, WHITE, true), "red bars in red light");
    }
}
