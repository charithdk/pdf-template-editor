# Plan: a Word-like editor for PDF templates

Status on 28 December 2026: all six milestones are built, but nothing is published yet. [Before the first release](#before-the-first-release) lists what that still needs. The [README](README.md) says how to use what is there.

## What changed from the first version

- **Editing works like Word.** You type into one flowing document instead of placing boxes on a page.
- **Editing the original text of an existing PDF** moves from the last milestone to the third.
- **The demo app generates PDFs.** You fill in a form built from the template's inputs and download the result.
- **A Java library** generates PDFs from the same templates, and so do libraries for Python, .NET and Go.
- **Layout and PDF writing move into one shared engine** that every language runs. This is what keeps the libraries the same.

The package is called `pdf-template-editor` and uses the MIT licence.

## What we're building

| Part | What it does |
|---|---|
| Editor | A React component for writing templates the way you write in Word. It can also open and change existing PDFs. |
| JavaScript generator | Takes a template and some data and returns a PDF. It's in the same npm package, runs in the browser and in Node, and doesn't need React. |
| Java library | Does the same as the JavaScript generator, from the same template file. |
| Python, .NET and Go libraries | Do the same for these languages. |
| Demo app | A React app with one page for designing a template and one for generating PDFs from it. |

The editor exists only in JavaScript. What all languages share is generation: reading a template, checking the data, laying out the pages and writing the PDF.

"Supports the PDF standard" is taken to mean three things we can test:

1. Files we write are valid PDF 1.7 (ISO 32000-1), or PDF 2.0 (ISO 32000-2) on request, and can meet the archiving (PDF/A) and accessibility (PDF/UA) profiles.
2. When we open someone else's PDF, whatever isn't edited stays exactly as it was.
3. Templates can use native PDF features: links, bookmarks, fillable fields, metadata, attachments.

## One engine for every language

If each language had its own layout code, line and page breaks would slowly drift apart, and every feature would be built several times. So there is one engine. It's written in Rust and compiled to WebAssembly, a portable format. Browsers and Node run it directly. Java, Python, .NET and Go run it through an ordinary library.

```
  editor (React)  --saves-->  invoice.pdftemplate      data (JSON)
        |                              |                    |
        | same engine                  +---------+----------+
        | draws the pages                        |
        v                                        v
  +----------------------------------------------------------+
  |  shared engine: one WebAssembly file                     |
  |  fill in the data -> lay out the pages -> write the PDF  |
  +----------------------------------------------------------+
     run by   browser    Node    Java    Python    .NET    Go
```

- Each library is a thin wrapper. It loads the engine, passes in the template and the data, and returns the PDF.
- Anything that could come out differently per language is inside the engine: line and page breaks, fonts, the printing of numbers and dates, and error messages.
- The engine can't reach the network, files, the clock or random numbers. The date is passed in. So the same template and data always give the same file, byte for byte.
- The editor lays out its pages with this engine too, so the screen shows what the PDF will contain.
- Only the editor opens PDFs from other programs. The code for that is in a second WebAssembly file, the reader, which is loaded with the first such PDF. It rewrites their pages in a plain form, and that is what template files hold and the engine reads.

## What was tested

The risky parts were tried with throwaway code before writing this plan.

| Question | Result |
|---|---|
| Do all languages make the same PDF? | Yes. One build of the engine made byte-for-byte identical files in Node, Java, Python, Go and Ruby, for a 1-page and a 43-page invoice with Arabic and Hindi text. Chromium, Firefox and WebKit made the same 1-page file. |
| Is it fast enough? | Yes. One page takes about 5 ms in Node and 20 to 35 ms in Java. 43 pages take about 0.2 s in Node and 0.7 s in Java. The first PDF after Java starts takes 0.3 to 0.4 s. |
| Can it feel like Word? | Yes, in a small version. Typing, selecting, bold, undo, tables and text flowing over page breaks passed every check in Chromium, Firefox and WebKit. A key press typically takes 4 to 12 ms (up to 30 ms), and is no slower at 96 pages than at 3. |
| Does the screen match the PDF? | Yes. All 5,443 letters of a 3-page document sit in the same place, to within 0.001 pt. |
| Does it meet the standards? | Yes. The invoice passes PDF/A-3a and PDF/UA-1, and its PDF 2.0 version passes PDF/A-4f and PDF/UA-2, checked with veraPDF 1.28.2. This test had no fillable field; the first version's test had one and also passed. |
| Can a PDF's original text be edited? | Usually. In a set of 671 real PDFs, 203 were unlocked and had a paragraph of two or more lines in the first six pages. New words were inserted in 185 of them, and in all 185 nothing outside the edited paragraph changed on the page, checked in two different PDF renderers. |
| Can the rest of the page move down when text grows? | Usually. Of those 185 pages, 172 came out perfect, 10 had faults and 3 had no clean place to cut. |
| How big is the download? | The engine is 0.9 MB compressed (1.6 MB after M5). Opening an existing PDF loads about 2.2 MB more, only when needed (1.9 MB after M3). |

The 671 PDFs came from published Python packages, and many are small test files, so results on business documents may differ.

**Not tested yet:** phones and tablets, Chinese or Japanese input outside Chromium, and Adobe Acrobat.

## The editor

What you type goes into a hidden text field managed by ProseMirror, a widely used editing library. It handles selection, undo, the clipboard and input methods. The engine lays out the pages, and we draw the text, cursor and selection ourselves. The open-source [docx-editor](https://github.com/eigenpal/docx-editor) works the same way.

What "like Word" covers:

| Area | In 1.0 | Later |
|---|---|---|
| Text | Font, size, bold, italic, underline, strikethrough, colour, highlight, superscript, subscript, links | |
| Paragraphs | Styles such as Normal and Heading 1, alignment, spacing, indents, bulleted and numbered lists | Hyphenation, columns |
| Pages | Size, margins, page breaks, headers and footers with text at the left, in the middle and at the right, other ones on the first page and on even pages, page numbers | Portrait and landscape in one document, footnotes, table of contents |
| Tables | Column widths, merged cells, borders, shading, header row repeated on each page | |
| Objects | Images, shapes, text boxes, QR codes and barcodes, in the text or with text wrapping around them. Fields that people fill in or sign | Charts (SVG images of them work) |
| Editing | Undo, find and replace, keyboard shortcuts, pasting from Word and web pages | Opening .docx files, comments, tracked changes |

**Fonts.** The package comes with open fonts that have the same letter widths as Calibri, Arial, Times New Roman, Cambria and Courier New, so text pasted from Word takes up the same space. The host app can add its own TTF or OTF files. Only the letters used are put in the PDF, except in fillable fields, where people may type anything.

## Existing PDFs

Opening a PDF keeps its pages as they are, and you change them in place:

- Click a paragraph and type. It re-wraps in its own space, using the document's own letters where the PDF contains them and the closest open font where it doesn't.
- If it gets longer, everything below moves down and can continue on a new page. That page gets the same footer, and page numbers count on.
- Replace any text with a variable, or turn a table into one with repeating rows. The old text becomes the sample data. An amount such as “1,032.00” becomes a number that is printed the same way.
- Let a whole page repeat, for example for one invoice per customer.
- Add new text, images, shapes, codes and fields on top.
- PDFs don't say which lines belong together, so that is worked out from how the page looks. Where it's wrong, you join or split text blocks by hand.

This differs from Word's own PDF import, which converts the file into a new document that may not look the same. That could be added later as a separate command.

Scanned pages can't be edited because they are pictures, but you can write on top of them. Locked files need their password. Editing a digitally signed PDF breaks its signature, so the editor warns first.

Other limits:

- The columns of tables keep their widths, because the lines between them are drawings.
- Text that runs from right to left can move, but not be changed.
- Comments and form fields become a part of the page, with what is filled in. Bookmarks, attachments and tags get lost.
- PDFs with such pages can't claim to follow PDF/A or PDF/UA.

## Templates and inputs

Each template lists its inputs: name, type, whether it's required, and a sample value. The types are text, number, date, yes/no, image and list. A list holds rows of other inputs, such as invoice lines, and also other lists.

Inputs are used in three ways:

- **Variable.** A chip inside the text, such as `customer.name`, with a format for numbers, dates and money.
- **Repeat.** Table rows, a block of content or a whole page appear once per list item. Tables grow across pages.
- **Condition.** Something is shown only when, for example, `discount` is more than 0. It can depend on several inputs.

Templates contain no scripts, so a user's template can't run code on your server. Missing or wrong data stops generation with a list of what to fix, worded the same in every language.

A saved template is one file, for example `invoice.pdftemplate`. It holds the document, its inputs, images, fonts and any original PDF pages. Another language needs only that file and the data. A PDF can also carry its own template, so it can be reopened and edited. This is off by default, so customers don't receive your template.

## The demo app

- **Design.** Start from blank, from a sample (invoice, orders, letter, certificate, form, report with charts or manual) or from an existing PDF. Write the document, add inputs, and see the sample data in place.
- **Generate.** Fill in a form built from the template's inputs, with rows you can add for lists, or paste JSON. Choose standards, a password and what to attach. Preview the PDF and download it. Everything runs in the browser.
- **Use elsewhere.** Download the template file and the data, and copy the code that makes the same PDF in one of the five languages. If you like, compare the two files.

## The libraries

JavaScript:

```tsx
import { PdfTemplateEditor } from 'pdf-template-editor';
import 'pdf-template-editor/styles.css';

<PdfTemplateEditor template={template} onChange={setTemplate} />
```

```ts
import { loadTemplate } from 'pdf-template-editor/generate';

const template = await loadTemplate(file);
template.inputs;                       // what the template needs, for example to build a form
const pdf = await template.render(data, { standards: ['PDF/A-3a'] });
```

Java:

```java
PdfTemplate template = PdfTemplate.load(Path.of("invoice.pdftemplate"));
template.inputs();
byte[] pdf = template.render(data);    // data is a Map or a JSON string
```

Python:

```python
template = PdfTemplate.load("invoice.pdftemplate")
template.inputs
pdf = template.render(data)            # data is a dictionary or JSON
```

C#:

```csharp
var template = PdfTemplate.Load("invoice.pdftemplate");
var inputs = template.Inputs;
var pdf = template.Render(data);       // data is an object of any class, a dictionary or JSON
```

Go:

```go
template, err := pdftemplate.LoadFile("invoice.pdftemplate")
inputs := template.Inputs()
pdf, err := template.Render(data)      // data is a map, a struct or JSON
```

| Library | Needs | Runs the engine with |
|---|---|---|
| `pdf-template-editor` for JavaScript | A browser, or Node.js 20 or newer | What browsers and Node.js have built in |
| `io.github.charithdk:pdf-template` for Java | Java 11 or newer | Endive |
| `pdf-template-engine` for Python | Python 3.10 or newer | Wasmtime |
| `PdfTemplateEngine` for .NET | .NET 8 or newer | The package `WebAssembly` |
| `github.com/charithdk/pdf-template-editor/go/pdftemplate` for Go | Go 1.25 or newer | wazero |

What runs the engine is an ordinary dependency, so nothing has to be installed on the server by hand. The Java and .NET libraries have no native code. All of them can be used from several threads at once.

The Maven name starts with `io.github.charithdk`, because Maven Central [verifies that prefix automatically](https://central.sonatype.org/register/namespace/) when you sign up with your GitHub account.

How the libraries stay the same:

- All of them carry the same engine file and are released together under one version number.
- The repo holds a shared set of templates, data and expected results. Every library must produce exactly those files, and exactly those error messages for bad data, on Linux, Windows and macOS. Otherwise nothing is released.
- A new feature is built once, in the engine. A library changes only when its API does.

## Building blocks

| Job | Choice | Notes |
|---|---|---|
| Laying out text | [parley](https://github.com/linebender/parley) | Handles all scripts, cursor positions, and text wrapping around images |
| Reading and writing PDF files | [lopdf](https://github.com/J-F-Liu/lopdf) | We add tagging, PDF/A and PDF/UA ourselves |
| Reading existing PDFs | [hayro](https://github.com/LaurenzV/hayro) | Opens the files and reads their fonts and images. We take the pages apart ourselves |
| Showing existing pages | Our own drawing, as SVG | This was going to be pdf.js. But pdf.js draws a page as one picture, and here its parts have to move while you type. Now the screen and the new PDF are made from the same parts |
| Reading SVG images | [usvg](https://github.com/linebender/resvg) | A copy with [corrections of our own](engine/vendor/README.md), because small files made on purpose could stop the original or keep it busy forever |
| Number and date formats | Our own, written into the template | This was going to be ICU4X, which knows how each language writes numbers. But what it knows changes with its versions, and so would finished templates. Now the editor asks the browser and writes the whole format into the template, for example the mark between thousands and where the currency stands. The engine only has the names of months and days |
| Typing, selection, undo | ProseMirror | |
| Running the engine in Java | [Endive](https://bytecodealliance.org/articles/endive-and-the-next-chapter-of-webassembly-on-the-jvm) | Turns the engine into ordinary Java classes when the library is built |
| Running it in .NET | [WebAssembly for .NET](https://github.com/RyanLamansky/dotnet-webassembly) | Turns the engine into an ordinary .NET library when ours is built |
| Running it in Python | [Wasmtime](https://wasmtime.dev) | Turns the engine into code for the computer at the first start, and keeps that |
| Running it in Go | [wazero](https://wazero.io) | The same, but written in Go only |
| Building and testing | pnpm, TypeScript, tsdown, Cargo, Maven, Vitest, JUnit, pytest, xUnit, Playwright | |

All of them have licences that work with an MIT package.

Rejected:

- **Separate code for each language**, such as PDFBox for Java. The results would drift apart, and every feature would be built several times.
- **Typst**, a ready-made layout engine. It's 8.7 MB compressed against 1.6 MB, and a key press took 131 ms at 55 pages.
- **pdfme**, the closest existing template designer. It places boxes instead of flowing text, its PDF text drifts from the screen, it has no PDF/A support, and it's JavaScript only.
- **SuperDoc and MuPDF.** Their AGPL licence would bind everyone who uses the package.

## Repo layout

```
engine/                         Rust: fill in data, lay out, write PDF
engine/reader/                  Rust: open existing PDFs, only for the editor
engine/vendor/                  corrected copies of two libraries that read SVG images
packages/pdf-template-editor/   npm package: React editor and generator
java/                           Java library (Maven)
python/                         Python library
dotnet/                         .NET library
go/pdftemplate/                 Go library
apps/demo/                      React demo app
examples/                       a small program for each language: template + data -> PDF
parity/                         shared templates, data and expected results
tests/browser/                  the demo in Chromium, Firefox and WebKit
tests/consumers/                Vite and Next.js apps that install the packed package
tests/pdfs/                     PDFs from other programs, which the tests open
tests/collection/               opens and changes hundreds of real PDFs, which it downloads
```

## PDF feature coverage

| Area | In 1.0 | Later | Not planned |
|---|---|---|---|
| Text | Embedded fonts, kerning, ligatures, right-to-left and complex scripts | Vertical text | |
| Graphics | Shapes, PNG, JPEG, SVG, transparency | Gradients and blend modes in shapes | |
| Colour | RGB, grey | CMYK, spot colours, PDF/X for print shops | |
| Interactive | Links, bookmarks, text, checkbox, radio and dropdown fields, signature boxes | Digital signing | XFA forms, scripts, video, 3D |
| Structure | Tags, reading order, alt text, metadata, attachments | Metadata for electronic invoices (Factur-X), a language for single words | |
| Security | Opening and saving with a password (PDF/A forbids passwords) | Redaction | |
| Existing PDFs | Editing original text, moving content down, adding on top | Converting to a flowing document | Text in scanned pages |

## Milestones

Each one ends with something you can try. Times are for Claude doing the work, not counting your review. Most estimates were too low: M3 took twelve times as long as estimated, and M5 two and a half times. Only M6 was quicker than expected.

### M1. One template, two languages (took 2½ hours)

The engine with text, tables, headers, footers and page breaks. Typing on the page. The Design and Generate pages of the demo in simple form. The Java library. CI.

Done when:
- in the demo you can write an invoice, add a customer name and a repeating row, fill in the form and download the PDF
- the Java example makes exactly the same PDF from the exported template
- CI checks that, plus all four standards profiles, typing in three browser engines, and installing the package in Vite and Next.js

**Built on 23 December 2026.** All three points hold. A one-page invoice takes about 3 ms in Node and 22 ms in Java. One with 1,000 rows on 48 pages takes 0.2 s in Node and 1 to 1.4 s in Java. A key press takes 15 to 18 ms in a document of 53 pages.

### M2. Editing like Word (took 5½ hours)

Everything in the "In 1.0" column of the editor table, with a toolbar, styles, zoom, and saving and loading. The fonts that M1 left out (it has only the one that matches Calibri), a menu to choose them, and OTF files.

Done when a two-page letter and an invoice can be built from blank in Chromium, Firefox and WebKit, saved, and reopened unchanged, and typing in a 100-page document stays under 50 ms per key press. The typing checks also run in Safari itself.

**Built on 23 December 2026.** All of it holds. QR codes and barcodes are built too, which were planned for M4. In a document of 100 pages with lists, tables, images and shapes, a key press takes 11 to 26 ms in the three engines, depending on the machine, and 9 to 23 ms in Safari itself. Right after a jump to pages that weren't on the screen yet, the first two can take 0.1 to 0.2 s in WebKit on a machine without graphics hardware, because it's still drawing those pages. A one-page invoice now takes about 4 ms in Node and 31 ms in Java, and one with 1,000 rows 0.2 s and 1.5 to 1.8 s.

### M3. Existing PDFs (took 17½ hours)

Open a PDF, edit its paragraphs in place, move content down, add variables, turn a table into a repeating one, and add new content on top. Reopen a PDF that carries its own template. (M1 can attach the template, but people have to save it from the PDF themselves.)

Done when:
- edits across the PDF test collection change nothing outside the edited text
- a real invoice PDF becomes a template whose table grows on to a second page, and JavaScript and Java generate the same file from it

**Built on 24 December 2026.** Both points hold.

- **Collection.** It has 743 PDFs from 24 published packages. 714 can be opened. The others are locked, damaged on purpose, larger than 5 metres, or no PDFs at all. The test changes up to five paragraphs on each of the first three pages. On 945 pages, everything outside the changed lines still looked the same, except in 10 files that Chrome's PDF engine shows in its own way, for example with icons for comments.
- **Invoice.** With 25 rows it fills two pages, and JavaScript and Java write the same file.
- **Speed.** Opening a PDF loads 1.9 MB more, once. In a PDF with 100 pages, a key press takes 12 to 34 ms in the three engines and in Safari itself, depending on the machine, and 9 of 10 take 43 ms or less.

This took almost twelve times as long as estimated. Pages of PDFs needed more tools in the editor than planned, and real PDFs are built in many ways that only the collection and random changes brought up.

### M4. Full templates and first release (took 5½ hours)

Number, date and money formats, conditions, repeating sections, image inputs, data checks with clear messages, and documentation. An amount in an existing PDF, such as “1,032.00”, becomes a number with that format. (QR codes and barcodes were listed here too, but are part of M2 now.)

Done when a 1,000-row invoice and the whole shared set come out identical in the browser, Node and Java. First public 0.x release on npm and Maven Central, which needs your accounts.

**Built on 25 December 2026, but not published yet.**

- **Same results.** The shared set has 56 cases now, two of them with 1,000 rows. Chromium, Firefox, WebKit, Node and Java make the same files and the same messages from all of them.
- **Filled templates.** The engine also fills 800 random templates with random data. Each PDF has to be the same as that of a document in which somebody wrote everything out.
- **Speed.** A one-page invoice takes about 3 ms in Node and 21 ms in Java, and one with 1,000 rows 0.16 s and 0.9 to 1.7 s. In a document or a PDF with 100 pages, a key press takes 8 to 33 ms in the three engines, depending on the machine.
- **Release.** A workflow checks, builds, signs and publishes both packages. [Releasing](docs/releasing.md) says what only you can do for the first version: create the two accounts, publish it on npm by hand, and store the key that signs the Java library.

### M5. Standards, forms and 1.0 (took 18 hours)

PDF/A and PDF/UA options, fillable fields, signature boxes, bookmarks, passwords, alt text, reading order, and a checks panel that lists problems before export. Correct copy and search for Arabic. Simple SVG images. Keyboard and screen reader use of the editor.

Done when every demo template passes all four profiles and the checks panel catches the faults in a set of deliberately broken templates. Release 1.0.

**Built on 28 December 2026, but not published yet.** Both points hold. Only "Invoice (PDF)" can't follow the standards, because it has a page from another program.

- **Same results.** The shared set has 93 cases now, 35 of them with one or two standards. veraPDF passes all of these, and Poppler opens every PDF without a warning.
- **Checks.** Two templates have 22 faults of 12 kinds, made on purpose. The tab lists them, leads to each place and helps to repair it. For 300 random templates, the list of standards is exactly what their PDFs can meet.
- **Forms.** People can fill them in with Chrome and Firefox. Nobody has tried Acrobat and Preview yet.
- **Arabic and other scripts.** In plain Arabic and Hebrew text, a search finds all words in Chrome and Firefox and 95% in Poppler. Before, it was 62 to 73%. Words in Hindi, Bengali, Tamil, Sinhala, Thai and Urdu are found in all of them. Safari, Preview, older versions of Firefox, and PDFBox, which many Java programs use, copy text with vowel signs and other marks as it was written, too. Two limits are left. Most programs turn brackets around in text from right to left. Those from Apple even do that with their own PDFs. And Firefox leaves out most of the invisible signs that keep two letters from being joined, which are common in Persian.
- **SVG images.** 3,435 images from published packages look right in PDFs, both in Chrome's PDF engine and in MuPDF. Small files made on purpose take at most about 1.5 seconds and can't stop the engine.
- **Keyboard and screen readers.** Everything works without a mouse. It was tried with the screen reader Orca on Linux, but not with NVDA, JAWS or VoiceOver.
- **Speed.** A one-page invoice takes about 3 ms in Node and 23 ms in Java, and one with 1,000 rows 0.2 s and 0.9 to 1.5 s. In a document or a PDF with 100 pages, a key press takes 13 to 25 ms in Chromium.
- **Safari.** Typing and copying text work there, too. In a document or a PDF with 100 pages, nine of ten keys take at most 18 to 31 ms. On a slow Mac with an Intel processor, it's up to 71 ms.

The keyboard and screen readers, and files made on purpose to stop the engine, needed much more work than planned.

### M6. More languages (took 2½ hours)

Python, .NET and Go, each with a package, documentation and an example.

Done when each one passes the same shared tests as Java.

**Built on 28 December 2026, but not published yet.** All three do.

- **Same results.** The shared set has 95 cases now. Every library makes the same files and the same messages from all of them. That was tried with Python 3.10 to 3.15, .NET 8, 10 and 11, Go 1.25 and 1.27, Java 11, 17, 21 and 25, and Node.js 20, 22, 24 and 26.
- **Speed.** This is the same invoice on the same computer, with 25 rows on 2 pages and with 1,000 rows on 48 pages. The first PDF includes loading the engine and the template.

  | | First PDF | 25 rows | 1,000 rows |
  |---|---|---|---|
  | JavaScript (Node.js) | 0.2 s | 6 ms | 0.2 s |
  | Python | 0.1 s | 7 ms | 0.2 s |
  | Go | 0.2 s | 10 ms | 0.3 s |
  | .NET | 1 s | 12 ms | 0.3 s |
  | Java | 0.9 s | 32 to 41 ms | 0.9 to 1.1 s |

  In Python and Go, the very first start on a computer takes one to two seconds more. A setting of Java makes about 1.5 times as many PDFs, which its [README](java/README.md#good-to-know) explains.
- **Many threads.** Every library has at most one engine for each processor. Java used to start one for each thread, and each of them needs 4 to 40 MB of memory, so that was a lot on a busy server.
- **Documentation.** The tests run the code that the READMEs and the page "Use elsewhere" show, in every language.
- **Release.** The workflow now also publishes on PyPI and NuGet, and adds the tag that Go needs. [Releasing](docs/releasing.md) says which accounts that takes.
- **Other computers.** On GitHub, every library makes the same PDFs on Linux with an Intel and with an ARM processor, on Windows, and on a Mac with an ARM processor.
- **A trial of the release.** The workflow makes the packages for all languages on GitHub. Only the steps that publish them have never run.

### After M6: headers and footers as in Word

**Added on 30 December 2026.** Before, a double-click at the top or bottom of a page led there, but not much else helped with them.

- **Tools.** "Header", "Footer" and "Page numbers" are above the pages. There is one more row of tools while somebody edits a header or footer.
- **Three places on a line.** Text can be on the left, in the middle and on the right, without a table. Tabs lead there, which is new in version 6 of the template format. Templates of older versions look as before.
- **Page numbers.** A window shows how they can look and where they can be. They can also be letters or Roman numerals, and start at any number.
- **Different pages.** The first page and the even pages can each have a header and footer of their own. If the sample data fills too few pages for one of them, there is an empty page as long as somebody edits it.
- **A place to write.** There is always a line for the cursor, also below a logo that is alone in a header. If nobody writes there, it isn't saved and takes no room.
- **Same results.** The shared set has 99 cases now.

## Testing

- **Same PDF everywhere.** The shared set runs in every library on Linux, Windows and macOS, and on Linux also with an ARM processor. With an Intel processor, it runs there with the oldest and the newest versions of each language that the library supports, and most of those between them. macOS has a workflow of its own, for the main branch and on request, because GitHub often has no free Mac.
- **Documentation.** The code in the READMEs of the libraries and on the demo's page "Use elsewhere" runs, too, and has to make the right PDF.
- **Screen matches PDF.** Letter positions are compared as numbers. Sample pages are also compared as pictures, as they are and after random changes.
- **Filled templates.** Random templates are filled with random data and compared with documents that have all of it written out.
- **Standards.** veraPDF runs on every sample. Poppler warnings also fail the build, because veraPDF once passed a file with a damaged colour profile that only Poppler noticed.
- **Existing PDFs.** The collection is opened, edited, saved and compared. It's downloaded by a script, not stored in the repo, because the files have different owners.
- **Editor.** Playwright runs in Chromium, Firefox and WebKit. The typing checks also run in Safari itself, together with the other tests on macOS.
- **Keyboard and screen readers.** Automatic checks look at every state of the editor (WCAG 2.2 AA), and tests listen to what a screen reader would hear.
- **By hand, before each release.** Someone needs to open the samples in Adobe Acrobat, which can't be automated here. The form is the most important one, because every program shows fields in its own way.

## Risks and limits

1. **Drawing our own pages is the biggest part of the work.** Everything a browser text field normally gives for free has to be rebuilt. Spell-check underlines won't show, for example, and touch editing isn't planned for 1.0.
2. **Java is slower than the other languages**, by about seven times for a one-page file compared with Node.js. That's fine for making PDFs on request. If you need large batches, an optional native version could be added and give the same bytes.
3. **Finding paragraphs in an existing PDF is educated guessing.** In the experiment it matched the file's own structure for 87% of neighbouring lines, on the files it was tuned on. Where it's wrong, you can join or split text blocks by hand.
4. **PDFs often lack letters.** In 66 of the 185 edited files, at least one of the two new words needed a substitute font.
5. **Template files hold complete fonts**, because the data can contain any letter. That can add a few MB, and some commercial fonts may not allow it. As an alternative, fonts can be supplied separately to each library. The template records which ones it needs, so a wrong font is an error and not a surprise.
6. **Some libraries are young**, mainly parley, hayro and Endive, and the package `WebAssembly` for .NET has only one author. Versions are pinned, except for Wasmtime, which has a new one every month. Each library sits behind one module so it can be replaced.
7. **Passing a validator isn't the same as being accessible.** Software can't judge whether alt text is useful. The checks panel says so, and lists what somebody has to look at.
8. **Imported PDFs limit conformance.** Their pages have no tags, and often break the rules for PDF/A. So a PDF with such pages can't claim to follow PDF/A or PDF/UA. The demo says so, and the engine refuses.
9. **The copies of libraries have to be kept up to date by hand.** That's the price for the corrections in `engine/vendor`. If the originals get them too, the copies can go.

## Before the first release

1. **Fill in the sample "Membership form" in Adobe Acrobat and Preview.** Nobody has done that yet.
2. **Make accounts** for npm, Maven Central, PyPI and NuGet. [Releasing](docs/releasing.md) has all steps.

## Appendix: notes for whoever builds this

Engine:

- Keep the WebAssembly file free of imports. Some crates pull in `getrandom`; use its custom backend and make it return an error.
- Read numbers in the data as decimal text, never as floating point. `serde_json`'s `arbitrary_precision` breaks internally tagged enums, so write that deserializer by hand.
- Compress at level 6. lopdf's default is level 9, which was most of the time spent in Java and saved almost nothing.
- Read images row by row. A PNG file of 100 kB can have 100 million pixels, and WebAssembly never gives memory back.
- Give a budget to everything that reads files of strangers, and pay all work from it before it's done. A limit for each kind of part isn't enough. In SVG images, parts can use other parts, so a few lines can ask for a trillion shapes.
- Take control characters out of everything that ends up in a PDF. One U+FFFE in the title makes the metadata unreadable, and then the PDF meets no standard.
- For Java, build with `opt-level = "s"`. The JVM won't optimise very large methods. Give Endive a `ByteArrayMemory`.
- One engine can only do one thing at a time. So each library has a pool of them for all templates, with at most one for each processor. More would only need memory. An engine that failed can't be used again and is thrown away, but a mistake in the data isn't a failure.
- Take the engine that has the template open already, because opening a template takes longer than making a small PDF.
- `subsetter` renumbers the letters in a font, so write the new numbers into the page.
- Make the document ID from a hash of the content.

Editor:

- Draw one SVG group per line, reuse it while the line is unchanged, and draw only the visible pages. Whatever a key press touches can be painted again, even if it gets the same value as before. A browser test checks that a letter changes only its own line.
- Count paragraphs and objects once for each part of the document, and keep the numbers while that part stays the same. Looking up places by walking through the document from its start makes typing slower with every page.
- At a wrapped line, remember which side of the break the cursor is on. Otherwise End jumps to the next line.
- Keep the hidden cursor exactly under the drawn one, so input-method windows open in the right place.
- ProseMirror needs `white-space: pre-wrap`, or typed spaces turn into non-breaking ones.
- Handle clicks beside the page too, and keep every selection within the text or one header. Otherwise a click with Shift, or the browser's own "Select all", reaches from one into the other.
- Give the focus back before a small window (`popover`) closes. If the browser does it, the cursor is at the start of the text for a moment, and the next letter can land there.
- Read pasted HTML before ProseMirror does. Word writes lists as ordinary paragraphs, and spreadsheets put the look of cells into a style sheet.
- Try random clicks and keys on every sample now and then, and compare the result with its PDF: `pnpm --filter browser-tests test:random`. That found mistakes that no planned test had.
- Try the real browsers too. Safari sends a letter for Escape. Firefox sends an emoji as two halves of a letter. WebKit loses the focus if React's `autoFocus` is in a window that isn't open yet. With small changes, the code in `tests/browser/safari.ts` that controls Safari can do the same with Firefox (geckodriver) and with WebKitGTK on Linux.
- After each change, the editor puts right what a template can't have, such as a field of a list where nothing repeats for it any more. That has to be done before a change becomes part of the history. The history doesn't know about anything that is put right after an "Undo", and the next "Undo" then fails. So every header and footer has a line for the cursor from the start, as in Word. When such lines came and went, "Undo" failed in a third of the random runs that mostly used headers.
- When the hidden text field gets the focus, put the browser's cursor back at once. Browsers may have forgotten it. If the document starts with a picture, Chromium even puts it nowhere, and typing does nothing. But if the editor itself asks for the focus, put the cursor back afterwards. WebKit scrolls to a cursor that is there before, and then a click counts for another place on the page.
- Commands are tried out before they are done, to see whether their buttons can be used. So nothing may be remembered about a document that was only tried.
- Ask the browser for the parts of a number or date (`formatToParts`), and don't compare them with the finished text (`format`). In times like 9:05 PM, that one has an ordinary space where the parts have a narrow one.
- Keep small windows steady while somebody uses them. If a field commits its value and the window changes, the button that somebody is pressing moves away, and the click is lost.
- Expect texts that were cut off in the middle of an emoji. JavaScript and Java accept them, but Rust refuses such JSON, so the engine mends it first.
- Make each page a layer of its own (`will-change: transform`), and give it no soft shadow. Otherwise WebKit paints all pages again whenever the document gets longer, and the shadow with every letter, which took longer than everything else.
- Never count children in the style sheet (`:nth-child`, `:last-child`, `:empty` and others). The hidden text field has all paragraphs of the document, and WebKit then looks at each of them again after every new line. A test keeps such rules out.
- Let browsers leave out what is far from the cursor in the hidden text field (`content-visibility: auto`). Otherwise typing gets slow in PDFs with many pages.
- Keep drawn pages when the zoom changes, and release the address of a picture only a second after its page is gone. Otherwise scanned pages flash white, or their picture can't be loaded.
- Close the undo history before and after each command. ProseMirror joins everything that happens at one place within half a second, and one "Undo" then takes back several commands.
- Give the hidden text field the line breaks of the page, as real `<br>` elements in the paragraph with the cursor. Screen readers otherwise read other lines than the ones that are drawn.
- Say what a command has done in one live region that is always there. Clear all of its messages at once. If one goes while another one comes, Chromium has everything read again.
- When a button disappears as soon as it's pressed, move the focus to what takes its place. Browsers drop it otherwise, and people without a mouse have to start again at the top.
- Try each shortcut in the real browsers. They keep some keys for themselves, and on Windows, Ctrl+Alt is also AltGr, which types a character on many keyboards.
- Look at the editor in a contrast theme (`forced-colors`). Browsers then replace most colours, but the pages have to keep theirs.

Existing PDFs:

- A page's content is one long program, in which a colour or a position counts for everything after it. So the reader runs that program and writes it again, in pieces that work on their own and have numbers.
- The template says which pieces belong to which line of text, table row or shape. If a line hasn't changed, its pieces are used. If it has, it's written anew.
- Pages that nobody changed are used as a whole, so mistakes in taking them apart can't do any harm there. Pages with far too much on them always stay whole.
- Look for table lines and rows before looking for paragraphs. Otherwise a table column is read as one paragraph.
- Stretch vertical lines and areas that stand beside something that grows, so that they stay joined.
- Use the document's own font only for words that it can show completely. A single letter from another font stands out.
- Use a fresh instance of the reader for each opened file, because WebAssembly never gives memory back.
- Limit how many steps one page may take, and how large images may be. Some files are damaged, and some have millions of lines.
- To compare pages with PDFium, turn on its drawing of form fields. Otherwise they are missing there.
- After changes, run `pnpm collection`, and try random changes: `pnpm --filter browser-tests test:random` also opens PDFs.

Standards and packaging:

- Write text by glyph ID (`Identity-H`). Everything that belongs to one letter, such as its marks, gets one look in the embedded font. Every character has to stand for some text, because programs make stray spaces out of those that stand for nothing.
- The marks of a letter still need a character of their own, which draws nothing and is almost without a width. Until October 2026, Firefox gave no width to a character that stood for a mark, even together with a letter. And in text from right to left, some programs turn around what one character stands for, and others don't. All marks of a letter share one character, because Safari only reads one of them if there are several in the same place.
- In text from right to left, marks stand to the left of their letter, right after the letter before. Firefox takes them for a part of whatever comes before them in the file. So at the end of a line, a sign that nobody can see (U+061C) and a space go first. Chrome needs that sign between marks and a full stop or a digit, too.
- Invisible signs that keep two letters from being joined are characters of their own as well, for the programs that don't turn around what one character stands for. Firefox leaves them out then. But two equal letters with such a sign between them are one character. They read the same from both sides, and PDFBox leaves out a letter if the same one is almost in the same place.
- Letters of a word from right to left must not have gaps between them, measured by the widths in the font. Programs take those for spaces. Letters that stand closer or farther than usual get a character with that width.
- PDF programs expect the letters in the order in which they stand on the line, and turn those from right to left around. Screen readers get the text of such lines from `ActualText`. It needs a tag of its own around the one with the letters, because MuPDF turns it around otherwise.
- PDF 2.0 needs its own namespace on structure elements, and PDF/A-4 forbids the `Info` dictionary. PDF/UA-2 needs a label or `Contents` text on every form field.
- Every program reads fields in its own way. Firefox takes the label (`TU`) only from each place where a field is, not from the field that all of them share. Acrobat hides fields from screen readers if their tag has an `Alt`. Chrome only knows borders whose width is a whole number.
- The font for typing into fields can have at most 256 characters. The language of the document decides which letters it has.
- Refuse letters in passwords that would have to be prepared first (SASLprep). Programs do that in different ways, and then nobody can open the PDF.
- Colours in the template format are text such as `#1F3A5F`, which always means sRGB. CMYK can get a notation of its own later without a format change.
- Put the WebAssembly inside a JavaScript file that is loaded on demand. In the first round, a `new URL(..., import.meta.url)` left in the package broke Next.js.
- Sites with a strict content security policy must allow `wasm-unsafe-eval` for scripts, and `blob:` for images.
- Ship the licence notices of everything that is bundled.
