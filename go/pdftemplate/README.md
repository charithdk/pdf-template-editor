# pdftemplate

Makes PDFs from templates that people write in [pdf-template-editor](https://github.com/charithdk/pdf-template-editor), an editor that works like Word. There are also libraries for JavaScript, Java, Python and .NET. They all make exactly the same PDFs from the same template files.

```sh
go get github.com/charithdk/pdf-template-editor/go/pdftemplate
```

```go
package main

import (
	"log"
	"os"
	"time"

	"github.com/charithdk/pdf-template-editor/go/pdftemplate"
)

func main() {
	template, err := pdftemplate.LoadFile("invoice.pdftemplate")
	if err != nil {
		log.Fatal(err)
	}
	logo, err := os.ReadFile("logo.png")
	if err != nil {
		log.Fatal(err)
	}
	pdf, err := template.Render(map[string]any{
		"customer": map[string]any{"name": "Ada Lovelace"},
		"due":      time.Date(2027, 1, 15, 0, 0, 0, 0, time.UTC),
		"paid":     false,
		"logo":     logo,
		"items":    []map[string]any{{"name": "Pen", "price": "12.50"}},
	})
	if err != nil {
		log.Fatal(err)
	}
	if err := os.WriteFile("invoice.pdf", pdf, 0o644); err != nil {
		log.Fatal(err)
	}
}
```

It needs Go 1.25 or newer. It's written in Go only and doesn't use cgo.

## The data

`template.Inputs()` lists what the template needs, for example to build a form. `template.Sample()` is a complete example of the data. The type of each input says what it can be:

| Type | In the data |
|---|---|
| Text | A string or a number |
| Number | Any type of number, a `json.Number`, or a text such as `"12.50"`. These last two keep the last zero if the template doesn't say how to print them. |
| Date | A `time.Time`, or a text such as `"2026-12-24"` or `"2026-12-24T18:30"`. A `time.Time` is printed with the day and time that it has, whatever its time zone is. |
| Yes or no | `true` or `false` |
| Image | The content of a PNG, JPEG or SVG file, as a `[]byte` or Base64. SVG can also be a text. Photos are turned upright. |
| List | A slice of maps or structs |

- The data can also be a struct whose fields have tags: ``DueDate time.Time `json:"dueDate"` `` is the input `dueDate`. `encoding/json` reads it.
- It can also be JSON, as a `string`, a `[]byte` or a `json.RawMessage`.

## Options

`Render` takes any number of options after the data, such as `pdftemplate.WithVersion(pdftemplate.PDF20)`:

| Option | Meaning |
|---|---|
| `WithStandards` | Standards that the PDF has to meet: `PDFA3a` and `PDFUA1` or one of the two for PDF 1.7, `PDFA4` and `PDFUA2` or one of the two for PDF 2.0. With attached files, PDF/A-4 is called `PDFA4f`. |
| `WithVersion` | `PDF17` or `PDF20`. Without it, 1.7 or what the standards need. |
| `WithDate` | When the PDF says it was made. Without it, that is now. The same template, data and date always give the same file, byte for byte, unless it's locked. |
| `WithTemplateFile` | Attaches the template file to the PDF. To change the template later, open the PDF in the editor. |
| `WithAttachments` | Files that only this PDF gets: `Attachment{Name: "invoice.xml", Content: xml, Relationship: Alternative}`, for example. |
| `WithPassword` | People need this password to open the PDF, which is encrypted with AES-256. It can have Latin, Greek and Cyrillic letters, digits and the usual signs. If it's empty, `Render` returns an error, so that a forgotten setting doesn't lead to a PDF that everybody can open. |
| `WithPermissions` | What people can do with the PDF: `Print` and `Copy`, for example. The others are `PrintDraft` (only in low quality), `Change`, `Comment`, `FillIn` (fields) and `ArrangePages`. Without this option, people can do everything. |
| `WithOwnerPassword` | People who open the PDF with this password can do everything with it, whatever `WithPermissions` says. Without it, nobody can. |

PDF programs respect the permissions, but they are no protection against somebody who writes a program of their own. PDF/A allows neither passwords nor permissions.

## If something is wrong

If the data is incomplete or wrong, `Render` returns an `*Error` that lists everything to fix. `Check` gives you the same list without making a PDF:

```go
problems, err := template.Check(data)
if err != nil {
	log.Fatal(err)
}
for _, problem := range problems {
	fmt.Println(problem.Path, problem.Code, problem.Message)
	// items[2].price missing items[2].price is missing
}
```

The messages are in English. For messages of your own, use the `Code`: `missing`, `wrong-type`, `bad-image`, `missing-letter`, `bad-barcode`, `bad-value` or `too-long`. [This table](https://github.com/charithdk/pdf-template-editor/tree/main/packages/pdf-template-editor#if-something-is-wrong-with-the-data) explains them.

`template.Review()` looks at the template itself. It says which standards its PDFs can meet, what stands in the way of the others, and what makes the PDFs hard to read for some people.

## Good to know

- **Speed.** Load a template once and keep it, because loading takes longer than making a PDF. Any number of goroutines can use it at the same time. As many PDFs are made at once as `GOMAXPROCS` allows, and the other goroutines wait.
- **The first start.** The engine is WebAssembly, which [wazero](https://wazero.io) turns into code for your computer. That takes one to two seconds. The result is kept in the folder `pdftemplate` of `os.UserCacheDir()`, so the next start is fast. For a container, load any template while you build its image.
- **Processors.** wazero makes fast code for amd64 and arm64. On other processors, the PDFs are the same, but they take much longer.
- **Existing PDFs.** To make a template from an existing PDF, open the PDF in the editor and save it as a template file. This package only opens those.
- **Files from strangers.** Templates contain no scripts, and the engine refuses images that would take too much time or memory. Still, an SVG image of several megabytes can take some seconds. If anybody can send you images or template files, limit how large they may be.

## Licence

MIT. `THIRD-PARTY-NOTICES.txt` has the licences of the software inside.
