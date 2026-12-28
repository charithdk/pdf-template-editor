//! Opens existing PDFs for the editor.
//!
//! The engine itself only reads PDFs that this crate has written. Keeping the two apart keeps the engine small, because
//! generating a PDF from a template never needs what is in here.

mod abi;
mod accents;
pub mod analysis;
pub mod clean;
pub mod content;
pub mod document;
pub mod draw;
mod error;
mod fields;
pub mod library;
pub mod links;
pub mod opentype;
mod pen;
pub mod pictures;
pub mod reader;
pub mod resources;
mod strings;
#[path = "../../src/wire.rs"]
mod wire;
pub mod write;

pub use error::{Code, Error, Result};
pub use hayro_interpret::hayro_syntax;
