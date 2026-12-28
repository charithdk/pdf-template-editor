import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { knownCurrencies, usualFormats } from '../src/editor/formats.js'
import { fontsIn, twins } from '../src/fonts.js'
import { createTemplate, loadTemplate, PdfTemplateError, type RenderOptions, type TemplateDocument } from '../src/generate.js'
import { contentOf } from './files.js'

const parity = (path: string) => readFileSync(new URL(`../../../parity/${path}`, import.meta.url))
const invoice: TemplateDocument = JSON.parse(parity('templates/invoice.json').toString())
const date = new Date('2026-12-22T10:00:00.789Z')
const text = (bytes: Uint8Array) => Buffer.from(bytes).toString('latin1')

test('fills in a template', async () => {
  const template = await createTemplate(invoice)
  expect(template.title).toBe('Invoice')
  expect(template.inputs.map((input) => input.name)).toContain('customer.name')
  const pdf = await template.render(template.sample, { date })
  expect(text(pdf)).toMatch(/^%PDF-1\.7/)
  expect(await template.render(JSON.stringify(template.sample), { date })).toEqual(pdf)
  expect(text(await template.render(template.sample, { date, standards: ['PDF/A-4', 'PDF/UA-2'] }))).toMatch(/^%PDF-2\.0/)
})

test('locks PDFs, each one with a key of its own', async () => {
  const template = await createTemplate(invoice)
  const render = (options: RenderOptions) => template.render(template.sample, { date, includeTemplate: true, ...options })
  const pdf = await render({ password: 'secret', permissions: ['print'] })
  expect(text(pdf)).toMatch(/\/Encrypt \d+ 0 R/)
  expect(await render({ password: 'secret', permissions: ['print'] })).not.toEqual(pdf)
  await expect(loadTemplate(pdf)).rejects.toMatchObject({ code: 'password-needed' })
  expect((await loadTemplate(pdf, { password: 'secret' })).document).toEqual(invoice)
  // Everybody can open this one, but not do everything with it.
  const open = await render({ permissions: [] })
  expect(text(open)).toMatch(/\/Encrypt \d+ 0 R/)
  expect((await loadTemplate(open)).document).toEqual(invoice)
  await expect(render({ ownerPassword: 'boss' })).rejects.toMatchObject({ code: 'invalid-options' })
  // Such as a setting that isn't there.
  const message = "The option password is undefined. Leave it out if the PDF doesn't need one."
  await expect(render({ password: undefined })).rejects.toMatchObject({ code: 'invalid-options', message })
  await expect(render({ password: 'secret', ownerPassword: null as never })).rejects.toThrow('ownerPassword is null')
})

test('a saved template makes the same PDF', async () => {
  const template = await createTemplate(invoice)
  const file = await template.toFile()
  expect(text(file)).toMatch(/^PK/)
  for (const source of [file, file.buffer, new Blob([file])]) {
    const opened = await loadTemplate(source)
    expect(opened.document).toEqual(invoice)
    expect(await opened.render(invoice.sample!, { date })).toEqual(await template.render(invoice.sample!, { date }))
  }
})

test('lists everything that is wrong with the data', async () => {
  const template = await createTemplate(invoice)
  const error: PdfTemplateError = await template.render({ total: 'lots', items: [] }, { date }).catch((e) => e)
  expect(error).toBeInstanceOf(PdfTemplateError)
  expect(error.code).toBe('invalid-data')
  expect(error.problems).toContainEqual({ path: 'items', code: 'missing', message: 'items needs at least one entry' })
  expect(error.problems.map((problem) => problem.path)).toEqual(['invoice.number', 'invoice.date', 'customer.name', 'items', 'total'])
  expect(error.message).toContain('customer.name is missing.')
  const missing = { code: 'invalid-data', message: 'The data must be an object with a value for each input.' }
  await expect(template.render(undefined as never)).rejects.toMatchObject(missing)
  // And it still works afterwards.
  expect(text(await template.render(invoice.sample!, { date }))).toMatch(/^%PDF/)
})

