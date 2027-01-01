# PDF template editor

Write PDF templates the way you write in Word, then fill them in with data, in JavaScript, Java, Python, .NET or Go. Every library makes exactly the same PDF, because they all run the same engine.

**[Open the demo](https://charithdk.github.io/pdf-template-editor/)** to try the editor in your browser. You don't need to install anything.

![The editor with a sample invoice. Values that come from the data are highlighted, and a panel lists all inputs.](docs/editor.png)

Templates can have:

- text with fonts, colours, links, lists and styles of your own
- tables with merged cells, borders and shading
- PNG, JPEG and SVG images, shapes, text boxes, QR codes and barcodes, with text around them if you like
- fields that people fill in, tick, choose from or sign
- pages of any size, with headers, footers and page numbers, also other ones on the first page and on even pages
- pages of existing PDFs

What changes from one PDF to the next comes from the data:

- texts, numbers, amounts of money, dates, answers to yes or no, and images, printed the way you choose
- rows, sections and whole pages that repeat for each entry of a list, also for lists inside lists
- parts that are only there under a condition, such as a discount

![A sample certificate in the editor, with a frame, a logo and a QR code. The QR code is selected, and the toolbar shows what can be changed.](docs/certificate.png)

You can paste from Word, Excel, Google Docs, LibreOffice and web pages. The editor works without a mouse and with screen readers.

The PDFs can have bookmarks, attached files and a password. They can meet the standards for archives and accessibility (PDF/A-3a, PDF/A-4, PDF/A-4f, PDF/UA-1 and PDF/UA-2), unless they contain pages of existing PDFs. The editor lists what stands in the way of that and helps to repair it.

- [Writing templates](docs/writing-templates.md) is a guide for the people who use the editor.
- [Template format](docs/template-format.md) describes the JSON of a template, for programs that make templates.

## Existing PDFs

You can also open a PDF that another program has made, and turn it into a template. Click into its text and type, make inputs from what should change, and let a table repeat its rows. If something gets longer, everything below it moves down, and on to further pages. What nobody touches stays exactly as it was.

![An invoice from another program in the editor. Its number, the customer and the rows of its table are inputs now.](docs/existing-pdf.png)

The README of the npm package says [what is possible and what isn't](packages/pdf-template-editor/README.md#existing-pdfs).

## Try the demo

**[Open the demo](https://charithdk.github.io/pdf-template-editor/)**. It runs completely in your browser, so your files and data stay on your computer.

- **Design** is the editor. "Open file" takes template files and PDFs. "Samples" has an invoice, a customer's orders, a letter, a certificate, a form to fill in, a report with charts, a manual, and a PDF from another program.
- **Generate** has a form for the inputs and shows the finished PDF. There you can also choose standards, a password, and what to attach.
- **Use elsewhere** has the template file, the data and the code to make the same PDF in another program.

To run it on your own computer, you need [Node.js](https://nodejs.org) 22.18 or newer, [pnpm](https://pnpm.io/installation) and [Rust](https://rustup.rs).

```sh
pnpm install
pnpm build:engine    # takes a minute or two the first time
pnpm dev             # shows the address to open
```

## Use it in your language

| Language | Library | What it needs |
|---|---|---|
| JavaScript | [`pdf-template-editor`](packages/pdf-template-editor/README.md), the React editor and a generator | A browser, or Node.js 20 or newer |
| Java | [`io.github.charithdk:pdf-template`](java/README.md) | Java 11 or newer |
| Python | [`pdf-template-engine`](python/README.md) | Python 3.10 or newer |
| .NET | [`PdfTemplateEngine`](dotnet/README.md) | .NET 8 or newer |
| Go | [`github.com/charithdk/pdf-template-editor/go/pdftemplate`](go/pdftemplate/README.md) | Go 1.25 or newer |

All of them take the same template files, data and options, and find the same mistakes. [`examples`](examples) has a small program in each language that makes a PDF from a template file and a JSON file.

None of them is published yet. Until then, run `pnpm install` and `pnpm build:engine` as above, and build them yourself:

- **JavaScript.** Run `pnpm build` and `pnpm --filter pdf-template-editor pack`. In your project, install the file that this makes: `npm install <path to pdf-template-editor-1.0.0.tgz>`.
- **Java.** Run `mvn install -DskipTests` in `java/`. Then add the dependency that the README shows.
- **Python.** Run `pip install <path to python/>`.
- **.NET.** Run `dotnet pack` in `dotnet/src/` and `dotnet nuget add source <path to dotnet/src/bin/Release>`. In your project, run `dotnet add package PdfTemplateEngine`.
- **Go.** In your project, run this, and use the package as its README shows:

  ```sh
  go mod edit -require github.com/charithdk/pdf-template-editor/go/pdftemplate@v1.0.0 \
    -replace github.com/charithdk/pdf-template-editor/go/pdftemplate=<path to go/pdftemplate/>
  go mod tidy
  ```

## Work on it

| Command | What it does |
|---|---|
| `pnpm build:engine` | Compiles the engine for all libraries. Run it after changes in `engine/`. |
| `pnpm build` | Builds the npm package around the engine. |
| `cargo test` in `engine/` | Tests the engine. |
| `pnpm check` and `pnpm test` | Check the types and test the npm package. |
| `pnpm parity` | Makes every PDF in `parity/cases.json` and compares it with `parity/expected.json`. |
| `mvn install` in `java/`,<br>`python -m pytest` in `python/`,<br>`dotnet test` in `dotnet/`,<br>`go test ./...` in `go/pdftemplate/` | Tests a library, which has to make the same PDFs. Needs the files from `pnpm parity`. For Python, run `pip install --group dev --editable .` once before. |
| `pnpm standards` | Checks the PDFs from `pnpm parity` with veraPDF and Poppler. Needs Java and `pdftoppm`. |
| `pnpm --filter browser-tests test` | Tests the demo in Chromium, Firefox and WebKit, and measures typing in a document with 100 pages. Needs `pnpm parity` and `pnpm --filter demo build`. |
| `pnpm --filter browser-tests test:random` | Does random things to the samples in Chromium, takes them back, and opens the results again, which have to look the same, also as a PDF. If a run fails, `SEED=<its number>` in front repeats it. |
| `pnpm --filter browser-tests test:safari` | On a Mac, runs the typing tests in Safari itself. It has to allow that once: `sudo safaridriver --enable`. |
| `pnpm --filter consumer-tests test` | Installs the packed npm package in a Vite app and a Next.js app and tries it there. |
| `pnpm collection` | Downloads about 740 PDFs that published packages use for their own tests, 81 MB in all. Then it opens and edits them, and checks that nothing else on their pages changes. |

The tests in browsers use those of Playwright. To download them once, run `pnpm --filter browser-tests exec playwright install`.

Commit messages and the titles of pull requests follow [Conventional Commits](https://www.conventionalcommits.org), such as `feat: add page numbers` or `fix(java): close the template file`. `pnpm install` adds a Git hook that refuses other messages, and the workflow "Commits" checks them again for every pull request. The rules are in `commitlint.config.js`.

For every pull request and every push to `main`, CI runs all of this on Linux, apart from the random runs and Safari. It also tests every library on Windows and with an ARM processor.

The workflow "Coverage" comments on pull requests with how much the tests cover in each language. That is only for information. Pull requests from forks get no comment, but the summary of the workflow run shows the same.

The workflow "CodeQL" looks for security problems in the same cases, and once a week. In a copy of this repository, GitHub's own default setup for CodeQL has to be off for that.

The workflow "Mac" does that on a Mac, together with the tests in Safari, for every push to `main` and when you start it. GitHub often has no free Mac, and then it fails after a quarter of an hour. "Re-run failed jobs" tries it again.

When CI has passed on `main`, the workflow "Demo" puts the demo online, on GitHub Pages. In a copy of this repository, that has to be switched on first: in its settings, under "Pages", choose "GitHub Actions" as the source.

[Releasing](docs/releasing.md) says how to publish a version.

If a change is supposed to change PDFs, look at the new files in `parity/out/` and accept them with `pnpm parity --update`.

```
engine/                         Rust: checks the data, lays out the pages, writes the PDF
engine/reader/                  Rust: reads existing PDFs, only for the editor
engine/vendor/                  two libraries that read SVG images, with corrections of our own
packages/pdf-template-editor/   npm package: React editor and generator
java/                           Java library
python/                         Python library
dotnet/                         .NET library
go/pdftemplate/                 Go library
apps/demo/                      demo app
examples/                       a small program for each language
parity/                         templates, data and expected results that all libraries share
tests/browser/                  tests of the demo in three browser engines
tests/consumers/                apps that install the npm package
tests/collection/               opens and edits PDFs from published packages
tests/pdfs/                     existing PDFs of our own that the other tests open
```

## Licence

[MIT](LICENSE). The licences of the software and fonts inside the packages are in the `THIRD-PARTY-NOTICES.txt` that comes with each of them. In this repository, the fonts, the names of months and days, and the libraries in `engine/vendor` have their own licences next to them.
