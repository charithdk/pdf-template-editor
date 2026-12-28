//! The images of one template: PNG with or without transparency, JPEG, and SVG.

use crate::error::{Code, Error, Result};
use crate::package::IMAGES;
use crate::svg::{self, Lost, Typefaces};
use flate2::write::ZlibEncoder;
use png::{ColorType, Decoder, Limits, Transformations};
use serde::Serialize;
use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::io::{Cursor, Write};
use std::rc::Rc;
use usvg::Tree;

/// Guards against a small file that unpacks to something enormous.
const MAX_PIXELS: u64 = 100_000_000;
/// What browsers and Word assume if a file doesn't say how large its pixels are.
const DEFAULT_DPI: f32 = 96.0;
/// The names of images that came with the data start with it.
const FROM_DATA: &str = "data/";

/// What the files start with.
const JPEG: &[u8] = &[0xFF, 0xD8];
const PNG: &[u8] = b"\x89PNG";

/// The images by the name that the document uses for them, such as `images/3f9a01c2b4d5e6f7.png`.
#[derive(Debug, Default)]
pub struct Images(BTreeMap<String, Picture>);

#[derive(Debug)]
pub struct Picture {
    pub data: Vec<u8>,
    /// How many pixels it is wide and high when it stands upright. Drawings can also have parts of pixels.
    pub size: [f32; 2],
    pub turn: Turn,
    encoded: OnceCell<Option<Rc<Encoded>>>,
    /// What a drawing had that can't be printed.
    lost: Lost,
}

/// The images of a template, and those that came with the data.
#[derive(Clone, Copy)]
pub struct AllImages<'a> {
    pub template: &'a Images,
    pub data: &'a Images,
}

/// How to turn the pixels of a photo, because the camera wasn't held upright. The numbers are those that cameras write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Turn(u8);

impl Turn {
    const NONE: Turn = Turn(1);

    /// Whether width and height change places.
    fn swaps_sides(self) -> bool {
        self.0 > 4
    }

    /// Where a point of the stored image is when it stands upright. Both count from the top left corner, and 1 is all of
    /// the width or height.
    fn apply(self, [x, y]: [f32; 2]) -> [f32; 2] {
        match self.0 {
            2 => [1.0 - x, y],
            3 => [1.0 - x, 1.0 - y],
            4 => [x, 1.0 - y],
            5 => [y, x],
            6 => [1.0 - y, x],
            7 => [1.0 - y, 1.0 - x],
            8 => [y, 1.0 - x],
            _ => [x, y],
        }
    }

