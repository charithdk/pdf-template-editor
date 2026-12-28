# Corrected copies of other libraries

People upload images that come from anywhere. So no file may stop the program or keep it busy for long, however strange it
is.

## `usvg`

This is [`usvg` 0.51.0](https://crates.io/crates/usvg/0.51.0), which reads SVG images. Its licence is MIT or Apache-2.0.
`usvg.patch` has everything that differs from the original. `Cargo.toml` in the folder above says that the engine uses this
copy.

### Texts with several fonts or scripts

The original shapes a whole text with each of its fonts and then puts the results together. That goes wrong in two ways:

- If the fonts join letters differently, some letters get lost, or the program stops. One word in another font is enough.
- If the text has two scripts with the same direction, such as "Q1 बिक्री", the letters of the second one aren't joined.

The copy divides a text wherever its direction, script or font changes, and shapes each piece once. The shaper gets to know
the text around the piece, so letters are also joined where only the font changes. The test `finds_a_font_for_each_letter` in
`src/svg.rs` checks it.

### Parts that lie deep inside each other

The original only limits how deep elements can lie inside each other. A pattern that is filled with another pattern, which is
filled with a third one and so on, can still go on until the stack is full, and that stops the whole program. The same is true
for clip paths, masks, markers, filters and parts of a text. The copy counts all of them together. The test
`refuses_what_is_too_deep` in `src/svg.rs` checks it.

### Files that are too much work

If each of 40 patterns uses the one before it twice, the original draws a trillion shapes. Copies of copies, clip paths,
masks, markers, filters and rules for styles can do the same, and so can a long path or text that is there many times. The
copy has a budget, `Options::work`, in units of about 10 nanoseconds. Everything that takes time is paid from it, before
it's done. Parts that are converted only once, although they are used several times, are paid for each time, because they
are drawn each time. When the budget is used up, reading ends with `Error::ElementsLimitReached`. `MAX_WORK` in `src/svg.rs`
says how large the budget is: more than twenty times as much as any of 3,435 real images needs. The test
`refuses_what_is_too_much` there checks it.

### Clip paths of clip paths

A clip path can be cut by another one, which can be cut by a third one, and so on. The original forgets the third one when it
writes the image or looks for texts in it. The same is true for masks. The test `prepares_images` in `src/svg.rs` checks it.

### Absurd numbers

Boxes with sides such as 1e-30 stop the original. So do thousands of arcs in a row that lead nowhere, and arcs with a radius
such as 1e60 consist of more curves than any computer could draw. Enormous texts along a curve would keep the program busy
forever, because it tries to measure the curve more exactly than numbers can be. The copy reads paths on its own instead of with
`svgtypes::SimplifyingPathParser`, and leaves out what it can't draw. The test `survives_what_is_absurd` in `src/svg.rs`
checks it.

## `simplecss`

This is [`simplecss` 0.2.2](https://crates.io/crates/simplecss/0.2.2), which reads the styles in SVG images. Its licence is
MIT or Apache-2.0. `simplecss.patch` has everything that differs from the original:

- The original goes back to the start of the text after almost every value, to find out in which line it is. That takes long in
  long texts. Now a position only says how many characters come before it.
- Rules for several elements at once share their declarations. The original copies them for each of the elements.
- The original calls itself again after each comment, so thousands of them stop the program. Rules for elements inside of
  elements could do the same, so they can have at most 100 parts.

The tests `refuses_what_is_too_much` and `survives_what_is_absurd` in `src/svg.rs` check it.

## Updating

Replace the folder by the new version, change into it, and run `patch -p1 < ../usvg.patch` or `patch -p1 < ../simplecss.patch`.
If the new version no longer needs the patch, delete the folder, the patch and its line in the section `[patch.crates-io]` of
`Cargo.toml`.