test('there is nothing to improve in the samples of the demo', async () => {
  const names = ['hills.jpg', 'logo.png', 'harbour.svg', 'evening.svg', 'revenue.svg', 'sold.svg']
  const images = Object.fromEntries(names.map((name) => [`images/${name}`, parity(`images/${name}`)]))
  for (const name of ['invoice', 'orders', 'letter', 'certificate', 'form', 'sales']) {
    const template = await createTemplate(JSON.parse(parity(`templates/${name}.json`).toString()), { images })
    const standards = ['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f', 'PDF/UA-1', 'PDF/UA-2']
    expect(await template.review(), name).toEqual({ standards, findings: [] })
  }
})

test('says what makes PDFs hard to read', async () => {
  const gray = { text: 'Gray', color: '#AAAAAA' }
  const template = await createTemplate({ ...blankDocument(), title: '', body: [{ type: 'paragraph', content: [gray] }] })
  const { standards, findings } = await template.review()
  expect(standards).toEqual(['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f'])
  expect(findings).toMatchObject([
    { level: 'error', standards: ['PDF/UA-1', 'PDF/UA-2'], path: 'title', code: 'missing-title' },
    { level: 'warning', standards: [], path: 'body[0].content[0]', code: 'low-contrast', suggestedColor: '#757575' },
  ])
})

test('leaves out halves of letters, as from an emoji that was cut off', async () => {
  const body = (text: string): TemplateDocument => ({
    ...blankDocument(),
    inputs: [{ name: 'note', type: 'text' }],
    body: [{ type: 'paragraph', content: [{ text }, { variable: 'note' }] }],
  })
  const render = async (text: string, data: object | string) => (await createTemplate(body(text))).render(data, { date })
  const pdf = await render('a ', { note: 'b' })
  expect(await render('a\ud83d', { note: 'b\ud83d' })).toEqual(pdf)
  expect(await render('a\ude00', '{ "note": "\ude00b\ud83d\\ud83d" }')).toEqual(pdf)
})

test('refuses what is not a template', async () => {
  const text = new TextEncoder().encode('Dear Sir or Madam')
  const code = 'invalid-template'
  await expect(loadTemplate(text)).rejects.toMatchObject({ code, message: /^This is neither a PDF nor a \.pdftemplate file/ })
  await expect(loadTemplate('invoice.pdftemplate' as never)).rejects.toThrow('This needs the content of a file')
  // This one starts like a ZIP archive.
  await expect(loadTemplate(new Uint8Array([0x50, 0x4b, 3, 4]))).rejects.toMatchObject({ name: 'PdfTemplateError', code })
  await expect(createTemplate({ ...invoice, body: [{ type: 'chart' } as never] })).rejects.toThrow('unknown block type "chart"')
  await expect(createTemplate({ ...invoice, version: 6 as never })).rejects.toMatchObject({ code: 'unsupported-template' })
  const template = await createTemplate(invoice)
  await expect(template.render({}, { colour: 'red' } as never)).rejects.toMatchObject({ code: 'invalid-options' })
})

test('changing the original document later does not change the template', async () => {
  const document = structuredClone(invoice)
  const template = await createTemplate(document)
  document.title = 'Changed'
  expect(template.title).toBe('Invoice')
})

test('starts with an empty template', async () => {
  const template = await createTemplate()
  expect(template.inputs).toEqual([])
  expect(text(await template.render({}, { date }))).toMatch(/^%PDF/)
})

test('templates are independent of each other', async () => {
  const [one, two] = await Promise.all([createTemplate(invoice), createTemplate({ ...invoice, title: 'Other' })])
  const pdfs = await Promise.all([one, two, one].map((template) => template.render(invoice.sample!, { date })))
  expect(pdfs[0]).toEqual(pdfs[2])
  expect(pdfs[0]).not.toEqual(pdfs[1])
})

test('uses added fonts and saves them with the template', async () => {
  const languages: TemplateDocument = JSON.parse(parity('templates/languages.json').toString())
  await expect(createTemplate(languages)).rejects.toThrow('The template needs the font Tajawal')
  const fonts = [parity('fonts/Tajawal-Regular.ttf'), parity('fonts/NotoSansDevanagari-Regular.ttf')]
  const template = await createTemplate(languages, { fonts })
  const opened = await loadTemplate(await template.toFile())
  expect(await opened.render(languages.sample!, { date })).toEqual(await template.render(languages.sample!, { date }))
  await expect(createTemplate(languages, { fonts: [new Uint8Array(100)] })).rejects.toMatchObject({ code: 'invalid-font' })
})

