//! Puts the objects of a PDF into a file.

use super::lock::{Key, Lock};
use super::objects::{COMPRESSION, compressed, name};
use lopdf::{Document, Object, ObjectId, ObjectStream, StringFormat, Writer};
use sha2::{Digest, Sha256};

/// This many small objects are packed together, which makes long documents several times smaller.
const PACKED: usize = 100;
/// Stands for the identity of a file until the rest of it is known.
const NO_ID: [u8; 16] = [0; 16];

pub fn save(mut doc: Document, lock: Option<&Lock>) -> Vec<u8> {
    let mut file = File { bytes: Vec::new(), places: Vec::new(), key: lock.map(Lock::key) };
    file.put(format!("%PDF-{}\n%", doc.version).as_bytes());
    file.put(&doc.binary_mark);
    file.put(b"\n");

    let objects = std::mem::take(&mut doc.objects);
    let (large, small): (Vec<_>, Vec<_>) = objects.into_iter().partition(|(_, object)| object.as_stream().is_ok());
    for (id, object) in large {
        file.object(id, object);
    }
    let mut small = small.into_iter().peekable();
    while small.peek().is_some() {
        let mut pack = ObjectStream::builder().max_objects(PACKED).compression_level(COMPRESSION).build();
        let container = doc.new_object_id();
        for (index, (id, object)) in small.by_ref().take(PACKED).enumerate() {
            pack.add_object(id, object).expect("there is room for it");
            file.place(id, Place::In { container: container.0, index: index as u16 });
        }
        file.object(container, pack.to_stream_object().expect("writing to memory works").into());
    }
    if let Some(key) = file.key.take() {
        let id = doc.new_object_id();
        file.object(id, key.entries.into());
        doc.trailer.set("Encrypt", id);
    }

    let id = Object::String(NO_ID.to_vec(), StringFormat::Hexadecimal);
    doc.trailer.set("ID", vec![id.clone(), id]);
    let table = doc.new_object_id();
    let start = file.bytes.len();
    file.place(table, Place::At(start as u32));
    let places: Vec<u8> = file.places.iter().flat_map(Place::entry).collect();
    let mut entries = doc.trailer;
    entries.set("Type", name("XRef"));
    entries.set("Size", file.places.len() as i64);
    entries.set("W", vec![1.into(), 4.into(), 2.into()]);
    file.object(table, compressed(entries, places).into());
    file.put(format!("startxref\n{start}\n%%EOF\n").as_bytes());
    identify(&mut file.bytes);
    file.bytes
}

struct File {
    bytes: Vec<u8>,
    /// Where the objects are, by their numbers.
    places: Vec<Place>,
    /// Encrypts all objects that are written while it's there.
    key: Option<Key>,
}

#[derive(Clone, Copy)]
enum Place {
    /// There is no object with this number.
    Nowhere,
    /// So many bytes from the start of the file.
    At(u32),
    In {
        container: u32,
        index: u16,
    },
}

impl Place {
    /// The way that a file says it.
    fn entry(&self) -> [u8; 7] {
        let (kind, first, second) = match *self {
            Place::Nowhere => (0, 0, u16::MAX),
            Place::At(offset) => (1, offset, 0),
            Place::In { container, index } => (2, container, index),
        };
        let ([a, b, c, d], [e, f]) = (first.to_be_bytes(), second.to_be_bytes());
        [kind, a, b, c, d, e, f]
    }
}

impl File {
    fn put(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    fn place(&mut self, (number, _): ObjectId, place: Place) {
        let number = number as usize;
        if self.places.len() <= number {
            self.places.resize(number + 1, Place::Nowhere);
        }
        self.places[number] = place;
    }

    fn object(&mut self, id: ObjectId, mut object: Object) {
        if let Some(key) = &mut self.key {
            key.lock(&mut object);
        }
        self.place(id, Place::At(self.bytes.len() as u32));
        self.put(format!("{} {} obj\n", id.0, id.1).as_bytes());
        Writer::write_object(&mut self.bytes, &object).expect("writing to memory works");
        self.put(b"\nendobj\n");
    }
}

/// Gives the file its identity. That comes from its content, so the same content gives the same file.
fn identify(file: &mut [u8]) {
    let hex = |id: &[u8]| id.iter().map(|byte| format!("{byte:02X}")).collect::<String>().into_bytes();
    let (unknown, known) = (hex(&NO_ID), hex(&Sha256::digest(&*file)[..NO_ID.len()]));
    // It's there twice, near the end of the file.
    for _ in 0..2 {
        let place = file.windows(unknown.len()).rposition(|bytes| bytes == unknown).expect("every file has an ID");
        file[place..place + known.len()].copy_from_slice(&known);
    }
}
