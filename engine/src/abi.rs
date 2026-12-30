//! What the libraries in JavaScript, Java and other languages call. See `wire.rs` for how data gets in and out.
//!
//! An instance of the WebAssembly module holds one engine, and with it at most one template.

use crate::editor::{Place, Step, Story};
use crate::engine::Engine;
use crate::error::Result;
use crate::wire::{self, json, take, text};
use std::cell::RefCell;

thread_local! {
    static ENGINE: RefCell<Engine> = RefCell::default();
}

#[unsafe(no_mangle)]
pub extern "C" fn engine_alloc(length: usize) -> *mut u8 {
    wire::alloc(length)
}

/// # Safety
/// The pointer has to come from this module, together with its length.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn engine_free(pointer: *mut u8, length: usize) {
    drop(unsafe { take(pointer, length) });
}

/// Why the last call trapped, as a reply that must not be freed, or 0.
#[unsafe(no_mangle)]
pub extern "C" fn engine_failure() -> *const u8 {
    wire::failure()
}

fn call(run: impl FnOnce(&mut Engine) -> Result<Vec<u8>>) -> *mut u8 {
    wire::call(|| ENGINE.with_borrow_mut(run))
}

/// Returns the name and style of the font.
///
/// # Safety
/// For this and all following functions: text and files have to be in memory from [`engine_alloc`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_font(file: *mut u8, length: usize) -> *mut u8 {
    let file = unsafe { take(file, length) };
    call(|engine| Ok(json(engine.add_font(file)?)))
}

/// Returns the names and styles of all fonts.
#[unsafe(no_mangle)]
pub extern "C" fn fonts() -> *mut u8 {
    call(|engine| Ok(json(&engine.fonts())))
}

/// Makes an image available, and returns its name and its size in points. Without a name, it gets one.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_image(name: *mut u8, name_length: usize, file: *mut u8, length: usize) -> *mut u8 {
    let (name, file) = unsafe { (text(name, name_length), take(file, length)) };
    call(|engine| Ok(json(&engine.add_image((!name.is_empty()).then_some(name), file)?)))
}

/// Returns the file of an image.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn image(name: *mut u8, length: usize) -> *mut u8 {
    let name = unsafe { text(name, length) };
    call(|engine| engine.image(&name).map(<[u8]>::to_vec))
}

/// Makes an existing PDF available, as the reader wrote it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_pdf(name: *mut u8, name_length: usize, file: *mut u8, length: usize) -> *mut u8 {
    let (name, file) = unsafe { (text(name, name_length), take(file, length)) };
    call(|engine| engine.add_pdf(name, file).map(|()| Vec::new()))
}

/// Returns the file of a PDF.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pdf(name: *mut u8, length: usize) -> *mut u8 {
    let name = unsafe { text(name, length) };
    call(|engine| engine.pdf(&name).map(<[u8]>::to_vec))
}

/// Makes a file available that documents attach to every PDF.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn add_attachment(name: *mut u8, name_length: usize, file: *mut u8, length: usize) -> *mut u8 {
    let (name, file) = unsafe { (text(name, name_length), take(file, length)) };
    call(|engine| engine.add_attachment(name, file).map(|()| Vec::new()))
}

/// Returns the content of such a file.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn attachment(name: *mut u8, length: usize) -> *mut u8 {
    let name = unsafe { text(name, length) };
    call(|engine| engine.attachment(&name).map(<[u8]>::to_vec))
}

/// Returns what's wrong with a text for a kind of barcode, or `null`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_barcode(kind: *mut u8, kind_length: usize, content: *mut u8, length: usize) -> *mut u8 {
    let (kind, content) = unsafe { (text(kind, kind_length), text(content, length)) };
    call(|engine| Ok(json(&engine.check_barcode(&kind, &content)?)))
}

