//! Puts images in the PDF.

use crate::images::{AllImages, Data, Encoded, Pixels};
use crate::pdf::drawing;
use crate::pdf::objects::{compressed, dict, name};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream};

/// The images in the order in which the document uses them. Each is in the file only once.
#[derive(Default)]
pub struct UsedImages(Vec<(String, ObjectId)>);

impl UsedImages {
    /// The name of an image in the PDF, or `None` if there's no such image, or it's damaged.
    pub fn get(&mut self, doc: &mut Document, images: AllImages, source: &str) -> Option<String> {
        let known = self.0.iter().position(|(name, _)| name == source);
        let index = match known {
            Some(index) => index,
            None => {
                let id = add(doc, images, source)?;
                self.0.push((source.to_string(), id));
                self.0.len() - 1
            }
        };
        Some(resource_name(index))
    }

    pub fn resources(&self) -> Dictionary {
        let mut resources = Dictionary::new();
        for (index, (_, id)) in self.0.iter().enumerate() {
            resources.set(resource_name(index), *id);
        }
        resources
    }
}

/// Like the names of fonts, these can't clash with those of an imported page.
fn resource_name(index: usize) -> String {
    format!("Ti{}", index + 1)
}

fn add(doc: &mut Document, images: AllImages, source: &str) -> Option<ObjectId> {
    Some(match &*images.get(source)?.encoded()? {
        Encoded::Pixels(image) => add_pixels(doc, image),
        Encoded::Drawing(tree) => drawing::add(doc, tree),
    })
}

/// Puts an image in the PDF, where it's drawn as a square of 1 × 1.
pub fn add_pixels(doc: &mut Document, image: &Pixels) -> ObjectId {
    let size = [image.width, image.height].map(i64::from);
    let space = match &image.profile {
        Some(profile) => {
            let entries = dict([("N", i64::from(image.components).into())]);
            let profile = doc.add_object(compressed(entries, profile.clone()));
            vec![name("ICCBased"), profile.into()].into()
        }
        None => name(if image.components == 1 { "DeviceGray" } else { "DeviceRGB" }),
    };
    let mut stream = match &image.data {
        Data::Jpeg(data) => {
            let mut entries = entries(size, space);
            entries.set("Filter", name("DCTDecode"));
            Stream::new(entries, data.clone())
        }
        Data::Rows(rows) => packed(entries(size, space), rows, i64::from(image.components), size[0]),
    };
    if let Some(alpha) = &image.alpha {
        let mask = doc.add_object(packed(entries(size, name("DeviceGray")), alpha, 1, size[0]));
        stream.dict.set("SMask", mask);
    }
    stream.allows_compression = false;
    doc.add_object(stream)
}

fn entries([width, height]: [i64; 2], space: Object) -> Dictionary {
    dict([
        ("Type", name("XObject")),
        ("Subtype", name("Image")),
        ("Width", width.into()),
        ("Height", height.into()),
        ("ColorSpace", space),
        ("BitsPerComponent", 8.into()),
    ])
}

/// Rows that are stored as in a PNG file.
fn packed(mut entries: Dictionary, rows: &[u8], colors: i64, columns: i64) -> Stream {
    let parameters = dict([("Predictor", 15.into()), ("Colors", colors.into()), ("Columns", columns.into())]);
    entries.set("Filter", name("FlateDecode"));
    entries.set("DecodeParms", parameters);
    let mut stream = Stream::new(entries, rows.to_vec());
    stream.allows_compression = false;
    stream
}
