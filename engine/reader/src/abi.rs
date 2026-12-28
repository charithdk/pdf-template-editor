//! What the npm package calls. See `wire.rs` for how data gets in and out.
//!
//! An instance of the WebAssembly module holds one PDF.

use crate::error::{Code, Error, Result};
use crate::reader::Reader;
use crate::wire::{self, json, take, text};
use std::cell::RefCell;

thread_local! {
    static READER: RefCell<Option<Reader>> = const { RefCell::new(None) };
}

#[unsafe(no_mangle)]
pub extern "C" fn reader_alloc(length: usize) -> *mut u8 {
    wire::alloc(length)
}

/// # Safety
/// The pointer has to come from this module, together with its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reader_free(pointer: *mut u8, length: usize) {
    drop(unsafe { take(pointer, length) });
}

/// Why the last call trapped, as a reply that must not be freed, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn reader_failure() -> *const u8 {
    wire::failure()
}

fn call(run: impl FnOnce(&mut Reader) -> Result<Vec<u8>>) -> *mut u8 {
    let missing = || Error::new(Code::InvalidPdf, "No PDF is open.");
    wire::call(|| READER.with_borrow_mut(|reader| run(reader.as_mut().ok_or_else(missing)?)))
}

/// Opens a PDF and returns what's known about it. `label` goes into the names of its fonts, and `families` is a JSON
/// list of those that the editor has anyway.
///
/// # Safety
/// Text and files have to be in memory from [`reader_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reader_open(
    file: *mut u8,
    length: usize,
    password: *mut u8,
    password_length: usize,
    label: *mut u8,
    label_length: usize,
    families: *mut u8,
    families_length: usize,
) -> *mut u8 {
    let (file, password) = unsafe { (take(file, length), text(password, password_length)) };
    let (label, families) = unsafe { (text(label, label_length), take(families, families_length)) };
    wire::call(|| {
        let families = serde_json::from_slice(&families).unwrap_or_default();
        let reader = Reader::open(file, &password, &label, families)?;
        let info = json(&reader.info());
        READER.set(Some(reader));
        Ok::<_, Error>(info)
    })
}

/// Takes a page apart. With a `drawn` other than 0, it also draws it.
#[unsafe(no_mangle)]
pub extern "C" fn reader_page(index: usize, drawn: u32) -> *mut u8 {
    call(|reader| Ok(json(&reader.page(index, drawn != 0)?)))
}

/// Draws a page in the pieces that it already has.
#[unsafe(no_mangle)]
pub extern "C" fn reader_draw(index: usize) -> *mut u8 {
    call(|reader| Ok(json(&reader.draw_as_it_is(index))))
}

/// Returns the file of a picture on the page that was drawn last.
#[unsafe(no_mangle)]
pub extern "C" fn reader_picture(number: usize) -> *mut u8 {
    call(|reader| Ok(reader.picture(number).to_vec()))
}

/// Returns the file of a font.
#[unsafe(no_mangle)]
pub extern "C" fn reader_font(number: usize) -> *mut u8 {
    call(|reader| Ok(reader.font(number).to_vec()))
}

/// Writes the PDF for a template, with one letter for the form of each page.
///
/// # Safety
/// As for [`reader_open`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reader_save(forms: *mut u8, length: usize) -> *mut u8 {
    let forms = unsafe { text(forms, length) };
    call(|reader| Ok(reader.save(&forms)))
}

/// Returns the template that the PDF was made from, or nothing.
#[unsafe(no_mangle)]
pub extern "C" fn reader_template() -> *mut u8 {
    call(|reader| Ok(reader.template().unwrap_or_default()))
}
