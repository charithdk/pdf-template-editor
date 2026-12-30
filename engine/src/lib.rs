//! Fills in a template with data and writes the result as a PDF.
//!
//! This crate becomes one WebAssembly file that every library uses, in the browser as well as in Node.js and Java. It
//! has no access to files, fonts, the clock or the network of its host. All it knows is what it's given, and that is
//! why the same input makes the same PDF everywhere.

mod abi;
mod attachments;
mod barcodes;
mod conditions;
mod content;
mod data;
mod dates;
mod decimal;
pub mod editor;
pub mod engine;
pub mod error;
mod existing;
mod fonts;
mod format;
mod images;
mod json;
mod layout;
mod names;
mod numerals;
mod package;
mod pdf;
mod reduce;
pub mod review;
mod svg;
mod template;
mod wire;

/// A dependency asks for random numbers to encrypt PDFs, which never happens here.
#[cfg(target_family = "wasm")]
#[unsafe(no_mangle)]
unsafe extern "Rust" fn __getrandom_v03_custom(_: *mut u8, _: usize) -> Result<(), getrandom::Error> {
    Err(getrandom::Error::UNSUPPORTED)
}
