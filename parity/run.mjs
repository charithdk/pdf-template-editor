// Makes every PDF in cases.json with the npm package and compares it with expected.json. The template files that it
// leaves in parity/out are what the libraries for other languages are tested with.
//
// Templates are JSON files, or folders if they come from existing PDFs. packages/pdf-template-editor/test/existing.test.ts
// makes those, with the commands that people use in the editor.
//
// After a change that is supposed to change PDFs or messages, look at the results and run: pnpm parity --update
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { isDeepStrictEqual } from 'node:util'
import { createTemplate, loadTemplate, PdfTemplateError } from 'pdf-template-editor/generate'

const here = fileURLToPath(new URL('./', import.meta.url))
const readJson = (path) => JSON.parse(readFileSync(here + path, 'utf8'))
const { date, cases } = readJson('cases.json')
const isUpdate = process.argv.includes('--update')
const expected = isUpdate ? {} : readJson('expected.json')

// Locked PDFs need random numbers. Here they are always the same.
crypto.getRandomValues = (bytes) => bytes.fill(7)

rmSync(`${here}out`, { recursive: true, force: true })
mkdirSync(`${here}out`)
for (const count of [25, 1000]) writeFileSync(`${here}out/${count}-rows.json`, JSON.stringify(longInvoice(count)))
writeFileSync(`${here}out/nested-chart.json`, JSON.stringify({ ...readJson('templates/sales.json').sample, chart: nestedChart() }))

/** The files in a folder by their names, which start with that of the folder. */
function filesIn(folder, name) {
  const files = existsSync(folder + name) ? readdirSync(folder + name).sort() : []
  return Object.fromEntries(files.map((file) => [`${name}/${file}`, readFileSync(`${folder}${name}/${file}`)]))
}
const fontsIn = (folder) => Object.entries(filesIn(folder, 'fonts')).flatMap(([name, file]) => (/\.[ot]tf$/.test(name) ? [file] : []))
const fonts = fontsIn(here)
const [images, attachments] = [filesIn(here, 'images'), filesIn(here, 'attachments')]
const templates = {}
for (const name of new Set(cases.map((test) => test.template))) {
  const folder = `${here}templates/${name}/`
  const template = existsSync(folder)
    ? await createTemplate(readJson(`templates/${name}/template.json`), { fonts: fontsIn(folder), images, pdfs: filesIn(folder, 'pdf') })
    : await createTemplate(readJson(`templates/${name}.json`), { fonts, images, attachments })
  const file = await template.toFile()
  writeFileSync(`${here}out/${name}.pdftemplate`, file)
  templates[name] = await loadTemplate(file)
}

let failures = 0
for (const { name, template, file, data = templates[template].sample, options, review } of cases) {
  const result = review
    ? { review: await templates[template].review() }
    : await run(templates[template], file ? readFileSync(here + file, 'utf8') : data, options)
  if (result.pdf) writeFileSync(`${here}out/${name}.pdf`, result.pdf)
  const summary = result.pdf ? { sha256: createHash('sha256').update(result.pdf).digest('hex') } : result
  if (isUpdate) {
    expected[name] = summary
  } else if (!isDeepStrictEqual(summary, expected[name])) {
    failures++
    console.error(`${name}: expected ${JSON.stringify(expected[name])}\n${' '.repeat(name.length)}  but got  ${JSON.stringify(summary)}`)
  }
}
// The demo shows code for each language. The tests of the libraries run it, in the two folders that this makes. Node.js 20
// can't read the demo's TypeScript.
if (process.features.typescript) await writeCode()
if (isUpdate) writeFileSync(`${here}expected.json`, `${JSON.stringify(expected, null, 2)}\n`)
console.log(`${cases.length} cases, ${isUpdate ? 'written to expected.json' : failures ? `${failures} failed` : 'all as expected'}`)
process.exitCode = failures ? 1 : 0

async function run(template, data, options) {
  // Both refuse templates with a fault.
  const found = await template.check(data).catch(() => undefined)
  try {
    const pdf = await template.render(data, { ...options, date: new Date(date) })
    assert.deepEqual(found, [], 'check() finds something, but there is a PDF')
    return { pdf }
  } catch (error) {
    if (!(error instanceof PdfTemplateError)) throw error
    const { code, message, problems } = error
    if (code === 'invalid-data' && problems.length > 0) assert.deepEqual(found, problems, 'check() and render() find different problems')
    return { error: { code, message, problems } }
  }
}

async function writeCode() {
  const { languages } = await import('../apps/demo/src/snippets.ts')
  const data = JSON.stringify(templates.invoice.sample, null, 2)
  const attachments = [{ name: 'data.json', content: data, relationship: 'data' }]
  const folders = {
    open: { version: '2.0', standards: ['PDF/A-4f', 'PDF/UA-2'], includeTemplate: true, attachments },
    locked: { version: '1.7', standards: ['PDF/UA-1'], password: 'secret', permissions: ['print', 'fill-in'] },
  }
  for (const [name, options] of Object.entries(folders)) {
    const cwd = `${here}out/code/${name}/`
    mkdirSync(cwd, { recursive: true })
    copyFileSync(`${here}out/invoice.pdftemplate`, `${cwd}invoice.pdftemplate`)
    writeFileSync(`${cwd}invoice.json`, data)
    const endings = { JavaScript: 'mjs', Java: 'java', Python: 'py', 'C#': 'cs', Go: 'go' }
    for (const [language, code] of Object.entries(languages)) {
      writeFileSync(`${cwd}code.${endings[language]}`, code('invoice', { ...options, date: new Date(date) }))
    }
    execFileSync(process.execPath, ['code.mjs'], { cwd, env: { ...process.env, PDF_PASSWORD: options.password }, stdio: 'inherit' })
    const pdf = readFileSync(`${cwd}invoice.pdf`)
    // Locked PDFs are different every time.
    if (options.password) assert(pdf.includes('/Encrypt'))
    else assert(pdf.equals(await templates.invoice.render(data, { ...options, date: new Date(date) })))
  }
}

/** No image can be nested more deeply than this one. It shows whether a library gives the engine a stack that is large enough. */
function nestedChart() {
  const patterns = Array.from({ length: 99 }, (_, i) => {
    const triangle = `<path d="M0 0h9v9z" fill="url(#p${i})"/>`
    return `<pattern id="p${i + 1}" width="9" height="9" patternUnits="userSpaceOnUse">${triangle}</pattern>`
  })
  return `<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">${patterns.join('')}<path d="M0 0h9v9z" fill="url(#p99)"/></svg>`
}

/** An invoice of many pages. The amounts are text, so that they keep their last zeros. */
function longInvoice(count) {
  const money = (cents) => (cents / 100).toFixed(2)
  const things = ['Poster', 'Shelf labels, printed on both sides', 'Booklet with 24 pages, stapled, in a paper envelope with the address of each member']
  let total = 0
  const items = Array.from({ length: count }, (_, i) => {
    const [quantity, price] = [(i % 9) + 1, ((i * 37) % 9000) + 45]
    total += quantity * price
    return { description: `${things[i % 3]} ${i + 1}`, quantity, price: money(price), amount: money(quantity * price) }
  })
  return { invoice: { number: '2026-1000', date: '2026-12-23' }, customer: { name: 'Harbour Books Ltd' }, items, total: money(total) }
}