    /// The matrix that draws the image upright in an area of a PDF page. Its corner is the lower left one.
    pub fn matrix(self, [left, bottom]: [f32; 2], [width, height]: [f32; 2]) -> [f32; 6] {
        // PDFs count from the lower left corner of an image.
        let [x, y] = self.apply([0.0, 1.0]);
        let to = |point: [f32; 2]| {
            let [other_x, other_y] = self.apply(point);
            [(other_x - x) * width, (y - other_y) * height]
        };
        let ([a, b], [c, d]) = (to([1.0, 1.0]), to([0.0, 0.0]));
        [a, b, c, d, left + x * width, bottom + (1.0 - y) * height]
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ImageInfo {
    pub name: String,
    /// The natural size in points.
    pub width: f32,
    pub height: f32,
    /// Full sentences that say what the image had that PDFs can't have, but browsers can show.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lost: Vec<String>,
    /// Full sentences that say what nobody can show, because it isn't in the file.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub missing: Vec<String>,
}

/// An image as it goes into a PDF.
#[derive(Debug)]
pub enum Encoded {
    Pixels(Pixels),
    Drawing(Box<Tree>),
}

#[derive(Debug)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    /// 1 for grey, 3 for colour.
    pub components: u8,
    pub data: Data,
    /// How opaque each pixel is, if it isn't always fully.
    pub alpha: Option<Vec<u8>>,
    /// Which colours the numbers stand for, if they aren't sRGB.
    pub profile: Option<Vec<u8>>,
}

#[derive(Debug)]
pub enum Data {
    /// The original file.
    Jpeg(Vec<u8>),
    /// Rows prepared as in a PNG file, and compressed.
    Rows(Vec<u8>),
}

impl Images {
    /// Adds an image. Without a name it's named after its content, so that the same image is never stored twice. The text
    /// in a drawing uses these fonts now, and none later. Somebody who adds an image without a name sees what gets lost of
    /// it, but one with a name has to be printed completely.
    pub fn add(&mut self, name: Option<String>, data: Vec<u8>, typefaces: &Typefaces) -> Result<ImageInfo> {
        let (picture, [width, height]) = if svg::is_svg(&data) {
            let picture = drawing(data, typefaces)?;
            let size = natural_size(picture.size, [DEFAULT_DPI; 2]);
            (picture, size)
        } else {
            let header = Header::read(&data)?;
            (header.picture(data), header.natural_size())
        };
        let problems = name.as_ref().map(|name| picture.lost.problems(name)).unwrap_or_default();
        let name = name.unwrap_or_else(|| name_for(IMAGES, &picture.data));
        let is_allowed = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        if !name.strip_prefix(IMAGES).is_some_and(|name| !name.is_empty() && name.chars().all(is_allowed)) {
            let message = format!("\"{name}\" can't be the name of an image. Names look like {IMAGES}logo.png.");
            return Err(Error::new(Code::InvalidImage, message));
        }
        if !problems.is_empty() {
            return Err(Error::from_problems(Code::InvalidImage, "An image of the template can't be used.", problems));
        }
        let (lost, missing) = (picture.lost.sentences(), picture.lost.missing());
        self.0.insert(name.clone(), picture);
        Ok(ImageInfo { name, width, height, lost, missing })
    }

    /// Adds an image that came with the data. Returns its name, which can't be mistaken for one of the template's own, and
    /// what can't be printed of it.
    pub fn add_from_data(&mut self, data: Vec<u8>, typefaces: &Typefaces) -> Result<(String, &Lost)> {
        let name = name_for(FROM_DATA, &data);
        if !self.0.contains_key(&name) {
            let picture = if svg::is_svg(&data) {
                let (tree, lost) = svg::read(&data, typefaces)?;
                Picture::from_tree(Vec::new(), tree, lost)
            } else {
                let header = Header::read(&data)?;
                let picture = header.picture(data);
                picture.encoded().ok_or_else(|| header.damaged())?;
                picture
            };
            self.0.insert(name.clone(), picture);
        }
        let lost = &self.0[&name].lost;
        Ok((name, lost))
    }

    /// Whether a file starts like an image that can be added.
    pub fn is_image(data: &[u8]) -> bool {
        data.starts_with(JPEG) || data.starts_with(PNG) || svg::is_svg(data)
    }

    pub fn get(&self, name: &str) -> Option<&Picture> {
        self.0.get(name)
    }
}

impl<'a> AllImages<'a> {
    pub fn get(&self, name: &str) -> Option<&'a Picture> {
        self.data.get(name).or_else(|| self.template.get(name))
    }
}

impl Picture {
    /// The image for a PDF, or `None` if the file turns out to be damaged. Only the first call takes time.
    pub fn encoded(&self) -> Option<Rc<Encoded>> {
        let encoded = || Some(Rc::new(Encoded::Pixels(encode(&self.data)?)));
        self.encoded.get_or_init(encoded).clone()
    }

    fn from_tree(data: Vec<u8>, tree: Tree, lost: Lost) -> Picture {
        let size = [tree.size().width(), tree.size().height()];
        let encoded = OnceCell::from(Some(Rc::new(Encoded::Drawing(tree.into()))));
        Picture { data, size, turn: Turn::NONE, encoded, lost }
    }
}

/// Prepares a drawing for the template, unless that has been done already. What is drawn is always the prepared one, so
/// that a template makes the same PDF before and after it's saved.
fn drawing(data: Vec<u8>, typefaces: &Typefaces) -> Result<Picture> {
    let (data, lost) = if svg::is_prepared(&data) {
        (data, Lost::default())
    } else {
        let (tree, lost) = svg::read(&data, typefaces)?;
        (svg::prepare(&tree).into_bytes(), lost)
    };
    let (tree, _) = svg::read(&data, &Typefaces::default())?;
    Ok(Picture::from_tree(data, tree, lost))
}

