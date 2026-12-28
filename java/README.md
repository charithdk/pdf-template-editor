# pdf-template

Makes PDFs from templates that people write in [pdf-template-editor](https://github.com/charithdk/pdf-template-editor), an editor that works like Word. There are also libraries for JavaScript, Python, .NET and Go. They all make exactly the same PDFs from the same template files.

```xml
<dependency>
  <groupId>io.github.charithdk</groupId>
  <artifactId>pdf-template</artifactId>
  <version>1.0.0</version>
</dependency>
```

```java
PdfTemplate template = PdfTemplate.load(Path.of("invoice.pdftemplate"));
byte[] pdf = template.render(Map.of(
        "customer", Map.of("name", "Ada Lovelace"),
        "due", LocalDate.of(2027, 1, 15),
        "paid", false,
        "logo", Files.readAllBytes(Path.of("logo.png")),
        "items", List.of(Map.of("name", "Pen", "price", new BigDecimal("12.50")))));
Files.write(Path.of("invoice.pdf"), pdf);
```

It needs Java 11 or newer. It has no native code, so nothing else has to be on the machine.

## The data

`template.inputs()` lists what the template needs, for example to build a form. `template.sample()` is a complete example of the data. The type of each input says what it can be:

| Type | In the data |
|---|---|
| Text | A `String` or a number |
| Number | Any `Number`, or a text such as `"12.50"`. A `BigDecimal` and a text keep the last zero if the template doesn't say how to print them. |
| Date | A `LocalDate`, `LocalDateTime`, `OffsetDateTime` or `ZonedDateTime`, or a text such as `"2026-12-24"` or `"2026-12-24T18:30"`. All of them are printed with the day and time that they have, whatever their time zone is. An `Instant` and a `Date` are printed in the time zone of the computer. |
| Yes or no | `true` or `false` |
| Image | The content of a PNG, JPEG or SVG file, as a `byte[]` or Base64. SVG can also be a text. Photos are turned upright. |
| List | A `List`, another collection or an array, with a map for each entry |

The data can also be JSON, as a `String`. With Jackson, `mapper.writeValueAsString(order)` makes that from an object of any class.

## Options

`render` takes the options after the data, such as `RenderOptions.defaults().withStandards(Standard.PDF_A_3A, Standard.PDF_UA_1)`:

| Option | Meaning |
|---|---|
| `withStandards` | Standards that the PDF has to meet: `PDF_A_3A` and `PDF_UA_1` or one of the two for PDF 1.7, `PDF_A_4` and `PDF_UA_2` or one of the two for PDF 2.0. With attached files, PDF/A-4 is called `PDF_A_4F`. |
| `withVersion` | `PDF_1_7` or `PDF_2_0`. Without it, 1.7 or what the standards need. |
| `withDate` | When the PDF says it was made, as an `Instant`. Without it, that is now. The same template, data and date always give the same file, byte for byte, unless it's locked. |
| `withIncludeTemplate` | Attaches the template file to the PDF. To change the template later, open the PDF in the editor. |
| `withAttachments` | Files that only this PDF gets: `Attachment.of("invoice.xml", xml).withRelationship(Attachment.Relationship.ALTERNATIVE)`, for example. |
| `withPassword` | People need this password to open the PDF, which is encrypted with AES-256. It can have Latin, Greek and Cyrillic letters, digits and the usual signs. It can't be `null`, so that a forgotten setting doesn't lead to a PDF that everybody can open. |
| `withPermissions` | What people can do with the PDF: `Permission.PRINT` and `Permission.COPY`, for example. The others are `PRINT_DRAFT` (only in low quality), `CHANGE`, `COMMENT`, `FILL_IN` (fields) and `ARRANGE_PAGES`. Without this option, people can do everything. |
| `withOwnerPassword` | People who open the PDF with this password can do everything with it, whatever `withPermissions` says. Without it, nobody can. |

PDF programs respect the permissions, but they are no protection against somebody who writes a program of their own. PDF/A allows neither passwords nor permissions.

## If something is wrong

If the data is incomplete or wrong, `render` throws a `PdfTemplateException`, whose `problems()` list everything to fix. `check` gives you the same list without making a PDF:

```java
for (Problem problem : template.check(data)) {
    System.out.println(problem.path() + " " + problem.code() + " " + problem.message());
    // items[2].price missing items[2].price is missing
}
```

The messages are in English. For messages of your own, use the `code()`: `missing`, `wrong-type`, `bad-image`, `missing-letter`, `bad-barcode`, `bad-value` or `too-long`. [This table](https://github.com/charithdk/pdf-template-editor/tree/main/packages/pdf-template-editor#if-something-is-wrong-with-the-data) explains them.

`template.review()` looks at the template itself. It says which standards its PDFs can meet, what stands in the way of the others, and what makes the PDFs hard to read for some people.

## Good to know

- **Speed.** Load a template once and keep it, because loading takes longer than making a PDF. Any number of threads can use it at the same time. As many PDFs are made at once as the computer has processors, and the other threads wait.
- **Many PDFs.** If you start Java with `-XX:-DontCompileHugeMethods`, a server makes about 1.5 times as many PDFs, after the first few hundred. Java then also optimises the longest methods of the engine, which it leaves out otherwise.
- **Existing PDFs.** To make a template from an existing PDF, open the PDF in the editor and save it as a template file. This library only opens those.
- **Files from strangers.** Templates contain no scripts, and the engine refuses images that would take too much time or memory. Still, an SVG image of several megabytes can take some seconds. If anybody can send you images or template files, limit how large they may be.

## Licence

MIT. `META-INF/THIRD-PARTY-NOTICES.txt` has the licences of the software inside.
