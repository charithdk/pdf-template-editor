# Contributing

Thank you for helping. Reports of mistakes, ideas, documentation and code are all welcome.

- **Something is wrong, or missing?** [Open an issue](https://github.com/charithdk/pdf-template-editor/issues/new/choose).
- **Is it a security problem?** Don't open an issue. [The security policy](SECURITY.md) says how to report it in private.
- **Do you want to change more than a detail?** Please open an issue first. A change to the template format or to the look of PDFs affects the libraries for all languages, so it's better to agree on it before you write it.

## Set it up

You need [Node.js](https://nodejs.org) 22.18 or newer, [pnpm](https://pnpm.io/installation) and [Rust](https://rustup.rs), also if you only work on one of the libraries: they all run the same engine, which isn't in Git. `rustup` installs the right version of Rust by itself.

```sh
pnpm install
pnpm build:engine    # takes a few minutes the first time
pnpm build
pnpm parity          # makes the files that the tests of the libraries need
```

Run them in this order. Without `pnpm build`, the commands `pnpm check`, `pnpm test` and `pnpm parity` fail, because they can't find the files that it makes. After a change in `engine/`, run the last three again.

`pnpm dev` shows the address of the demo.

To work on a library, you also need its language:

| Language | What its tests need |
|---|---|
| Java | A JDK, version 11 or newer, and Maven |
| Python | Python 3.10 or newer |
| .NET | The SDK of .NET 10 or newer, and the runtime of .NET 8 |
| Go | Go 1.25 or newer |

## What is where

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

[PLAN.md](PLAN.md) explains why things are built the way they are. Its [appendix](PLAN.md#appendix-notes-for-whoever-builds-this) has what we learned about browsers, fonts and PDF programs. Read the part about what you change. [Template format](docs/template-format.md) describes the files that the editor writes and the engine reads.

## Test a change

You don't have to run everything. CI does that for every pull request. These find most mistakes:

| What you change | What to run |
|---|---|
| `engine/` | In `engine/`: `cargo fmt`, `cargo clippy --workspace --all-targets` and `cargo test --workspace`. Then `pnpm build:engine`, `pnpm build` and `pnpm parity` |
| `engine/reader/` | The same, and `pnpm collection` |
| `packages/pdf-template-editor/` | `pnpm build`, `pnpm check`, `pnpm test`, and the tests in browsers |
| `apps/demo/` | `pnpm check`, and the tests in browsers |
| `java/` | `mvn install` there |
| `python/` | `ruff format .`, `ruff check .`, `mypy` and `python -m pytest` there |
| `dotnet/` | `dotnet format` and `dotnet test` there |
| `go/pdftemplate/` | `gofmt -w .`, `go vet ./...` and `go test ./...` there |
| How PDFs are written | Also `pnpm standards` |

Please add a test for what you change. A mistake that you correct should have one that fails without your correction.

### All commands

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

### When PDFs change

`parity/expected.json` has a checksum of every PDF in the shared set, and all libraries have to make exactly these files. So `pnpm parity` fails as soon as one byte is different.

- **You didn't want to change PDFs.** Then it's a mistake. Don't update the file.
- **You did.** Look at the new files in `parity/out/`, accept them with `pnpm parity --update`, and say in the pull request what is different and why.

If you add something that templates can have, add a case for it to `parity/cases.json`.

## Open a pull request

1. Make a branch, in your own fork if you can't write to this repository.
2. Keep it to one thing. Two small pull requests are easier to review than a large one.
3. Write commit messages and the title of the pull request as [Conventional Commits](https://www.conventionalcommits.org), such as `feat: add page numbers` or `fix(java): close the template file`. `pnpm install` adds a Git hook that refuses other messages, and the workflow "Commits" checks them again. The rules are in `commitlint.config.js`.
4. Change the documentation, too, if people who use the editor or a library notice the difference.

A pull request can be merged when the required checks have passed, somebody else has approved it, and all conversations are resolved. Changes to what runs during a release also need the approval of an owner from [CODEOWNERS](.github/CODEOWNERS).

What you contribute is published under the [MIT licence](LICENSE). Only add code, fonts, images or PDFs of others if their licence allows that, and say where they come from.

## The workflows

- **CI** runs for every pull request and every push to `main`. It has all tests above on Linux, apart from the random runs and Safari, and tests every library on Windows and with an ARM processor.
- **Commits** checks the messages of commits and the titles of pull requests.
- **Coverage** comments on pull requests with how much the tests cover in each language. That is only for information. Pull requests from forks get no comment, but the summary of the workflow run shows the same.
- **CodeQL** looks for security problems in every pull request, after every push to `main`, and once a week. In a copy of this repository, GitHub's own default setup for CodeQL has to be off for that.
- **Mac** tests every library on a Mac, and the editor in Safari, for every push to `main` and when somebody starts it. GitHub often has no free Mac, and then it fails after a quarter of an hour. "Re-run failed jobs" tries it again.
- **Demo** puts the demo on GitHub Pages when CI has passed on `main`. In a copy of this repository, that has to be switched on first: in its settings, under "Pages", choose "GitHub Actions" as the source.
- **Release** publishes a version. [Releasing](docs/releasing.md) says how.