/// A name made from the content, so the same image always has the same one.
fn name_for(folder: &str, data: &[u8]) -> String {
    let ending = match () {
        _ if svg::is_svg(data) => "svg",
        _ if is_jpeg(data) => "jpg",
        _ => "png",
    };
    format!("{folder}{}.{ending}", svg::hash(data))
}

/// The size in points, rounded to what people write.
fn natural_size([width, height]: [f32; 2], [x, y]: [f32; 2]) -> [f32; 2] {
    [width / x * 72.0, height / y * 72.0].map(|size| (size * 100.0).round() / 100.0)
}

pub fn is_jpeg(data: &[u8]) -> bool {
    data.starts_with(JPEG)
}

/// How many pixels `is_whole` has to unpack.
pub fn count_pixels(data: &[u8]) -> usize {
    match Header::read(data) {
        Ok(header) if !header.is_jpeg => header.width as usize * header.height as usize,
        _ => 0,
    }
}

/// Whether PDFs can have an image in this file. Of photos, only the start is looked at.
pub fn is_whole(data: &[u8]) -> bool {
    let has_all_rows = || for_each_row(&mut decoder(data).read_info().ok()?, |_| {});
    Header::read(data).is_ok() && (is_jpeg(data) || has_all_rows().is_some())
}

const DAMAGED_JPEG: &str = "This JPEG image is damaged, or of a kind that PDF doesn't support.";
const DAMAGED_PNG: &str = "This PNG image is damaged.";

/// What the start of a file says about the image.
#[derive(Debug, PartialEq)]
struct Header {
    is_jpeg: bool,
    width: u32,
    height: u32,
    components: u8,
    dpi: Option<[f32; 2]>,
    profile: Vec<u8>,
    turn: Turn,
}

impl Header {
    fn read(data: &[u8]) -> Result<Header> {
        let wrong = |message: &str| Error::new(Code::InvalidImage, message);
        let header = if data.starts_with(JPEG) {
            read_jpeg(data).ok_or_else(|| wrong(DAMAGED_JPEG))?
        } else if data.starts_with(PNG) {
            read_png(data).ok_or_else(|| wrong(DAMAGED_PNG))?
        } else {
            return Err(wrong("Images have to be PNG, JPEG or SVG files."));
        };
        if ![1, 3].contains(&header.components) {
            return Err(wrong("This JPEG image has colours for printing (CMYK). Save it with RGB colours."));
        }
        let pixels = u64::from(header.width) * u64::from(header.height);
        if pixels == 0 || pixels > MAX_PIXELS {
            return Err(wrong("This image is empty or too large."));
        }
        Ok(header)
    }

    fn damaged(&self) -> Error {
        Error::new(Code::InvalidImage, if self.is_jpeg { DAMAGED_JPEG } else { DAMAGED_PNG })
    }

    fn picture(&self, data: Vec<u8>) -> Picture {
        let size = self.upright([self.width as f32, self.height as f32]);
        Picture { data, size, turn: self.turn, encoded: OnceCell::new(), lost: Lost::default() }
    }

    fn upright<T>(&self, [width, height]: [T; 2]) -> [T; 2] {
        if self.turn.swaps_sides() { [height, width] } else { [width, height] }
    }

    fn natural_size(&self) -> [f32; 2] {
        // Some files contain nonsense, such as 1 pixel per inch.
        let dpi = self.dpi.filter(|dpi| dpi.iter().all(|d| (36.0..=2400.0).contains(d)));
        self.upright(natural_size([self.width as f32, self.height as f32], dpi.unwrap_or([DEFAULT_DPI; 2])))
    }
}

fn decoder(data: &[u8]) -> Decoder<Cursor<&[u8]>> {
    let mut decoder = Decoder::new_with_limits(Cursor::new(data), Limits { bytes: MAX_PIXELS as usize * 4 });
    // Everything becomes 8 bits per part of a colour, without palettes.
    decoder.set_transformations(Transformations::normalize_to_color8());
    decoder
}

