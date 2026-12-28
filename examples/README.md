# Examples

These programs make a PDF from a template file and a JSON file. If you add a time at the end, such as `2026-12-23T10:00:00Z`, all of them make exactly the same file.

```sh
cd javascript && node make-pdf.mjs invoice.pdftemplate invoice.json invoice.pdf
cd java && mvn -q compile exec:java -Dexec.args="invoice.pdftemplate invoice.json invoice.pdf"
cd python && python make_pdf.py invoice.pdftemplate invoice.json invoice.pdf
cd dotnet && dotnet run -- invoice.pdftemplate invoice.json invoice.pdf
cd go && go run . invoice.pdftemplate invoice.json invoice.pdf
```

To get both files, open the page "Use elsewhere" of the [demo](../README.md#try-the-demo). The [main README](../README.md#use-it-in-your-language) says how to get the libraries.
