# Template format

A template is a JSON document that describes the pages, together with the fonts, images and PDFs that it uses. The editor writes this for you. You can also write templates by hand or with a program, for example to turn templates from another system into these.

This page describes version 6 of the format. Templates of the versions 1 to 5 can still be opened.

```ts
import { readFile, writeFile } from 'node:fs/promises'
import { createTemplate, type TemplateDocument } from 'pdf-template-editor/generate'

const document: TemplateDocument = JSON.parse(await readFile('invoice.json', 'utf8'))
const logo = await readFile('logo.png')
const template = await createTemplate(document, { images: { 'images/logo.png': logo } })
await writeFile('invoice.pdftemplate', await template.toFile())
```

`createTemplate` checks the document and puts it together with its files. If there are mistakes, it throws a `PdfTemplateError` that lists all of them. The libraries for other languages open the finished `.pdftemplate` file. In TypeScript, the type `TemplateDocument` describes everything on this page.

## An example

```json
{
  "format": "pdf-template",
  "version": 6,
  "title": "Invoice",
  "language": "en-GB",
  "styles": {
    "normal": { "name": "Normal", "font": "Carlito", "size": 11, "color": "#1F2937", "lineSpacing": 1.1, "spaceAfter": 6 },
    "title": { "name": "Title", "role": "heading1", "font": "Carlito", "size": 24, "color": "#1E3A5F", "lineSpacing": 1, "bold": true }
  },
  "fallbackFonts": ["Template Symbols"],
  "inputs": [
    { "name": "customer.name", "type": "text", "required": true },
    { "name": "due", "type": "date" },
    {
      "name": "items",
      "type": "list",
      "required": true,
      "fields": [
        { "name": "name", "type": "text", "required": true },
        { "name": "price", "type": "number", "required": true }
      ]
    }
  ],
  "sample": {
    "customer": { "name": "Harbour Books Ltd" },
    "due": "2027-01-15",
    "items": [{ "name": "Oak shelf", "price": 1290.5 }, { "name": "Fitting", "price": 180 }]
  },
  "body": [
    { "type": "paragraph", "style": "title", "content": [{ "text": "Invoice for " }, { "variable": "customer.name" }] },
    {
      "type": "table",
      "columns": [3, 1],
      "headerRows": 1,
      "borders": "rows",
      "spaceAfter": 12,
      "rows": [
        {
          "cells": [
            { "content": [{ "type": "paragraph", "content": [{ "text": "Article", "bold": true }] }] },
            { "content": [{ "type": "paragraph", "align": "end", "content": [{ "text": "Price", "bold": true }] }] }
          ]
        },
        {
          "repeat": "items",
          "cells": [
            { "content": [{ "type": "paragraph", "content": [{ "variable": "items.name" }] }] },
            {
              "content": [
                {
                  "type": "paragraph",
                  "align": "end",
                  "content": [
                    { "variable": "items.price", "format": { "type": "number", "decimals": 2, "groupMark": ",", "prefix": "£" } }
                  ]
                }
              ]
            }
          ]
        }
      ]
    },
    {
      "type": "paragraph",
      "when": { "all": [{ "input": "due", "is": "given" }] },
      "content": [
        { "text": "Please pay by " },
        { "variable": "due", "format": { "type": "date", "pattern": "d MMMM yyyy" } },
        { "text": "." }
      ]
    }
  ]
}
```

- All sizes are in points. 72 points are one inch, or 2.54 cm.
- Colours are written `#RRGGBB`.
- Fields that the format doesn't have are mistakes. Nothing is skipped silently.

## The document