fn read_png(data: &[u8]) -> Option<Header> {
    let reader = decoder(data).read_info().ok()?;
    let info = reader.info();
    let per_metre = info.pixel_dims.filter(|dims| dims.unit == png::Unit::Meter);
    Some(Header {
        is_jpeg: false,
        width: info.width,
        height: info.height,
        components: 3,
        dpi: per_metre.map(|dims| [dims.xppu, dims.yppu].map(|per_metre| (per_metre as f32 * 0.0254).round())),
        profile: Vec::new(),
        turn: Turn::NONE,
    })
}

/// Reads the segments in front of the image data.
fn read_jpeg(data: &[u8]) -> Option<Header> {
    let get16 = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let mut dpi = None;
    let mut profile: BTreeMap<u8, &[u8]> = BTreeMap::new();
    let mut turn = Turn::NONE;
    let mut size = None;
    let mut at = 2;
    loop {
        // Any number of 0xFF can stand in front of a marker.
        while data.get(at)? == &0xFF && data.get(at + 1)? == &0xFF {
            at += 1;
        }
        if data.get(at)? != &0xFF {
            return None;
        }
        let marker = *data.get(at + 1)?;
        let length = usize::from(get16(at + 2)?);
        let segment = data.get(at + 4..at + 2 + length)?;
        match marker {
            // Ordinary and progressive images. PDF knows no others.
            0xC0..=0xC2 => {
                let &[8, h1, h2, w1, w2, components, ..] = segment else { return None };
                size = Some((u16::from_be_bytes([w1, w2]), u16::from_be_bytes([h1, h2]), components));
            }
            0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF => return None,
            0xE0 if segment.starts_with(b"JFIF\0") && segment.len() >= 12 => {
                let density = [8, 10].map(|i| f32::from(u16::from_be_bytes([segment[i], segment[i + 1]])));
                dpi = match segment[7] {
                    1 => Some(density),
                    2 => Some(density.map(|per_centimetre| per_centimetre * 2.54)),
                    _ => None,
                };
            }
            0xE1 if segment.starts_with(b"Exif\0\0") => turn = read_turn(&segment[6..]).unwrap_or(turn),
            0xE2 if segment.starts_with(b"ICC_PROFILE\0") && segment.len() > 14 => {
                profile.insert(segment[12], &segment[14..]);
            }
            // The image data starts.
            0xDA => break,
            _ => {}
        }
        at += 2 + length;
    }
    let (width, height, components) = size?;
    Some(Header {
        is_jpeg: true,
        width: width.into(),
        height: height.into(),
        components,
        dpi,
        profile: profile.into_values().collect::<Vec<_>>().concat(),
        turn,
    })
}

/// Finds out how the camera was held, in what it wrote about the photo. That has the form of a TIFF file.
fn read_turn(tiff: &[u8]) -> Option<Turn> {
    const TURN: u32 = 0x0112;
    let is_little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let number = |at: usize, length: usize| {
        let bytes = tiff.get(at..at.checked_add(length)?)?;
        let join = |number: u32, byte: &u8| number << 8 | u32::from(*byte);
        Some(if is_little { bytes.iter().rev().fold(0, join) } else { bytes.iter().fold(0, join) })
    };
    let list = number(4, 4)? as usize;
    let mut entries = (0..number(list, 2)? as usize).map(|index| list + 2 + 12 * index);
    let entry = entries.find(|entry| number(*entry, 2) == Some(TURN))?;
    let turn = number(entry + 8, 2)?;
    (1..=8).contains(&turn).then_some(Turn(turn as u8))
}

/// The matrix that draws an image upright in the middle of an area, whose lower left corner is at the origin.
pub fn upright(data: &[u8], [width, height]: [f32; 2]) -> [f32; 6] {
    let turn = Header::read(data).map_or(Turn::NONE, |header| header.turn);
    let mut size = [width, height];
    if turn.swaps_sides() {
        let scale = (width / height).min(height / width);
        size = [height * scale, width * scale];
    }
    turn.matrix([(width - size[0]) / 2.0, (height - size[1]) / 2.0], size)
}