/// Returns a value the way a format prints it, or what's wrong with the format. Value and format are JSON.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn print_value(
    value: *mut u8,
    value_length: usize,
    format: *mut u8,
    format_length: usize,
    language: *mut u8,
    length: usize,
) -> *mut u8 {
    let (value, format) = unsafe { (text(value, value_length), text(format, format_length)) };
    let language = unsafe { text(language, length) };
    call(|engine| Ok(json(&engine.print_value(&value, &format, &language)?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn open_file(file: *mut u8, length: usize) -> *mut u8 {
    let file = unsafe { take(file, length) };
    call(|engine| engine.open_file(&file).map(|()| Vec::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn open_document(document: *mut u8, length: usize) -> *mut u8 {
    let document = unsafe { text(document, length) };
    call(|engine| engine.open_document(document).map(|()| Vec::new()))
}

#[unsafe(no_mangle)]
pub extern "C" fn document() -> *mut u8 {
    call(|engine| Ok(engine.document()?.into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn info() -> *mut u8 {
    call(|engine| Ok(engine.info()?.into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn save_file() -> *mut u8 {
    call(|engine| engine.save_file())
}

/// Returns a list of what's wrong with the data.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn check_data(data: *mut u8, length: usize) -> *mut u8 {
    let data = unsafe { text(data, length) };
    call(|engine| Ok(json(&engine.check_data(&data)?)))
}

/// Returns what PDFs from the template are like: the standards that they can follow, and what stands in the way of more.
#[unsafe(no_mangle)]
pub extern "C" fn review() -> *mut u8 {
    call(|engine| Ok(json(&engine.review(None)?)))
}

/// The same for a document that isn't open and can still be work in progress.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn review_document(document: *mut u8, length: usize) -> *mut u8 {
    let document = unsafe { text(document, length) };
    call(|engine| Ok(json(&engine.review(Some(&document))?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn render(data: *mut u8, data_length: usize, options: *mut u8, options_length: usize) -> *mut u8 {
    let (data, options) = unsafe { (text(data, data_length), text(options, options_length)) };
    call(|engine| engine.render(&data, &options))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn editor_open(document: *mut u8, length: usize, show_names: bool) -> *mut u8 {
    let document = unsafe { text(document, length) };
    call(|engine| Ok(json(&engine.editor_open(&document, show_names)?)))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn editor_splice(
    story: u32,
    at: usize,
    delete: usize,
    blocks: *mut u8,
    length: usize,
) -> *mut u8 {
    let blocks = unsafe { text(blocks, length) };
    call(|engine| Ok(json(&engine.editor_splice(story.into(), at, delete, &blocks)?)))
}

/// Sets how many empty pages there are after those of the document, and returns the number of all pages.
#[unsafe(no_mangle)]
pub extern "C" fn editor_extra_pages(count: usize) -> *mut u8 {
    call(|engine| Ok(json(&engine.editor_extra_pages(count)?)))
}

/// Says which family has the letters that a font from a PDF doesn't have, for all of them. This only counts for blocks
/// that come later.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn editor_substitutes(families: *mut u8, length: usize) -> *mut u8 {
    let families = unsafe { text(families, length) };
    call(|engine| engine.editor_substitutes(&families).map(|()| Vec::new()))
}

/// Returns the width and height of the pages, each with how many like this follow each other.
#[unsafe(no_mangle)]
pub extern "C" fn editor_sizes() -> *mut u8 {
    call(|engine| Ok(json(&engine.editor_sizes()?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_page(page: usize, with_paragraphs: bool) -> *mut u8 {
    call(|engine| Ok(engine.editor_page(page, with_paragraphs)?.into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_line(story: u32, page: usize, paragraph: usize, line: usize) -> *mut u8 {
    call(|engine| Ok(engine.editor_line(story.into(), page, paragraph, line)?.into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_outline(face: usize, glyph: u32) -> *mut u8 {
    call(|engine| Ok(engine.editor_outline(face, glyph).into()))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_caret(story: u32, page: usize, paragraph: usize, offset: usize, trailing: bool) -> *mut u8 {
    call(|engine| Ok(json(&engine.editor_caret(story.into(), page, Place { paragraph, offset, trailing })?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_lines(story: u32, page: usize, paragraph: usize) -> *mut u8 {
    call(|engine| Ok(json(&engine.editor_lines(story.into(), page, paragraph)?)))
}

/// `beside` is a paragraph, or -1 if every text box counts.
#[unsafe(no_mangle)]
pub extern "C" fn editor_hit(story: u32, page: usize, x: f32, y: f32, beside: i32) -> *mut u8 {
    let beside = usize::try_from(beside).ok();
    call(|engine| Ok(json(&engine.editor_hit(story.into(), page, x, y, beside)?)))
}

/// `object` is the number of something that is already in the document, or -1.
#[unsafe(no_mangle)]
pub extern "C" fn editor_anchor(
    story: u32,
    page: usize,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    object: i32,
) -> *mut u8 {
    let object = usize::try_from(object).ok();
    call(|engine| Ok(json(&engine.editor_anchor(story.into(), page, [x, y, width, height], object)?)))
}

/// The blocks that start on a page, each with its height there.
#[unsafe(no_mangle)]
pub extern "C" fn editor_starts(story: u32, page: usize) -> *mut u8 {
    call(|engine| Ok(json(&engine.editor_starts(story.into(), page)?)))
}

#[unsafe(no_mangle)]
pub extern "C" fn editor_selection(
    story: u32,
    page: usize,
    from_paragraph: usize,
    from_offset: usize,
    to_paragraph: usize,
    to_offset: usize,
) -> *mut u8 {
    let from = Place { paragraph: from_paragraph, offset: from_offset, trailing: false };
    let to = Place { paragraph: to_paragraph, offset: to_offset, trailing: false };
    call(|engine| Ok(json(&engine.editor_selection(story.into(), page, from, to)?)))
}

/// `goal` is the horizontal position to aim for when moving up or down, or not a number if there is none.
#[unsafe(no_mangle)]
pub extern "C" fn editor_step(
    story: u32,
    page: usize,
    paragraph: usize,
    offset: usize,
    trailing: bool,
    step: u32,
    goal: f32,
) -> *mut u8 {
    let place = Place { paragraph, offset, trailing };
    let goal = (!goal.is_nan()).then_some(goal);
    call(|engine| Ok(json(&engine.editor_step(story.into(), page, place, step.into(), goal)?)))
}

impl From<u32> for Story {
    fn from(number: u32) -> Self {
        match number {
            0 => Story::Body,
            1 => Story::Header,
            2 => Story::Footer,
            3 => Story::FirstHeader,
            4 => Story::FirstFooter,
            5 => Story::EvenHeader,
            _ => Story::EvenFooter,
        }
    }
}

impl From<u32> for Step {
    fn from(number: u32) -> Self {
        [Step::Left, Step::Right, Step::WordLeft, Step::WordRight, Step::Up, Step::Down, Step::LineStart, Step::LineEnd]
            [number.min(7) as usize]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn give(content: &[u8]) -> (*mut u8, usize) {
        let pointer = engine_alloc(content.len());
        unsafe { pointer.copy_from_nonoverlapping(content.as_ptr(), content.len()) };
        (pointer, content.len())
    }

    fn receive(reply: *mut u8) -> (u32, Vec<u8>) {
        let header = unsafe { std::slice::from_raw_parts(reply, 8) };
        let [length, status] = [0, 4].map(|at| u32::from_le_bytes(header[at..at + 4].try_into().unwrap()));
        let content = unsafe { std::slice::from_raw_parts(reply.add(8), length as usize) }.to_vec();
        unsafe { engine_free(reply, length as usize + 8) };
        (status, content)
    }

    #[test]
    fn passes_text_and_errors() {
        assert_eq!(receive(document()).0, 1);
        let font = crate::fonts::tests::file("Carlito-Regular");
        let (pointer, length) = give(&font);
        let (status, font) = receive(unsafe { add_font(pointer, length) });
        assert_eq!(status, 0);
        assert_eq!(
            String::from_utf8(font).unwrap(),
            r#"{"family":"Carlito","bold":false,"italic":false,"postscriptName":"Carlito-Regular"}"#
        );
        let (pointer, length) = give(b"");
        let (status, error) = receive(unsafe { open_document(pointer, length) });
        assert_eq!(status, 1);
        assert!(String::from_utf8(error).unwrap().starts_with(r#"{"code":"invalid-template","message":"#));
        assert!(engine_failure().is_null());
    }
}