test('comes with fonts that are as wide as those of Microsoft Office', async () => {
  const families = ['Carlito', 'Liberation Sans', 'Liberation Serif', 'Caladea', 'Liberation Mono']
  expect(Object.values(twins)).toEqual(families)
  const looks = [{}, { bold: true }, { italic: true }, { bold: true, italic: true }]
  const content = families.flatMap((font) => looks.map((look) => ({ text: 'Quick fox ', font, ...look })))
  const template = await createTemplate({ ...blankDocument(), body: [{ type: 'paragraph', content }] })
  const pdf = contentOf(await template.render({}, { date }))
  const names = new Set([...pdf.matchAll(/\/FontName ?\/[A-Z]{6}\+([\w-]+)/g)].map(([, name]) => name))
  expect(names.size).toBe(20)
  // Only the fonts that are used are in a saved file.
  const plain = await (await createTemplate()).toFile()
  expect((await template.toFile()).length).toBeGreaterThan(plain.length * 3)
})

test('new templates show signs that most fonts lack', async () => {
  const languages = ['en-US', 'en-IN', 'de-DE', 'fr-FR', 'pl-PL', 'tr-TR', 'vi-VN', 'fil-PH']
  const formats = languages.flatMap((language) => [
    ...usualFormats('boolean', language),
    ...knownCurrencies.flatMap((currency) => usualFormats('number', language, currency)),
  ])
  const text = [...new Set(formats.flatMap(({ type: _, ...format }) => Object.values(format).join('')).join(''))].join('')
  expect(text).toMatch(/₹.*₺/)
  const body = Object.values(twins).map((font) => ({ type: 'paragraph' as const, content: [{ text, font }, { text, font, bold: true }] }))
  const template = await createTemplate({ ...blankDocument(), body })
  const pdf = contentOf(await template.render({}, { date }))
  expect(pdf).toMatch(/\+TemplateSymbols-Regular/)
  expect(pdf).toMatch(/\+TemplateSymbols-Bold/)
  const without = await createTemplate({ ...blankDocument(), fallbackFonts: [], body })
  await expect(without.render({}, { date })).rejects.toThrow('₹')
})

test('images and OpenType fonts', async () => {
  const features: TemplateDocument = JSON.parse(parity('templates/features.json').toString())
  const files = ['SourceSansPro-Regular.otf', 'Tajawal-Regular.ttf', 'NotoSansDevanagari-Regular.ttf']
  const fonts = files.map((name) => parity(`fonts/${name}`))
  const images = { 'images/logo.png': parity('images/logo.png'), 'images/hills.jpg': parity('images/hills.jpg') }
  await expect(createTemplate(features, { fonts })).rejects.toThrow('images/')
  const template = await createTemplate(features, { fonts, images })
  const opened = await loadTemplate(await template.toFile())
  expect(opened.document).toEqual(features)
  expect(await opened.render(features.sample!, { date })).toEqual(await template.render(features.sample!, { date }))
  const broken = { ...images, 'images/logo.png': new Uint8Array(50) }
  await expect(createTemplate(features, { fonts, images: broken })).rejects.toMatchObject({ code: 'invalid-image' })
})

test('knows which fonts a template needs', () => {
  const style = { name: 'x', size: 1, color: '#000000', lineSpacing: 1 }
  const document: TemplateDocument = {
    format: 'pdf-template',
    version: 2,
    styles: { normal: { ...style, font: 'A' }, other: { ...style, font: 'B' } },
    fallbackFonts: ['C'],
    sample: { font: 'no' },
    body: [
      { type: 'paragraph', content: [{ text: 'x', font: 'D' }] },
      { type: 'table', columns: [1], rows: [{ cells: [{ content: [{ type: 'paragraph', content: [{ text: 'x', font: 'E' }] }] }] }] },
    ],
    firstPage: { header: [{ type: 'paragraph', content: [{ variable: 'font', font: 'F' }] }] },
  }
  expect([...fontsIn(document)].sort()).toEqual(['A', 'B', 'C', 'D', 'E', 'F'])
})