/// Goes through the rows of pixels from the top. Returns `None` if the file is damaged. All rows together can need a
/// thousand times as much memory as the file, so they are only put together if they aren't stored one after the other.
fn for_each_row(reader: &mut png::Reader<Cursor<&[u8]>>, mut take: impl FnMut(&[u8])) -> Option<()> {
    if reader.info().interlaced {
        let mut pixels = vec![0; reader.output_buffer_size()?];
        let frame = reader.next_frame(&mut pixels).ok()?;
        pixels.chunks_exact(frame.line_size).for_each(take);
    } else {
        while let Some(row) = reader.next_row().ok()? {
            take(row.data());
        }
    }
    Some(())
}

/// Turns the pixels of a PNG or JPEG file into those of a PDF.
pub fn encode(data: &[u8]) -> Option<Pixels> {
    if is_jpeg(data) {
        let Header { width, height, components, profile, .. } = read_jpeg(data)?;
        let profile = Some(profile).filter(|profile| is_worth_keeping(profile, components));
        return Some(Pixels { width, height, components, data: Data::Jpeg(data.to_vec()), alpha: None, profile });
    }
    let mut reader = decoder(data).read_info().ok()?;
    let (components, has_alpha) = match reader.output_color_type().0 {
        ColorType::Grayscale => (1, false),
        ColorType::GrayscaleAlpha => (1, true),
        ColorType::Rgb | ColorType::Indexed => (3, false),
        ColorType::Rgba => (3, true),
    };
    let (width, height) = reader.info().size();
    let new_rows = |components: usize| Rows::new(width as usize * components, components);
    let mut colors = new_rows(components);
    let mut alpha = None;
    let opaque = vec![255; width as usize];
    let mut opaque_rows = 0;
    let [mut color, mut opacity] = [Vec::new(), Vec::new()];
    for_each_row(&mut reader, |row| {
        if !has_alpha {
            return colors.add(row);
        }
        color.clear();
        opacity.clear();
        for pixel in row.chunks_exact(components + 1) {
            color.extend_from_slice(&pixel[..components]);
            opacity.push(pixel[components]);
        }
        colors.add(&color);
        // Many images could be transparent, but aren't anywhere.
        if alpha.is_none() && opacity == opaque {
            opaque_rows += 1;
            return;
        }
        let alpha = alpha.get_or_insert_with(|| {
            let mut alpha = new_rows(1);
            (0..opaque_rows).for_each(|_| alpha.add(&opaque));
            alpha
        });
        alpha.add(&opacity);
    })?;
    let profile = reader.info().icc_profile.as_ref().map(|profile| profile.to_vec());
    Some(Pixels {
        width,
        height,
        components: components as u8,
        data: Data::Rows(colors.finish()),
        alpha: alpha.map(Rows::finish),
        profile: profile.filter(|profile| is_worth_keeping(profile, components as u8)),
    })
}

/// Stores each row as the difference to the row above or to the pixel before, whichever has smaller numbers. That makes
/// images much smaller, and PDF viewers know how to undo it.
struct Rows {
    encoder: ZlibEncoder<Vec<u8>>,
    above: Vec<u8>,
    /// How many bytes a pixel has.
    components: usize,
    /// The number of the way that was chosen for a row, and then what is stored.
    stored: Vec<u8>,
}

impl Rows {
    fn new(length: usize, components: usize) -> Rows {
        let encoder = ZlibEncoder::new(Vec::new(), flate2::Compression::new(6));
        Rows { encoder, above: vec![0; length], components, stored: Vec::new() }
    }

    fn add(&mut self, row: &[u8]) {
        let nothing = [0; 4];
        let before = || nothing[..self.components].iter().chain(row);
        let size = |value: u8| u64::from((value as i8).unsigned_abs());
        let sizes = [
            row.iter().map(|value| size(*value)).sum::<u64>(),
            row.iter().zip(before()).map(|(value, before)| size(value.wrapping_sub(*before))).sum(),
            row.iter().zip(&self.above).map(|(value, above)| size(value.wrapping_sub(*above))).sum(),
        ];
        self.stored.clear();
        match (0..3).min_by_key(|way| sizes[*way]) {
            Some(1) => {
                self.stored.push(1);
                self.stored.extend(row.iter().zip(before()).map(|(value, before)| value.wrapping_sub(*before)));
            }
            Some(2) => {
                self.stored.push(2);
                self.stored.extend(row.iter().zip(&self.above).map(|(value, above)| value.wrapping_sub(*above)));
            }
            _ => {
                self.stored.push(0);
                self.stored.extend(row);
            }
        }
        // Writing to memory can't fail.
        self.encoder.write_all(&self.stored).ok();
        self.above.copy_from_slice(row);
    }