| Field | Meaning |
|---|---|
| `format`, `version` | Always `"pdf-template"` and `6`. |
| `title` | The name of the template. The PDF has the same title, unless `details` say something else. |
| `language` | The language of the text, such as `en-GB`. Screen readers use it, and dates get their names of months and weekdays from it. Without it, `en-US`. |
| `page` | [The size of the pages](#pages). Without it, A4. |
| `styles` | [Looks for paragraphs](#styles) by their keys. Paragraphs that name none, and empty cells of tables, use the one with the key `normal`. |
| `fallbackFonts` | [Fonts for letters](#fonts) that the chosen font doesn't have. |
| `inputs`, `sample` | [What changes from one PDF to the next](#inputs-and-data), and a complete example of it. |
| `header`, `body`, `footer` | Lists of [blocks](#blocks). Only `body` has to be there. |
| `firstPage` | `{ "header": […], "footer": […] }`, if they are different on the first page. |
| `evenPages` | The same for the pages with an even number. `header` and `footer` are only on the odd ones then. |
| `pageNumbers` | [How the pages are counted](#page-numbers). Without it, 1, 2, 3. |
| `details`, `bookmarks`, `attachments` | [What comes with the pages](#what-comes-with-the-pages) in the PDF. |
| `fontSubstitutes` | Written by the editor for [pages of existing PDFs](#pages-of-existing-pdfs). |

### Pages

This is what a document without `page` gets: A4 with margins of one inch.

```json
{
  "page": {
    "width": 595.28,
    "height": 841.89,
    "margins": { "top": 72, "right": 72, "bottom": 72, "left": 72 },
    "headerDistance": 36,
    "footerDistance": 36
  }
}
```

The two distances are those of the header and the footer from the edge of the page. If the header or footer needs more room than the margin has, the text makes room for it.

### Page numbers

With these, the first page has the number iv, and the next one has v:

```json
{
  "pageNumbers": { "format": "i", "start": 4 }
}
```

| Field | Meaning |
|---|---|
| `format` | `1` for 1, 2, 3, `a` for a, b, c, `A` for A, B, C, `i` for i, ii, iii, or `I` for I, II, III. Without it, `1`. After z come aa and bb. Numbers above 260 in letters and above 3999 in Roman numerals have digits. |
| `start` | The number of the first page. Without it, 1. Letters and Roman numerals have no 0. |

They count for every field with a `page-number`, and PDF programs show them beside the pages. They also say which pages are even, so here the first one is. `firstPage` is always about the first page, whatever its number is, and `page-count` is how many pages there are.

### Styles

| Field | Meaning |
|---|---|
| `name` | What the editor calls it. |
| `font`, `size`, `color` | |
| `lineSpacing` | 1 is single spacing, 2 is double. |
| `role` | What such a paragraph is for people using a screen reader: `heading1` to `heading6`, or `paragraph`. PDFs never skip a level: right below a `heading1`, a `heading3` counts as a heading of the second level. |
| `bold`, `italic`, `underline`, `strike` | `true` or `false`. |
| `align` | `start`, `center`, `end` or `justify`. `start` is left in English and right in Arabic. |
| `indent` | `{ "start": 0, "end": 0, "firstLine": 0 }`. If `firstLine` is below 0, the other lines are further in than the first. |
| `spaceBefore`, `spaceAfter` | Between two paragraphs, the larger one counts. Between two entries of a list, there is only the space that the paragraphs themselves set. |
| `keepWithNext` | Keeps the paragraph on the same page as the next one, as for headings. |

The first four rows have to be there, apart from `role`.

### What comes with the pages

A PDF is more than its pages:

```json
{
  "details": {
    "title": [{ "text": "Invoice for " }, { "variable": "customer.name" }],
    "author": "Northfold Joinery",
    "subject": "Shelves and tables made of oak",
    "keywords": "invoice, joinery"
  },
  "bookmarks": "shown",
  "attachments": [
    { "file": "attachments/terms.pdf", "name": "Terms of sale.pdf", "description": "Our terms of sale", "relationship": "supplement" }
  ]
}
```

- `details` are what PDF programs show about a document, and what helps to find it. They are [texts with inputs](#texts-with-inputs).
- `bookmarks` are a list of the headings that PDF programs show beside the pages. There's always one, unless you write `none`. With `shown`, programs open the list together with the file, if they can.
- `attachments` are files that every PDF brings along. Pass their content to `createTemplate`: `{ attachments: { 'attachments/terms.pdf': terms } }`. To attach a file to a single PDF, such as an electronic invoice, pass it to `render` instead.

An attachment has these fields. Only `file` has to be there.

| Field | Meaning |
|---|---|
| `file` | The name of the file in the template. It starts with `attachments/`. |
| `name` | What it's called in the PDF. Without it, the same. |
| `description` | What it is, for people who see it in a list. |
| `relationship` | What it has to do with the document: `source` if the document was made from it, `data` if it has the data that the document shows, `alternative` if it says the same in another form, `supplement` if it adds something, or `unspecified`. |
| `type` | The kind of file, such as `application/pdf`. Without it, the ending of the name decides. |

## Inputs and data

An input has a `name`, a `type`, and `"required": true` if every PDF needs it. Dots in a name group values: `customer.name` is `{ "customer": { "name": … } }` in the data. The names use letters, digits, `-` and `_`.

| `type` | What the data contains |
|---|---|
| `text` | Any text or number. |
| `number` | A number, or a text such as `"1234.50"`, which keeps every digit. |
| `date` | A day such as `"2026-12-24"`, or with a time, as in `"2026-12-24T18:30"`. It's printed as it is there. No time zone changes it. |
| `boolean` | `true` or `false`. |
| `image` | The content of a PNG, JPEG or [SVG](#svg-images) file as Base64, the text of an SVG file, or the name of an image in the template, such as `"images/logo.png"`. |
| `list` | An array of objects. The input's `fields` say what is in each of them. They can be lists again. |

A value that is `null`, `""` or not there is missing. That is only a mistake if the input is required. A required list needs at least one entry.

Fields of a list are used with its name in front: `items.price`, and `orders.items.price` if the items are in a list called `orders`. This only works in [what repeats for the list](#what-repeats).

### Texts with inputs

Some texts aren't printed as a part of the pages, such as the description of an image. They can have inputs, too. Then they are a list of texts and variables: `[{ "text": "Photo of " }, { "variable": "items.name" }]`. A variable can have a [`format`](#formats). Without inputs, the text alone is enough: `"Photo of the shop"`.

## Blocks

Every block has a `type`. All of them can have a [condition](#conditions) in `when`.

### `paragraph`

| Field | Meaning |
|---|---|
| `content` | [Pieces of text](#text). Without it, the line is empty. |
| `style` | The key of a style. Without it, `normal`. |
| `align`, `lineSpacing`, `spaceBefore`, `spaceAfter`, `indent` | The same as in a style, and count more than what the style says. |
| `list` | Makes the paragraph an entry of a list with bullets or numbers. |

```json
{ "type": "paragraph", "list": { "type": "number", "level": 1, "label": "a)" }, "content": [{ "text": "An entry of a list in a list" }] }
```

The `type` of a `list` is `bullet`, `number`, or `plain` for a further paragraph of the same entry. The `level` goes from 0 to 8. The `label` is the character of the bullet, or the first number as it should look: `1.`, `a)`, `(i)`, `A.`, or `1.1.` for numbers with those of the levels above. A list starts with the number in `start`, or goes on from the last list if that is `"continue"`.

### `table`

| Field | Meaning |
|---|---|
| `columns` | How wide the columns are compared with each other: `[3, 1]`. |
| `rows` | See below. |
| `headerRows` | How many rows at the top are headings. They appear again on every page. |
| `headerColumns` | How many columns at the start are headings for their rows. Only screen readers show a difference. |
| `layout` | `true` if the table only puts things next to each other. Screen readers then read what is in it one after the other, as if there were no table. They always do if the finished table has only one row or one column, and no headings. |
| `borders` | `none`, `rows` for a line below each row, or `grid`. Without it, `none`. |
| `borderColor`, `borderWidth` | Without them, black and 0.5. |
| `cellPadding` | Without it, `{ "x": 5.4, "y": 3 }`. |
| `width`, `align` | How much of the width of the text it takes up, up to 1, and where it is if that is less than 1. |
| `spaceAfter` | |

A row has `cells`, and can have a least `height`, a list in [`repeat`](#what-repeats) and a condition in `when`. A cell has:

| Field | Meaning |
|---|---|
| `content` | Paragraphs. |
| `colspan`, `rowspan` | For a cell that is several columns wide or rows high. As in HTML, the places that it reaches into are left out. |
| `background` | A colour. |
| `borders` | Lines of its own: `{ "bottom": { "color": "#1E3A5F", "width": 1 } }`, also for `top`, `left` and `right`. |
| `verticalAlign` | `top`, `middle` or `bottom`. |

### `image`

```json
{ "type": "image", "source": "images/logo.png", "width": 120, "height": 40, "alt": "Northfold Joinery" }
```

| Field | Meaning |
|---|---|
| `source` | The name of an image in the template. |
| `variable` | In place of `source`, the name of an input of the type `image`. If the data has none, its room stays empty. |
| `width`, `height` | |
| `fit` | How the image fills this room if it has other proportions: `contain` shows all of it, `cover` cuts off what is too much, and `stretch` distorts it. Without it, `stretch` for a `source` and `contain` for a `variable`. |
| `anchor` | Where the image is if it's smaller than its room, and which part of it always stays: `top-left`, `top`, `top-right`, `left`, `center`, `right`, `bottom-left`, `bottom` or `bottom-right`. |
| `alt`, `decorative` | What the image shows, for people who can't see it, as a [text with inputs](#texts-with-inputs), or `"decorative": true` if it has no meaning. |

An image between paragraphs can also have `align` and `spaceAfter`, or a [`placement`](#placement). So can barcodes, fields and shapes.

#### SVG images

Logos, drawings and charts as SVG images are sharp at every size. They can have everything that PDFs can have: shapes, text, gradients, patterns, masks, clip paths, transparency, and PNG, JPEG and SVG images inside of them. PDFs can't have filters such as shadows and blur, so those are left out.

- **Text** turns into shapes as soon as the image is added. It uses the fonts that the template has at that time, not those inside the image. Text in another font gets a similar one, such as Liberation Sans for Arial, or the font of normal text. For an image from the data, only the fonts count that the template itself uses.
- **Mistakes** are pictures at other addresses, parts in HTML (`foreignObject`) without a substitute, and letters that no font has, because something would be missing in the PDF.
- **Too many parts** are a mistake as well. A few lines are enough to use the same part a billion times, so there's a limit. It's more than twenty times what any of 3,435 images from published packages needed, and large files can have more.

The editor turns images into PNG if they would look different otherwise, so shadows stay when somebody adds an image there.

### `barcode`

```json
{
  "type": "barcode",
  "kind": "qr",
  "content": [{ "text": "https://example.com/customers/" }, { "variable": "customer.name" }],
  "width": 72,
  "height": 72
}
```

The `kind` is `qr`, `code-128`, `code-39`, `ean-13`, `ean-8`, `upc-a` or `itf-14`. The `content` is a [text with inputs](#texts-with-inputs). The other fields are `color`, `showText` to print the content below the bars, and `alt`. If all of the content is empty, nothing is drawn.

### `form-field`

Something that people fill in, tick, choose or sign in the finished PDF:

```json
{
  "type": "form-field",
  "kind": "text",
  "name": "delivery.note",
  "label": "Where to leave the parcel",
  "width": 240,
  "height": 40,
  "border": { "color": "#9CA3AF", "width": 1 },
  "multiline": true,
  "value": [{ "text": "In front of the door of " }, { "variable": "customer.name" }]
}
```

| Field | Meaning |
|---|---|
| `kind` | `text`, `checkbox`, `radio`, `dropdown` or `signature`. |
| `name` | Programs find what somebody has filled in under this name. It's written like that of an input. Fields with the same name are one field that is there several times. In [what repeats](#what-repeats), the number of the entry is added: `children.name.2`. |
| `label` | What to fill in, for people who can't see the page. Many programs also show it next to the mouse. This is a [text with inputs](#texts-with-inputs), and so is `value`. |
| `width`, `height` | |
| `fill`, `border` | A colour, and a line around the field. |
| `required` | Whether it has to be filled in. PDF programs mark such fields, or refuse to send the form. |
| `readOnly` | Shows a value that nobody can change. |
| `value` | For `text` and `dropdown`: what is in it at first. |
| `textAlign` | For `text` and `dropdown`: `start`, `center` or `end`. |
| `multiline`, `maxLength` | For `text`: whether it can have several lines, and how many letters fit in at most. |
| `checked` | For `checkbox` and `radio`: `true`, or a [condition](#conditions) such as `{ "all": [{ "input": "paid", "is": "yes" }] }`. |
| `option` | For `radio`: what the button stands for. Of the buttons with the same `name`, only one can be on. |
| `options`, `editable` | For `dropdown`: the choices, such as `["Post", { "text": "Courier", "value": "C" }]`, and whether people can write something else. |

The text in a field looks like the style `normal`. `font`, `size`, `color`, `bold` and `italic` change that.

### `shape`

```json
{
  "type": "shape",
  "shape": "rounded-rectangle",
  "width": 220,
  "height": 40,
  "fill": "#FEF3C7",
  "border": { "color": "#D97706", "width": 1 },
  "content": [{ "type": "paragraph", "content": [{ "text": "Thank you for your order!" }] }]
}
```

The `shape` is `rectangle`, `rounded-rectangle`, `ellipse`, `triangle`, `diamond`, `line` or `arrow`. With paragraphs in its `content`, it's a text box that becomes higher if they need it. The other fields are `padding`, `verticalAlign` and `alt`. A `line` or an `arrow` starts in the corner that `from` names, such as `bottom-left`, and ends in the opposite one.

### `page-break`

What follows starts on a new page.

### `section`

Blocks that [repeat for a list](#what-repeats).

### Placement

Without a `placement`, an image, barcode, field or shape has a line of its own. With one, it's beside the text:

```json
{
  "type": "image",
  "source": "images/logo.png",
  "width": 60,
  "height": 60,
  "placement": { "wrap": "square", "x": 391, "y": 0 }
}
```

It belongs to the block after it and moves along with it.

- `wrap` says what the text does: `square` flows around it, `top-bottom` goes on below it, and with `behind` and `front` the text runs over it or under it.
- `x` and `y` count from the left edge of the text and the top of the next block. With `"origin": "page"`, they count from the top left corner of the page.

## Text

A paragraph has a list of pieces. Each is one of these:

| Piece | What is printed |
|---|---|
| `{ "text": "Dear " }` | This text. `\n` starts a new line, and `\t` is a [tab](#tabs). |
| `{ "variable": "customer.name" }` | The value of an input. A `format` says how it looks. |
| `{ "field": "page-number" }` | The number of the page. This and `page-count` only work in headers and footers. |
| `{ "field": "entry-number" }` | In what repeats, the number of the entry, counted from 1. |
| `{ "image": { … } }` | An image as large as a letter or a word. It has the same fields as a block, apart from its place. |
| `{ "barcode": { … } }` | The same with a barcode. |
| `{ "formField": { … } }` | The same with a field. Its text looks like the piece itself. |

Each piece can look different from the style of its paragraph. For that, it has `bold`, `italic`, `underline`, `strike`, `size`, `color`, `highlight`, `font`, `position` (`superscript` or `subscript`) and `link`, which is an address that starts with `https://`, `http://`, `mailto:` or `tel:`. It can also have a condition in `when`.

```json
{
  "type": "paragraph",
  "content": [
    { "text": "Questions? " },
    { "text": "Write to us", "link": "mailto:hello@example.com", "underline": true, "color": "#1D4ED8" },
    { "text": " and tell us when your invoice was due: " },
    { "variable": "due", "format": { "type": "date", "pattern": "EEEE, d MMMM" }, "bold": true }
  ]
}
```

### Tabs

After a tab, a line goes on at a certain place:

- **In headers and footers**, every line has three places. The first tab leads to the middle between the margins, and the text after it is centred there. The second one leads to the end of the line, where the text after it ends.
- **Everywhere else**, also in the tables and text boxes of a header, a tab leads to the next multiple of 36 points from the edge of the text.

So this header has a name at one side and the page number at the other:

```json
{
  "header": [
    { "type": "paragraph", "content": [{ "text": "Northfold Joinery\t\tPage " }, { "field": "page-number" }] }
  ]
}
```

A line with tabs doesn't follow the `align` of its paragraph. If its texts are too long for their places, they move on, at last to the next line. In the values of inputs, and in templates of older versions, a tab is only a space.

## Formats

Without a `format`, values are printed as they are in the data, and `true` and `false` as Yes and No.

A format says everything itself. The language of the document never changes how a number looks, so your PDFs stay the same after an update of this library.

### Numbers

```json
{ "type": "number", "decimals": 2, "decimalMark": ",", "groupMark": ".", "suffix": " €" }
```

This prints 1290.5 as 1.290,50 €.

| Field | Meaning |
|---|---|
| `decimals` | How many digits come after the decimal mark. Without it, as many as in the data. With 2 of them, 0.125 becomes 0.13. |
| `dropZeros` | Leaves out zeros at the end: 12.50 becomes 12.5. |
| `decimalMark` | Without it, a point. |
| `groupMark` | What stands between groups of digits: the comma in 1,290. Without it, nothing. |
| `grouping` | `thousands` for 1,234,567 or `indian` for 12,34,567. |
| `shift` | Moves the decimal mark. With `2`, 0.19 is printed as 19, as for percentages. |
| `prefix`, `suffix` | What stands in front of the digits and after them. |
| `negativePrefix`, `negativeSuffix` | The same for numbers below 0. Without them, there's a minus in front of everything. |
| `zeroDigit` | The digit for 0 in other scripts, such as `"٠"`. |

### Dates

```json
{ "type": "date", "pattern": "EEEE, d. MMMM yyyy", "language": "de" }
```

This prints 2026-12-24 as Donnerstag, 24. Dezember 2026.

| Letters | What is printed |
|---|---|
| `yyyy`, `yy` | 2026, 26 |
| `M`, `MM`, `MMM`, `MMMM` | 3, 03, Mar, March |
| `LLL`, `LLLL` | The names of a month without a day beside it. They are others in some languages. |
| `d`, `dd` | 5, 05 |
| `EEE`, `EEEE` | Thu, Thursday |
| `H`, `HH`, `mm`, `ss` | 9, 09, minutes, seconds |
| `h`, `hh`, `a` | Hours up to 12, with AM and PM |

Everything else is printed as it is. Put letters that aren't part of the date in single quotes: `d. MMMM 'at' HH:mm`. Without a `language`, the names are in that of the document.

### Yes and no

```json
{ "type": "boolean", "yes": "☑ Paid", "no": "☐ Paid" }
```

## Conditions

A part with `when` is only there if the condition is met:

```json
{
  "type": "paragraph",
  "when": { "any": [{ "input": "due", "is": "missing" }, { "input": "due", "is": "less-than", "value": "2027-01-01" }] },
  "content": [{ "text": "Please pay as soon as you can." }]
}
```

With `all`, each comparison has to be true, and with `any`, one of them.

| `is` | For | True if |
|---|---|---|
| `given`, `missing` | All types | there is a value or not. A list without entries is missing. |
| `yes`, `no` | `boolean` | A missing value is a no. |
| `equal-to`, `not-equal-to` | `text`, `number`, `date` | the input is the same as `value`. Capital letters make no difference. |
| `more-than`, `less-than`, `at-least`, `at-most` | `number`, `date` | For dates, more means later. |

Conditions work on blocks, table rows and pieces of text. If all pieces of a paragraph are hidden, the whole line goes.

## What repeats

Table rows and sections appear once for each entry of a list:

```json
{
  "type": "section",
  "repeat": "items",
  "newPage": true,
  "content": [
    { "type": "paragraph", "style": "title", "content": [{ "field": "entry-number" }, { "text": ". " }, { "variable": "items.name" }] },
    {
      "type": "paragraph",
      "when": { "all": [{ "input": "items.price", "is": "more-than", "value": 1000 }] },
      "content": [{ "text": "We deliver this for free." }]
    }
  ]
}
```

- `newPage` starts each entry but the first one on a new page.
- A condition of a section or of a row that repeats is checked for every entry. Entries that aren't shown aren't counted by `entry-number`.
- A section can have other sections in it, and tables with rows that repeat. In a section for `orders`, a row can repeat for `orders.items`.
- Rows below each other that repeat for the same list repeat together, for example one with a name and one with a description. The same goes for rows that repeat for a list inside this list.

## Fonts

The package comes with Carlito, Caladea, Liberation Sans, Liberation Serif and Liberation Mono. For any other font, pass its files to `createTemplate`: `{ fonts: [regular, bold] }`. The finished template file contains all fonts that it uses.

If a font doesn't have a letter, those in `fallbackFonts` are tried one after the other. The editor's own templates have `"Template Symbols"` there, which comes with the package too. It has signs such as ✓, ☐, ★ and → and those of many currencies.

## Pages of existing PDFs

When you open a PDF in the editor, each of its pages becomes a block of the type `pdf-page`. It says where every line and picture is in the PDF, which is part of the template. Only the editor and `loadTemplate` can write these blocks. You can still change some things in them with a program: the texts in their `frames`, `variable` and `format`, `when`, and `repeat`.

## What isn't possible yet

- Tables, sections and shapes in table cells or text boxes. Images and barcodes can be part of the text there.
- Sections in the text of a page from an existing PDF. The whole page can be in one.
- Page breaks in headers, footers and tables.
- Fields in headers and footers, and in what is on every page of an existing PDF.
