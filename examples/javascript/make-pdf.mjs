// Fills in a template and writes the PDF.
import { readFile, writeFile } from 'node:fs/promises'
import { loadTemplate, PdfTemplateError } from 'pdf-template-editor/generate'

const [templateFile, dataFile, pdfFile, date, ...others] = process.argv.slice(2)
if (!pdfFile || others.length > 0) {
  console.error('Give it a template, the data as JSON, the PDF to write and, if you like, its date.')
  process.exit(2)
}
try {
  const template = await loadTemplate(await readFile(templateFile))
  const data = await readFile(dataFile, 'utf8')
  await writeFile(pdfFile, await template.render(data, date ? { date: new Date(date) } : {}))
} catch (error) {
  if (!(error instanceof PdfTemplateError)) throw error
  console.error(error.message)
  process.exit(1)
}
