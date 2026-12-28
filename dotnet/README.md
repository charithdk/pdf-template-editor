# PdfTemplateEngine

Makes PDFs from templates that people write in [pdf-template-editor](https://github.com/charithdk/pdf-template-editor), an editor that works like Word. There are also libraries for JavaScript, Java, Python and Go. They all make exactly the same PDFs from the same template files.

```sh
dotnet add package PdfTemplateEngine
```

```csharp
using PdfTemplateEngine;

var template = PdfTemplate.Load("invoice.pdftemplate");
var pdf = template.Render(new
{
    Customer = new { Name = "Ada Lovelace" },
    Due = new DateOnly(2027, 1, 15),
    Paid = false,
    Logo = File.ReadAllBytes("logo.png"),
    Items = new[] { new { Name = "Pen", Price = 12.50m } },
});
File.WriteAllBytes("invoice.pdf", pdf);
```

It needs .NET 8 or newer. It has no native files, so the same package works on Linux, macOS and Windows.

## The data

`template.Inputs` lists what the template needs, for example to build a form. `template.Sample` is a complete example of the data. The type of each input says what it can be:

| Type | In the data |
|---|---|
| Text | A text, a number or an enum |
| Number | Any type of number, or a text such as `"12.50"`. A `decimal` and a text keep the last zero if the template doesn't say how to print them. |
| Date | A `DateOnly`, a `DateTime`, a `DateTimeOffset`, or a text such as `"2026-12-24"` or `"2026-12-24T18:30"`. It's printed with the day and time that it has, whatever its time zone is. |
| Yes or no | `true` or `false` |
| Image | The content of a PNG, JPEG or SVG file, as a `byte[]` or Base64. SVG can also be a text. Photos are turned upright. |
| List | An array, a `List<T>` or any other collection of objects |

- The data can be an object of any class, a record, a dictionary, or JSON: as text, as UTF-8 in a `byte[]`, or as a `JsonNode`.
- The property `DueDate` is the input `dueDate`. For any other name, use `[JsonPropertyName("due-date")]` or a dictionary, whose keys stay as they are.
- `System.Text.Json` reads the objects. If you have settings of your own for it, serialize the data yourself and pass the JSON. Do that also in apps that are trimmed or use native AOT.

## Options

`Render` takes `RenderOptions` with these properties:

| Option | Meaning |
|---|---|
| `Standards` | Standards that the PDF has to meet: `[Standard.PdfA3a, Standard.PdfUA1]` or one of the two for PDF 1.7, `[Standard.PdfA4, Standard.PdfUA2]` or one of the two for PDF 2.0. With attached files, PDF/A-4 is called `PdfA4f`. |
| `Version` | `PdfVersion.Pdf17` or `PdfVersion.Pdf20`. Without it, 1.7 or what the standards need. |
| `Date` | When the PDF says it was made. Without it, that is now. The same template, data and date always give the same file, byte for byte, unless it's locked. |
| `IncludeTemplate` | Attaches the template file to the PDF. To change the template later, open the PDF in the editor. |
| `Attachments` | Files that only this PDF gets: `[new Attachment("invoice.xml", xml) { Relationship = Relationship.Alternative }]`, for example. |
| `Password` | People need this password to open the PDF, which is encrypted with AES-256. It can have Latin, Greek and Cyrillic letters, digits and the usual signs. It can't be set to `null`, so that a forgotten setting doesn't lead to a PDF that everybody can open. |
| `Permissions` | What people can do with the PDF: `[Permission.Print, Permission.Copy]`, for example. The others are `PrintDraft` (only in low quality), `Change`, `Comment`, `FillIn` (fields) and `ArrangePages`. Without this option, people can do everything. |
| `OwnerPassword` | People who open the PDF with this password can do everything with it, whatever `Permissions` says. Without it, nobody can. |

PDF programs respect `Permissions`, but they are no protection against somebody who writes a program of their own. PDF/A allows neither passwords nor permissions.

## If something is wrong

If the data is incomplete or wrong, `Render` throws a `PdfTemplateException` that lists everything to fix. `Check` gives you the same list without making a PDF:

```csharp
foreach (var problem in template.Check(data))
{
    Console.WriteLine($"{problem.Path}, {problem.Code}: {problem.Message}");
    // items[2].price, missing: items[2].price is missing
}
```

The messages are in English. For messages of your own, use the `Code`: `missing`, `wrong-type`, `bad-image`, `missing-letter`, `bad-barcode`, `bad-value` or `too-long`. [This table](https://github.com/charithdk/pdf-template-editor/tree/main/packages/pdf-template-editor#if-something-is-wrong-with-the-data) explains them.

`template.Review()` looks at the template itself. It says which standards its PDFs can meet, what stands in the way of the others, and what makes the PDFs hard to read for some people.

## Good to know

- **Speed.** Load a template once and keep it, for example as a singleton in ASP.NET Core. Any number of threads can use it at the same time. As many PDFs are made at once as the computer has processors, and the other threads wait.
- **The first PDF.** Opening the first template and making its first PDF takes about a second, because .NET turns the engine into code for your computer. If you publish your app with `PublishReadyToRun`, that's done beforehand, and it only takes about a tenth of a second.
- **Existing PDFs.** To make a template from an existing PDF, open the PDF in the editor and save it as a template file. This library only opens those.
- **Files from strangers.** Templates contain no scripts, and the engine refuses images that would take too much time or memory. Still, an SVG image of several megabytes can take some seconds. If anybody can send you images or template files, limit how large they may be.

## Licence

MIT. `THIRD-PARTY-NOTICES.txt` has the licences of the software inside.
