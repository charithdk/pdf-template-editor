# pdf-template-editor

A React editor for PDF templates that works like Word, and a generator that fills them in with data. The generator runs in browsers and in Node.js, and doesn't need React. There are also [libraries for Java, Python, .NET and Go](https://github.com/charithdk/pdf-template-editor#use-it-in-your-language). They all make exactly the same PDFs from the same template files.

## The editor

```tsx
import { useState } from 'react'
import { PdfTemplateEditor } from 'pdf-template-editor'
import type { PdfTemplate } from 'pdf-template-editor/generate'
import 'pdf-template-editor/styles.css'

export function Designer() {
  const [template, setTemplate] = useState<PdfTemplate>()
  return (
    <div style={{ height: '100vh' }}>
      <PdfTemplateEditor template={template} onChange={setTemplate} />
    </div>
  )
}
```

- The editor fills the element around it, so that element needs a height.
- Without a `template`, it starts with an empty page.
- `onChange` gets a new `PdfTemplate` after every change. You can pass it back right away, as above, or later, for example when it has been saved. The cursor and the undo history stay as they are.
- Any other template that you pass is opened instead of the current one.

[Writing templates](https://github.com/charithdk/pdf-template-editor/blob/main/docs/writing-templates.md) is a guide for the people who use the editor. It shows how to work with inputs, formats, conditions, parts that repeat, and forms.

Everything works without a mouse. Most keys do the same as in Word. On a Mac, use ⌘ instead of Ctrl, except for Ctrl+Space.

| Keys | What they do |
|---|---|
| F1 | Show all shortcuts |
| Ctrl+Z, Ctrl+Y | Undo, redo |
| Ctrl+F, Ctrl+H | Find, replace (⌥⌘F on a Mac) |
| Ctrl+B, Ctrl+I, Ctrl+U, Ctrl+Shift+X | Bold, italic, underline, strikethrough |
| Ctrl+=, Ctrl+Shift+= | Subscript, superscript |
| Ctrl+Shift+<, Ctrl+Shift+> | Smaller, larger |
| Ctrl+K | Link |
| Ctrl+Space, Ctrl+\\ | Clear the look of the letters, clear all formatting |
| Ctrl+L, Ctrl+E, Ctrl+R, Ctrl+J | Align at the start, center, at the end, justify |
| Ctrl+M, Ctrl+Shift+M | Move in, move out |
| Ctrl+Shift+7, Ctrl+Shift+8 | Numbered list, bulleted list |
| Ctrl+1, Ctrl+5, Ctrl+2 | Single, one and a half, and double line spacing |
| Ctrl+Alt+0, Ctrl+Alt+1 to 3 | Normal, Heading 1 to 3 |
| Ctrl+Enter | Page break |
| Ctrl+Shift+Space, Ctrl+Shift+Hyphen | A space or hyphen where no line ends |
| Alt+F10, Escape | Go to the toolbar, and back to the text |
| Ctrl+F6, Ctrl+Shift+F6 | Go to the next or previous part of the editor |
| Ctrl+Alt+5 | Select the next image, shape, barcode or field |

## Save and open templates

```ts
import { createTemplate, loadTemplate } from 'pdf-template-editor/generate'

const file = await template.toFile()      // the content of a .pdftemplate file, as a Uint8Array
const same = await loadTemplate(file)     // also takes an ArrayBuffer, Blob or File, and PDFs (see below)

const json = template.document            // the template as plain JSON, without its fonts and images
const again = await createTemplate(json, { images: { 'images/logo.png': logo } })
```

`json` is a `TemplateDocument`. The types in the package and the [reference of the template format](https://github.com/charithdk/pdf-template-editor/blob/main/docs/template-format.md) describe all of its parts, so you can also write templates by hand or with a program. Images have to be PNG, JPEG or SVG files. The editor converts all others that the browser can show, and SVG files with effects that PDFs can't have.

## Existing PDFs

`loadTemplate` also makes templates from PDFs that other programs have made:

```ts
const template = await loadTemplate(pdf)
const unlocked = await loadTemplate(pdf, { password: 'secret' })    // if it's locked
```

At first, the pages look exactly as in the PDF. In the editor, people can change them:

- **Text.** Click into it and type. If a paragraph gets longer, everything below it moves down, and on to further pages.
- **Inputs.** Select some text and choose "Make the selected text an input". In a table, "Make a list" turns the rows into one that repeats for each entry of a list, and keeps their texts as sample data.
- **On top.** Text boxes, images, shapes, codes and fields can go anywhere on the page. They move down with what is above them, unless you say that they stay at their place.
- **Text blocks.** PDFs don't say which lines belong together, so that is worked out from how the page looks. Where it's wrong, the menu "Text block" joins and splits. There you can also have a text block on every page that is added, like a footer, and put page numbers into it.

Whatever nobody touches stays as it was. The text that people delete is also gone from the template file.

Not everything is possible:

- PDFs often contain only the letters that they need. Words with other letters use the most similar font of this package.
- Scanned pages are pictures, and very large drawings stay as they are too. You can write on top of them, but not change what is there.
- The columns of tables keep their widths. Rows can be added and deleted.
- Text that runs from right to left can move, but not be changed.
- Comments and form fields become a part of the page, with what is filled in. Bookmarks, attachments and the tags for screen readers get lost.
- Therefore, PDFs with such pages can't claim to follow PDF/A or PDF/UA. `render` refuses to make them if you ask for one of these standards.
- Any change breaks the signature of a signed PDF. The editor warns people about that.

If a PDF was made with `includeTemplate`, `loadTemplate` opens the template inside instead. If a PDF can't be opened, it throws a `PdfTemplateError`. Its `code` is `password-needed` if the password is missing or wrong, and `invalid-pdf` otherwise.

The libraries for other languages make the same PDFs from such templates. But they can't open the PDFs themselves, only template files.

## Make PDFs

```ts
import { readFile, writeFile } from 'node:fs/promises'
import { loadTemplate } from 'pdf-template-editor/generate'

const template = await loadTemplate(await readFile('invoice.pdftemplate'))
const pdf = await template.render({
  customer: { name: 'Ada Lovelace' },
  due: '2027-01-15',
  paid: false,
  logo: await readFile('logo.png'),
  items: [{ name: 'Pen', price: 12.5 }],
})
await writeFile('invoice.pdf', pdf)
```

`template.inputs` lists what the template needs, for example to build a form. `template.sample` is a complete example of the data.

The data can be an object or JSON. The type of each input says what it can be:

| Type | In the data |
|---|---|
| Text | A text or a number |
| Number | A number, or a text such as `'12.50'`, which keeps the last zero if the template doesn't say how to print it |
| Date | A text such as `'2026-12-24'` or `'2026-12-24T18:30'`, or a `Date` |
| Yes or no | `true` or `false` |
| Image | The content of a PNG, JPEG or SVG file: a `Uint8Array`, an `ArrayBuffer`, a `Blob`, or Base64. SVG can also be a text. Photos are turned upright. |
| List | An array of objects |

A `Date` is printed with the day and time that it has on the computer that makes the PDF. `new Date('2026-12-24')` is midnight in London, which is still December 23 in New York. So if you only have a day, pass it as text.

`render` takes these options as its second argument:

| Option | Meaning |
|---|---|
| `standards` | Standards that the PDF has to meet: `['PDF/A-3a', 'PDF/UA-1']` or one of the two for PDF 1.7, `['PDF/A-4', 'PDF/UA-2']` or one of the two for PDF 2.0. With attached files, PDF/A-4 is called `PDF/A-4f`. |
| `version` | `'1.7'` or `'2.0'`. Without it, 1.7 or what the standards need. |
| `date` | When the PDF says it was made. Without it, that is now. The same template, data and date always give the same file, byte for byte, unless it's locked. |
| `includeTemplate` | Attaches the template file to the PDF. To change the template later, open the PDF in the editor. |
| `attachments` | Files that only this PDF gets, for example `[{ name: 'invoice.xml', content: xml, relationship: 'alternative' }]`. The `content` is the bytes of the file or its text. A `description` and a `type` such as `application/xml` can be there, too. |
| `password` | People need this password to open the PDF, which is encrypted with AES-256. It can have Latin, Greek and Cyrillic letters, digits and the usual signs. If it's there but `undefined`, `render` throws an error, so that a forgotten setting doesn't lead to a PDF that everybody can open. |
| `permissions` | What people can do with the PDF: `['print', 'copy']`, for example. The others are `print-draft` (only in low quality), `change`, `comment`, `fill-in` (fields) and `arrange-pages`. Without this option, people can do everything. |
| `ownerPassword` | People who open the PDF with this password can do everything with it, whatever `permissions` says. Without it, nobody can. |

PDF programs respect `permissions`, but they are no protection against somebody who writes a program of their own. PDF/A allows neither passwords nor permissions.

### Forms

A template can have fields that people fill in, tick, choose from or sign in the finished PDF. What is in them at first can come from the data.

- Programs find each field under the name that it has in the template. In a part that repeats, the number of the entry is added, such as `children.name.2`.
- A signature box is an empty field for a digital signature. People sign it in a program such as Adobe Acrobat, and servers with a library for signatures.
- With `permissions: ['fill-in']`, people can fill in the form, but not change anything else.

### If something is wrong with the data

`render` throws a `PdfTemplateError` that lists everything to fix. `check` gives you the same list without making a PDF:

```ts
const problems = await template.check(data)
// [{ path: 'items[2].price', code: 'missing', message: 'items[2].price is missing' }, …]
```

The messages are in English. For messages of your own, use the `code`:

| Code | Meaning |
|---|---|
| `missing` | There is no value for a required input, or no entry in a required list. |
| `wrong-type` | The value doesn't fit the type of the input. That can also be an image that is neither PNG nor JPEG nor SVG. |
| `bad-image` | The image is damaged, of a rare kind that can't be printed, or an SVG image with a part that can't be printed. |
| `missing-letter` | No [font](#fonts) of the template has one of the letters. |
| `bad-barcode` | The [barcode](#qr-codes-and-barcodes) can't hold this value. |
| `bad-value` | The value doesn't fit into its [field](#forms): it isn't one of the options, or longer than the field allows. |
| `too-long` | A text box has more text than fits on a page. |

### PDFs that everybody can read

`review` says which standards PDFs from a template can meet, and lists what stands in the way of the others or makes the PDFs hard to read for some people:

```ts
const { standards, findings } = await template.review()
// standards: ['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f']
// findings: [{ level: 'error', standards: ['PDF/UA-1', 'PDF/UA-2'], code: 'missing-label', path: 'body[7]', message: '…' }, …]
```

An `error` with `standards` is what `render` refuses to make a PDF for with one of these standards. Without `standards`, it refuses in any case. A `warning` with `standards` is something that only goes wrong with some data, such as a description that comes from an input that can be empty. The other warnings are for people:

| Code | Meaning |
|---|---|
| `low-contrast` | Text is hard to read, because its colour is too similar to what is behind it. `suggestedColor` is the nearest shade that is easy to read. |
| `hard-to-scan` | The same for the bars of a barcode. |
| `missing-table-heading` | A table has neither a heading row nor a heading column. If it only puts things next to each other, it can say so with [`layout`](https://github.com/charithdk/pdf-template-editor/blob/main/docs/template-format.md#table). |
| `missing-headings` | A document of more than two pages has no headings. |
| `private-sign` | A font for icons is used. Screen readers skip its signs. |
| `missing-letter`, `bad-barcode`, `bad-value` | The sample data doesn't fit the template. |

No program can find everything. Somebody has to check whether descriptions are right, and whether the text is in a sensible order.

The tab "Checks" in the editor shows the same findings, leads to each place and helps to repair it.

## Fonts

The package comes with open fonts that have the same letter widths as the common ones in Word:

| Font in the package | Same widths as |
|---|---|
| Carlito | Calibri |
| Liberation Sans | Arial |
| Liberation Serif | Times New Roman |
| Caladea | Cambria |
| Liberation Mono | Courier New |

Text that is pasted from Word gets the one that matches. People can add other fonts from TTF or OTF files in the font menu of the editor, and your app can add them for a template:

```ts
const fonts = [await readFile('Tajawal-Regular.ttf'), await readFile('Tajawal-Bold.ttf')]
const template = await createTemplate(json, { fonts })    // or loadTemplate(file, { fonts })
```

A template file contains the complete fonts that the template uses, so their licences have to allow that.

Templates made in the editor also contain Template Symbols, a small font for signs that the others don't have, such as ✓, ☐, ★, → and those of many currencies. It's tried for every letter that the chosen font doesn't have. If you write templates by hand, name it in `fallbackFonts`. You can add other fonts there too, for example for names in another script. If none of them has a letter that is in the data, `render` says so in a `PdfTemplateError`.

## QR codes and barcodes

A code can hold text, inputs or both, such as `https://example.com/orders/{number}`. If all of it is empty, nothing is drawn.

| Kind | What it holds |
|---|---|
| `qr` | Any text |
| `code-128` | English letters, digits and signs |
| `code-39` | Digits, capital letters A to Z, spaces and `- . $ / + %` |
| `ean-13`, `ean-8`, `upc-a`, `itf-14` | The number of a product, complete with its check digit |

- If the data doesn't fit, for example because of a wrong check digit, `render` says so in a `PdfTemplateError`.
- The code is exactly as large as its bars. Scanners need some white space on all sides, and bars that aren't too thin, so print one and try it.

## Good to know

- **Bundlers.** Vite and Next.js need no configuration.
- **Next.js.** A `PdfTemplate` can't be passed from a server component to a client component. Pass the template file or its JSON, and open it in the client component. PDFs can also be made on the server, for example in a route handler.
- **Size.** The editor, the engine and the first fonts are about 3 MB compressed. The engine and the fonts are loaded when they are first needed. Each further font adds 0.2 to 0.9 MB, but only if a template uses it, and the first PDF that somebody opens adds 1.9 MB.
- **Files from strangers.** Templates contain no scripts, and the engine refuses images that would take too much time or memory. Still, an SVG image of several megabytes can take some seconds. If anybody can send you images or template files, limit how large they may be.
- **Browsers.** The editor needs Chrome or Edge 114, Firefox 125, Safari 17, or a newer version of these.
- **Accessibility.** Automatic tests check the editor against WCAG 2.2 AA. It was tried with the screen reader Orca on Linux, but not yet with NVDA, JAWS or VoiceOver. It follows the contrast themes of Windows.
- **Language.** The editor's own texts are in English. Templates can be in any language. In the editor, text that is written from right to left works too.
- **Content security policy.** If your site has one, `script-src` has to allow `'wasm-unsafe-eval'`, and `img-src` has to allow `blob:`.

## Licence

MIT. `THIRD-PARTY-NOTICES.txt` has the licences of the software and fonts inside.
