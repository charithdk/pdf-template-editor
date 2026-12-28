//! How data gets in and out of a WebAssembly module, for the engine as well as for the reader.
//!
//! Text and files go in as UTF-8 or bytes in memory from [`alloc`], which belongs to the module once it's passed on.
//! Every call returns a pointer to a reply: the length of its content and its status, 0 or 1 for an error, both as four
//! bytes with the lowest first, and then the content. The caller releases it like any other memory, with the length of
//! the content plus 8.
//!
//! If a call ends in a trap, the instance can't be used any more. [`failure`] may then know the reason.

use serde::Serialize;
use std::ptr::null;
use std::sync::OnceLock;

static FAILURE: OnceLock<Vec<u8>> = OnceLock::new();

/// Without enough memory, this traps, so that nobody writes to a place that belongs to something else.
pub fn alloc(length: usize) -> *mut u8 {
    Box::leak(vec![0; length].into_boxed_slice()).as_mut_ptr()
}

/// # Safety
/// The pointer has to come from this module, together with its length.
pub unsafe fn take(pointer: *mut u8, length: usize) -> Vec<u8> {
    unsafe { Vec::from_raw_parts(pointer, length, length) }
}

/// # Safety
/// As for [`take`].
pub unsafe fn text(pointer: *mut u8, length: usize) -> String {
    String::from_utf8_lossy(&unsafe { take(pointer, length) }).into_owned()
}

/// Why the last call trapped, as a reply that must not be freed, or 0.
pub fn failure() -> *const u8 {
    FAILURE.get().map_or(null(), |message| message.as_ptr())
}

/// Runs a call and packs what it returns.
pub fn call<E: Serialize>(run: impl FnOnce() -> Result<Vec<u8>, E>) -> *mut u8 {
    #[cfg(target_family = "wasm")]
    std::panic::set_hook(Box::new(|info| drop(FAILURE.set(reply(1, info.to_string().as_bytes())))));
    let reply = match run() {
        Ok(content) => reply(0, &content),
        Err(error) => reply(1, &json(&error)),
    };
    Box::leak(reply.into_boxed_slice()).as_mut_ptr()
}

fn reply(status: u32, content: &[u8]) -> Vec<u8> {
    let mut reply = Vec::with_capacity(content.len() + 8);
    reply.extend((content.len() as u32).to_le_bytes());
    reply.extend(status.to_le_bytes());
    reply.extend(content);
    reply
}

pub fn json(value: &impl Serialize) -> Vec<u8> {
    serde_json::to_vec(value).unwrap_or_default()
}
