# pdf-template-engine

Makes PDFs from templates that people write in [pdf-template-editor](https://github.com/charithdk/pdf-template-editor), an editor that works like Word. There are also libraries for JavaScript, Java, .NET and Go. They all make exactly the same PDFs from the same template files.

```sh
pip install pdf-template-engine
```

```python
from datetime import date
from decimal import Decimal
from pathlib import Path

from pdf_template_engine import PdfTemplate

template = PdfTemplate.load("invoice.pdftemplate")
pdf = template.render({
    "customer": {"name": "Ada Lovelace"},
    "due": date(2027, 1, 15),
    "paid": False,
    "logo": Path("logo.png").read_bytes(),
    "items": [{"name": "Pen", "price": Decimal("12.50")}],
})
Path("invoice.pdf").write_bytes(pdf)
```

It needs Python 3.10 or newer on Linux, macOS or Windows, with a processor of the kind x86-64 or ARM64.

## The data

`template.inputs` lists what the template needs, for example to build a form. `template.sample` is a complete example of the data. The type of each input says what it can be:

| Type | In the data |
|---|---|
| Text | A text or a number |
| Number | An `int`, a `float`, a `Decimal`, or a text such as `"12.50"`. A `Decimal` and a text keep the last zero if the template doesn't say how to print them. |
| Date | A `date`, a `datetime`, or a text such as `"2026-12-24"` or `"2026-12-24T18:30"`. A `datetime` is printed with the day and time that it has, whatever its time zone is. |
| Yes or no | `True` or `False` |
| Image | The content of a PNG, JPEG or SVG file, as `bytes` or Base64. SVG can also be a text. Photos are turned upright. |
| List | A list of dictionaries |

- The data can also be JSON, as text or `bytes`.
- Most other objects can turn themselves into dictionaries: use `dataclasses.asdict(order)` for a dataclass, `order.model_dump()` for a model of Pydantic, and `frame.to_dict("records")` for a table of pandas.

## Options

`render` takes these options by their names:

| Option | Meaning |
|---|---|
| `standards` | Standards that the PDF has to meet: `["PDF/A-3a", "PDF/UA-1"]` or one of the two for PDF 1.7, `["PDF/A-4", "PDF/UA-2"]` or one of the two for PDF 2.0. With attached files, PDF/A-4 is called `PDF/A-4f`. |
| `version` | `"1.7"` or `"2.0"`. Without it, 1.7 or what the standards need. |
| `date` | When the PDF says it was made, as a `datetime`. Without it, that is now. The same template, data and date always give the same file, byte for byte, unless it's locked. |
| `include_template` | Attaches the template file to the PDF. To change the template later, open the PDF in the editor. |
| `attachments` | Files that only this PDF gets: `[Attachment("invoice.xml", xml, relationship="alternative")]`, for example. `Attachment.from_file` reads one from the disk. |
| `password` | People need this password to open the PDF, which is encrypted with AES-256. It can have Latin, Greek and Cyrillic letters, digits and the usual signs. If it's `None`, `render` raises an error, so that a forgotten setting doesn't lead to a PDF that everybody can open. |
| `permissions` | What people can do with the PDF: `["print", "copy"]`, for example. The others are `print-draft` (only in low quality), `change`, `comment`, `fill-in` (fields) and `arrange-pages`. Without this option, people can do everything. |
| `owner_password` | People who open the PDF with this password can do everything with it, whatever `permissions` says. Without it, nobody can. |

PDF programs respect `permissions`, but they are no protection against somebody who writes a program of their own. PDF/A allows neither passwords nor permissions.

## If something is wrong

If the data is incomplete or wrong, `render` raises a `PdfTemplateError` that lists everything to fix. `check` gives you the same list without making a PDF:

```python
for problem in template.check(data):
    print(problem.path, problem.code, problem.message)
    # items[2].price missing items[2].price is missing
```

The messages are in English. For messages of your own, use the `code`: `missing`, `wrong-type`, `bad-image`, `missing-letter`, `bad-barcode`, `bad-value` or `too-long`. [This table](https://github.com/charithdk/pdf-template-editor/tree/main/packages/pdf-template-editor#if-something-is-wrong-with-the-data) explains them.

`template.review()` looks at the template itself. It says which standards its PDFs can meet, what stands in the way of the others, and what makes the PDFs hard to read for some people.

## Good to know

- **Speed.** Keep a template instead of loading it for every PDF, because loading takes longer than making one. Several threads can use it at the same time, and really run at once. With asyncio, use `await asyncio.to_thread(template.render, data)`.
- **The first start.** The engine is WebAssembly, which [Wasmtime](https://pypi.org/project/wasmtime/) turns into code for your computer. That takes about a second. Wasmtime keeps the result in the user's cache folder, so the next start is fast. For a container, load any template while you build its image.
- **Existing PDFs.** To make a template from an existing PDF, open the PDF in the editor and save it as a template file. This library only opens those.
- **Files from strangers.** Templates contain no scripts, and the engine refuses images that would take too much time or memory. Still, an SVG image of several megabytes can take some seconds. If anybody can send you images or template files, limit how large they may be.

## Licence

MIT. `THIRD-PARTY-NOTICES.txt` has the licences of the software inside.