    fn finish(self) -> Vec<u8> {
        self.encoder.finish().unwrap_or_default()
    }
}

/// Whether a colour profile is needed, and one that PDF/A accepts. Colours without a profile are sRGB.
fn is_worth_keeping(profile: &[u8], components: u8) -> bool {
    let Some(header) = profile.get(..128) else { return false };
    let is_valid = header[..4] == (profile.len() as u32).to_be_bytes()
        && matches!(header[8], 2 | 4)
        && [b"mntr", b"scnr", b"prtr", b"spac"].iter().any(|class| header[12..16] == class[..])
        && header[16..20] == if components == 1 { *b"GRAY" } else { *b"RGB " }
        && header[36..40] == *b"acsp";
    // Its name is in plain letters or in UTF-16, depending on the version.
    let is_srgb =
        profile.windows(4).any(|part| part == b"sRGB") || profile.windows(8).any(|part| part == b"\0s\0R\0G\0B");
    is_valid && !is_srgb
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A small image: a red pixel, and one that is transparent if there is an alpha channel.
    pub fn png(color: ColorType) -> Vec<u8> {
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, 2, 1);
        encoder.set_color(color);
        encoder.set_pixel_dims(Some(png::PixelDimensions { xppu: 5669, yppu: 5669, unit: png::Unit::Meter }));
        let pixels: &[u8] = match color {
            ColorType::Rgba => &[255, 0, 0, 255, 0, 0, 255, 0],
            ColorType::Grayscale => &[0, 255],
            _ => &[255, 0, 0, 0, 0, 255],
        };
        encoder.write_header().unwrap().write_image_data(pixels).unwrap();
        out
    }

    fn unpacked(data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::ZlibDecoder::new(data), &mut out).unwrap();
        out
    }

    #[test]
    fn names_images_after_their_content() {
        let mut images = Images::default();
        let mut add =
            |name: Option<&str>, data: Vec<u8>| images.add(name.map(str::to_string), data, &Typefaces::default());
        let info = add(None, png(ColorType::Rgb)).unwrap();
        assert!(info.name.starts_with("images/") && info.name.ends_with(".png"));
        assert_eq!((info.width, info.height), (1.0, 0.5)); // at 144 dpi
        assert_eq!(add(None, png(ColorType::Rgb)).unwrap(), info);
        assert_ne!(add(None, png(ColorType::Rgba)).unwrap().name, info.name);
        assert_eq!(add(Some("images/a.png"), png(ColorType::Rgb)).unwrap().name, "images/a.png");
        for name in ["a.png", "images/", "images/../a.png", "images/a b.png"] {
            assert!(add(Some(name), png(ColorType::Rgb)).is_err(), "{name}");
        }
        assert_eq!(images.0.len(), 3);
    }

    #[test]
    fn keeps_drawings_ready_for_the_pdf() {
        let svg =
            br#"<svg width="96" height="48.5" xmlns="http://www.w3.org/2000/svg"><rect width="9" height="9"/></svg>"#;
        let mut images = Images::default();
        let mut add = |name: Option<&str>, data: &[u8]| {
            images.add(name.map(str::to_string), data.to_vec(), &Typefaces::default()).unwrap()
        };
        let info = add(None, svg);
        assert!(info.name.ends_with(".svg"));
        assert_eq!((info.width, info.height, &info.lost), (72.0, 36.38, &vec![]));
        let named = add(Some("images/logo.svg"), svg);
        // What was saved once stays as it is.
        let ready = images.get("images/logo.svg").unwrap().data.clone();
        assert_ne!(ready, svg);
        assert_eq!(images.get(&info.name).unwrap().data, ready);
        let mut others = Images::default();
        assert_eq!(others.add(Some(named.name), ready.clone(), &Typefaces::default()).unwrap().width, 72.0);
        assert_eq!(others.get("images/logo.svg").unwrap().data, ready);
        assert_eq!(others.get("images/logo.svg").unwrap().size, [96.0, 48.5]);
        assert_eq!(others.add(None, ready, &Typefaces::default()).unwrap().name, info.name);
    }

    #[test]
    fn says_what_drawings_lose() {
        let svg = r#"<svg width="9" height="9"><text>字</text><image href="a.png" width="9" height="9"/></svg>"#;
        let mut images = Images::default();
        let info = images.add(None, svg.into(), &Typefaces::default()).unwrap();
        assert_eq!(info.lost, ["No font has these letters of it: 字."]);
        assert_eq!(info.missing, ["It has a picture that isn't in the file itself."]);
        // Nobody would see that when a program adds it.
        let error = images.add(Some("images/a.svg".into()), svg.into(), &Typefaces::default()).unwrap_err();
        let problems: Vec<_> = error.problems.iter().map(|problem| (problem.path.as_str(), problem.code)).collect();
        assert_eq!(problems, [("images/a.svg", "bad-image"), ("images/a.svg", "missing-letter")]);
        assert!(error.message.starts_with("An image of the template can't be used. images/a.svg can't be "), "{error}");
        assert!(images.get("images/a.svg").is_none());
    }

    #[test]
    fn separates_color_and_transparency() {
        let encoded = encode(&png(ColorType::Rgba)).unwrap();
        let Data::Rows(rows) = &encoded.data else { panic!() };
        assert_eq!((encoded.width, encoded.height, encoded.components), (2, 1, 3));
        assert_eq!(unpacked(rows)[1..].len(), 6);
        assert_eq!(unpacked(encoded.alpha.as_deref().unwrap())[0..].len(), 3);
        assert!(encode(&png(ColorType::Rgb)).unwrap().alpha.is_none());
        assert_eq!(encode(&png(ColorType::Grayscale)).unwrap().components, 1);
    }

    /// Files can show a rough picture first while they are loading. Their rows aren't stored one after the other.
    #[test]
    fn reads_rows_in_any_order() {
        let mut plain = Vec::new();
        let mut encoder = png::Encoder::new(&mut plain, 3, 3);
        encoder.set_color(ColorType::GrayscaleAlpha);
        // Only the last row has a transparent pixel.
        let pixels = [10, 255, 20, 255, 30, 255, 40, 255, 50, 255, 60, 255, 70, 255, 80, 0, 90, 255];
        encoder.write_header().unwrap().write_image_data(&pixels).unwrap();
        let rough = b"\x89PNG\r\n\x1A\n\0\0\0\rIHDR\0\0\0\x03\0\0\0\x03\x08\x04\0\0\x01\x8B&M\xA2\0\0\0!IDATx\xDAc\xE0\
            \xFA\xCF \xF7\x9F\xC1\xED\x7F\xD4\x7F\x06\x91\xFF\x0C\x01\x0C\x0C\x1A\xFF\x8D\xFE\xDB\xFC\x07\0m\
            \xD7\x09\xBB\xCB(\xD4\xA1\0\0\0\0IEND\xAEB`\x82";
        for file in [&plain[..], rough] {
            let encoded = encode(file).unwrap();
            let Data::Rows(rows) = &encoded.data else { panic!() };
            assert_eq!(unpacked(rows), [1, 10, 10, 10, 1, 40, 10, 10, 1, 70, 10, 10]);
            assert_eq!(unpacked(&encoded.alpha.unwrap()), [1, 255, 0, 0, 2, 0, 0, 0, 2, 0, 1, 0]);
            assert!(is_whole(file) && !is_whole(&file[..file.len() - 20]));
        }
    }

    /// The start of a photo with a note on how the camera was held, which is all that's needed to know its size.
    fn photo(turn: u8, is_little: bool) -> Vec<u8> {
        let number = |value: u32, length: usize| {
            let bytes = value.to_be_bytes()[4 - length..].to_vec();
            if is_little { bytes.into_iter().rev().collect() } else { bytes }
        };
        let entry = |tag: u32, value: Vec<u8>| [number(tag, 2), number(3, 2), number(1, 4), value, vec![0; 2]].concat();
        let start = if is_little { b"II*\0" } else { b"MM\0*" };
        let notes = [entry(0x010F, number(7, 2)), entry(0x0112, number(turn.into(), 2))].concat();
        let exif = [&b"Exif\0\0"[..], start, &number(8, 4), &number(2, 2), &notes, &[0; 4]].concat();
        let length = (exif.len() as u16 + 2).to_be_bytes();
        let frame = [0xFF, 0xC0, 0, 11, 8, 0, 100, 0, 200, 1, 1, 0x11, 0]; // 200 × 100 pixels
        [&[0xFF, 0xD8, 0xFF, 0xE1][..], &length, &exif, &frame, &[0xFF, 0xDA, 0, 2]].concat()
    }

    #[test]
    fn turns_photos_upright() {
        // Where the first row and the first column of the stored photo are, in the words of the standard.
        let sides = [
            ("top", "left"),
            ("top", "right"),
            ("bottom", "right"),
            ("bottom", "left"),
            ("left", "top"),
            ("right", "top"),
            ("right", "bottom"),
            ("left", "bottom"),
        ];
        for (turn, (row, column)) in (1..).zip(sides) {
            for is_little in [true, false] {
                let header = Header::read(&photo(turn, is_little)).unwrap();
                assert_eq!(header.turn, Turn(turn));
                let picture = header.picture(Vec::new());
                assert_eq!(picture.size, if turn > 4 { [100.0, 200.0] } else { [200.0, 100.0] });
                assert_eq!(header.natural_size(), if turn > 4 { [75.0, 150.0] } else { [150.0, 75.0] });
                // On a page, the photo is 40 wide and 60 high, and its lower left corner is at (10, 20).
                let [a, b, c, d, e, f] = picture.turn.matrix([10.0, 20.0], [40.0, 60.0]);
                let at = |x: f32, y: f32| [a * x + c * y + e, b * x + d * y + f];
                let is_on = |side: &str, [x, y]: [f32; 2]| match side {
                    "left" => x == 10.0,
                    "right" => x == 50.0,
                    "top" => y == 80.0,
                    _ => y == 20.0,
                };
                // In a PDF, the first row of an image is at y = 1.
                assert!(is_on(row, at(0.0, 1.0)) && is_on(row, at(1.0, 1.0)), "{turn}");
                assert!(is_on(column, at(0.0, 0.0)) && is_on(column, at(0.0, 1.0)), "{turn}");
            }
        }
        assert_eq!(Turn::NONE.matrix([10.3, 20.7], [40.1, 60.2]), [40.1, 0.0, 0.0, 60.2, 10.3, 20.7]);
        // Notes that nobody can read don't matter.
        for turn in [0, 9] {
            assert_eq!(Header::read(&photo(turn, true)).unwrap().turn, Turn::NONE);
        }
        let mut broken = photo(6, true);
        broken[16] = 0xFF; // where the list of notes starts
        assert_eq!(Header::read(&broken).unwrap().turn, Turn::NONE);
    }

    #[test]
    fn refuses_what_it_cannot_use() {
        let message =
            |data: &[u8]| Images::default().add(None, data.to_vec(), &Typefaces::default()).unwrap_err().message;
        assert_eq!(message(b"GIF89a"), "Images have to be PNG, JPEG or SVG files.");
        assert_eq!(message(&png(ColorType::Rgb)[..20]), "This PNG image is damaged.");
        assert!(message(&[0xFF, 0xD8, 0xFF, 0xE0]).starts_with("This JPEG image is damaged"));
        // Start, a frame with four colours, and the start of the data.
        let cmyk = [&[0xFF, 0xD8, 0xFF, 0xC0, 0, 20, 8, 0, 1, 0, 1, 4][..], &[0; 12], &[0xFF, 0xDA, 0, 2]].concat();
        assert!(message(&cmyk).contains("CMYK"));
        // A file that ends early is only found when it's needed.
        let png = png(ColorType::Rgb);
        assert!(encode(&png[..png.len() - 20]).is_none());
    }
}
