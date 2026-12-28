//! Turns the images of a PDF into files that browsers can show.

use hayro_interpret::hayro_syntax::object::{Dict, Name, Object, Stream};
use hayro_interpret::{ImageData, LumaData};

/// An image file.
pub struct Picture {
    pub kind: &'static str,
    pub data: Vec<u8>,
}

/// Images with more pixels than this would take too long, and more memory than there is.
pub const MAX_PIXELS: usize = 300_000_000;

/// How many pixels an image has, or its mask if that has more.
pub fn pixels(image: &Stream<'_>) -> usize {
    let count = |dict: &Dict| {
        let length = |names: [&[u8]; 2]| names.iter().find_map(|name| dict.get::<u32>(name)).unwrap_or(0) as usize;
        length([b"W", b"Width"]).saturating_mul(length([b"H", b"Height"]))
    };
    let masks = [&b"SMask"[..], b"Mask"].into_iter().filter_map(|key| image.dict().get::<Stream>(key));
    masks.map(|mask| count(mask.dict())).fold(count(image.dict()), usize::max)
}

pub fn png([width, height]: [u32; 2], color: png::ColorType, data: &[u8]) -> Picture {
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, width, height);
    encoder.set_color(color);
    encoder.set_depth(png::BitDepth::Eight);
    // The file stays in the memory of the browser.
    encoder.set_compression(png::Compression::Fastest);
    // The data always has the right length, and writing to memory can't fail.
    if let Ok(mut writer) = encoder.write_header() {
        writer.write_image_data(data).unwrap_or_default();
    }
    Picture { kind: "image/png", data: file }
}

/// Puts the colours and the transparency of an image together. Returns its size too.
pub fn combined(image: ImageData, alpha: Option<LumaData>) -> Option<(Picture, [u32; 2])> {
    let size = [image.width(), image.height()];
    let (parts, colors) = match &image {
        ImageData::Rgb(rgb) => (3, &rgb.data),
        ImageData::Luma(luma) => (1, &luma.data),
    };
    let count = |[width, height]: [u32; 2]| width as usize * height as usize;
    if colors.len() < count(size) * parts || count(size) == 0 {
        return None;
    }
    let Some(alpha) = alpha.filter(|alpha| alpha.data.len() >= count([alpha.width, alpha.height])) else {
        let kind = if parts == 3 { png::ColorType::Rgb } else { png::ColorType::Grayscale };
        return Some((png(size, kind, &colors[..count(size) * parts]), size));
    };
    // One of them can have more detail than the other.
    let whole = [size[0].max(alpha.width), size[1].max(alpha.height)];
    if count(whole) > MAX_PIXELS || alpha.width == 0 || alpha.height == 0 {
        return None;
    }
    let mut data = Vec::with_capacity(count(whole) * (parts + 1));
    let nearest = |at: u32, of: u32, from: u32| (u64::from(at) * u64::from(from) / u64::from(of)) as usize;
    for y in 0..whole[1] {
        let row = nearest(y, whole[1], size[1]) * size[0] as usize;
        let alpha_row = nearest(y, whole[1], alpha.height) * alpha.width as usize;
        for x in 0..whole[0] {
            let at = (row + nearest(x, whole[0], size[0])) * parts;
            data.extend_from_slice(&colors[at..at + parts]);
            data.push(alpha.data[alpha_row + nearest(x, whole[0], alpha.width)]);
        }
    }
    let kind = if parts == 3 { png::ColorType::Rgba } else { png::ColorType::GrayscaleAlpha };
    Some((png(whole, kind, &data), whole))
}

/// An image that says where to paint, in one colour.
pub fn stencil(data: &LumaData, [r, g, b, a]: [u8; 4]) -> Picture {
    let size = [data.width, data.height];
    let mut pixels = Vec::with_capacity(data.data.len() * 4);
    for level in &data.data {
        pixels.extend_from_slice(&[r, g, b, (u16::from(*level) * u16::from(a) / 255) as u8]);
    }
    pixels.resize(size[0] as usize * size[1] as usize * 4, 0);
    png(size, png::ColorType::Rgba, &pixels)
}

/// The file of an image that a browser shows just like a PDF viewer.
pub fn plain_jpeg(image: &Stream<'_>) -> Option<Vec<u8>> {
    let dict = image.dict();
    let filter = match dict.get::<Object>(b"Filter")? {
        Object::Name(name) => name,
        Object::Array(names) if names.raw_iter().count() == 1 => names.iter::<Name>().next()?,
        _ => return None,
    };
    let has_settings = [&b"Decode"[..], b"DecodeParms", b"Mask", b"SMask", b"SMaskInData"];
    if &*filter != b"DCTDecode" || has_settings.iter().any(|key| dict.contains_key(key)) {
        return None;
    }
    let parts = match dict.get::<Object>(b"ColorSpace")? {
        Object::Name(name) => match &*name {
            b"DeviceRGB" => 3,
            b"DeviceGray" => 1,
            _ => return None,
        },
        Object::Array(space) => {
            let mut entries = space.flex_iter();
            let profile = entries.next::<Name>().filter(|name| &**name == b"ICCBased").and(entries.next::<Stream>())?;
            let data = profile.decoded_data().ok()?;
            let wide: Vec<u8> = b"sRGB".iter().flat_map(|byte| [0, *byte]).collect();
            let is_usual = [&b"sRGB"[..], &wide].iter().any(|name| data.windows(name.len()).any(|part| part == *name));
            if !is_usual {
                return None;
            }
            3
        }
        _ => return None,
    };
    without_extras(&image.raw_data(), parts)
}

/// Removes everything from a JPEG that can change its colours or turn it, because PDF viewers ignore that.
fn without_extras(file: &[u8], parts: u8) -> Option<Vec<u8>> {
    let mut out = file.strip_prefix(&[0xFF, 0xD8]).map(|_| vec![0xFF, 0xD8])?;
    let mut at = 2;
    loop {
        let [0xFF, kind, high, low] = *file.get(at..at + 4)? else { return None };
        let length = usize::from(u16::from_be_bytes([high, low]));
        let segment = file.get(at..at + 2 + length)?;
        match kind {
            // The size of the picture. Its colours have to be stored in the usual way.
            0xC0..=0xC2 if segment.get(4) != Some(&8) || segment.get(9) != Some(&parts) => return None,
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            0xE1..=0xED | 0xEF | 0xFE => {}
            // The picture itself.
            0xDA => {
                out.extend_from_slice(&file[at..]);
                return Some(out);
            }
            _ => out.extend_from_slice(segment),
        }
        at += 2 + length;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removes_what_other_programs_ignore() {
        let start = [0xFF, 0xD8, 0xFF, 0xE0, 0, 4, 1, 2];
        let turned = [0xFF, 0xE1, 0, 3, 9];
        let frame = [0xFF, 0xC0, 0, 11, 8, 0, 1, 0, 1, 3, 0, 0, 0];
        let rest = [0xFF, 0xDA, 0, 2, 7, 7, 0xFF, 0xD9];
        let file = [&start[..], &turned, &frame, &rest].concat();
        assert_eq!(without_extras(&file, 3), Some([&start[..], &frame, &rest].concat()));
        assert_eq!(without_extras(&file, 1), None);
        assert_eq!(without_extras(&file[..20], 3), None);
        assert_eq!(without_extras(b"PNG", 3), None);
    }
}
