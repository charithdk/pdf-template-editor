import { readFileSync } from 'node:fs'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { fromNode, toNode } from '../src/editor/schema.js'
import { createTemplate } from '../src/generate.js'
import type { Condition, FormField, Format, TemplateDocument } from '../src/types.js'

const parity = (path: string) => readFileSync(new URL(`../../../parity/${path}`, import.meta.url))
const read = (path: string) => JSON.parse(parity(path).toString())
const date = new Date('2026-12-22T10:00:00Z')
const assets = {
  fonts: ['SourceSansPro-Regular.otf', 'Tajawal-Regular.ttf', 'NotoSansDevanagari-Regular.ttf'].map((name) => parity(`fonts/${name}`)),
  images: { 'images/logo.png': parity('images/logo.png'), 'images/hills.jpg': parity('images/hills.jpg') },
  attachments: Object.fromEntries(['declaration.txt', 'parts.csv'].map((name) => [`attachments/${name}`, parity(`attachments/${name}`)])),
}

test.each(['invoice', 'languages', 'report', 'features', 'codes', 'form', 'manual'])('%s stays the same when it is saved again', (name) => {
  const node = toNode(read(`templates/${name}.json`))
  node.check()
  const saved = fromNode(node)
  expect(fromNode(toNode(saved))).toEqual(saved)
})

test.each(['invoice', 'report', 'features', 'codes', 'form', 'manual'])('%s makes the same PDF after a trip through the editor', async (name) => {
  const original: TemplateDocument = read(`templates/${name}.json`)
  const data = name === 'report' ? read('data/report.json') : original.sample!
  const documents = [original, fromNode(toNode(original))]
  const [before, after] = await Promise.all(documents.map((document) => createTemplate(document, assets)))
  expect(await after!.render(data, { date })).toEqual(await before!.render(data, { date }))
})

test('keeps everything that a template can say', () => {
  const look = {
    bold: false,
    italic: true,
    underline: true,
    strike: true,
    size: 20.5,
    color: '#FF0000',
    highlight: '#FFFF00',
    font: 'Carlito',
    position: 'subscript' as const,
    link: 'https://example.com',
  }
  const line = { color: '#00FF00', width: 3 }
  const image = { source: 'images/a.png', width: 10, height: 20, alt: 'A thing' }
  const money: Format = { type: 'number', decimals: 2, groupMark: ',', prefix: '€' }
  const day: Format = { type: 'date', pattern: 'd MMMM yyyy', language: 'fr' }
  const code = { kind: 'qr' as const, content: [{ text: 'a' }, { variable: 'x', format: money }], width: 50, height: 50 }
  const barcode = { ...code, color: '#FF0000', showText: true, alt: 'A code' }
  const text = { type: 'paragraph' as const, content: [{ text: 'x' }] }
  const when: Condition = { any: [{ input: 'x', is: 'given' }, { input: 'total', is: 'more-than', value: 100 }] }
  const field = { name: 'member.name', width: 100, height: 20 }
  const note: FormField = {
    ...field,
    kind: 'text',
    label: [{ text: 'Name of ' }, { variable: 'x' }],
    required: true,
    readOnly: true,
    fill: '#EEEEEE',
    border: line,
    value: [{ variable: 'total', format: money }],
    textAlign: 'end',
    multiline: true,
    maxLength: 50,
  }
  const country: FormField = { ...field, kind: 'dropdown', options: ['France', { text: 'Germany', value: 'DE' }], editable: true }
  const photo = { variable: 'photo', width: 30, height: 40 }
  const body: TemplateDocument['body'] = [
    {
      type: 'paragraph',
      align: 'justify',
      lineSpacing: 2,
      spaceBefore: 1,
      spaceAfter: 0,
      indent: { start: 10, firstLine: -5 },
      content: [{ text: 'a\n\nb', ...look }, { variable: 'x', bold: true }, { text: '\nc' }, { image, link: 'mailto:a@b.example' }],
    },
    {
      type: 'paragraph',
      when,
      content: [
        { text: 'a', when, bold: true },
        { variable: 'total', format: money, when },
        { variable: 'day', format: day },
        { image: { ...photo, fit: 'cover', anchor: 'top', alt: 'A photo' }, when },
        { barcode: code, when },
      ],
    },
    { type: 'image', ...photo, when, placement: { wrap: 'square', x: 1, y: 2 } },
    { type: 'image', ...image, when, fit: 'contain', anchor: 'bottom-right' },
    { type: 'barcode', ...code, when },
    { type: 'page-break', when },
    { type: 'section', repeat: 'orders', content: [text, { type: 'section', repeat: 'orders.items', when, newPage: true, content: [text] }] },
    { type: 'paragraph', content: [{ barcode, link: 'https://example.com' }, { barcode: code }] },
    { type: 'form-field', ...note, font: 'Carlito', size: 9, color: '#FF0000', bold: true, italic: false, align: 'end', spaceAfter: 2, when },
    { type: 'form-field', ...field, kind: 'signature', placement: { wrap: 'square', x: 1, y: 2 } },
    {
      type: 'paragraph',
      content: [
        { formField: { ...field, kind: 'radio', option: 'a', checked: when }, when },
        { formField: { ...field, kind: 'checkbox', checked: true }, size: 9 },
        { formField: country, font: 'Caladea', bold: true },
      ],
    },
    { type: 'barcode', ...barcode, align: 'center', spaceAfter: 3 },
    { type: 'barcode', ...code, placement: { wrap: 'square', x: 1, y: 2 } },
    { type: 'paragraph', list: { type: 'number', level: 2, label: '1.1.', start: 4 }, content: [{ text: 'd' }] },
    { type: 'page-break' },
    { type: 'image', ...image, decorative: true, align: 'end', spaceAfter: 5 },
    { type: 'image', ...image, placement: { wrap: 'behind', x: -5, y: 8, origin: 'page' } },
    {
      type: 'shape',
      shape: 'ellipse',
      width: 50,
      height: 40,
      fill: '#123456',
      border: line,
      padding: { x: 1, y: 2 },
      verticalAlign: 'bottom',
      content: [text],
      alt: 'An ellipse',
    },
    { type: 'shape', shape: 'arrow', width: 50, height: 40, from: 'bottom-right', border: line, when },
    {
      type: 'table',
      columns: [1, 2],
      width: 0.5,
      align: 'center',
      headerRows: 1,
      headerColumns: 1,
      borders: 'rows',
      borderColor: '#111111',
      borderWidth: 1,
      cellPadding: { x: 0, y: 0 },
      spaceAfter: 3,
      rows: [
        { cells: [{ colspan: 2, background: '#EEEEEE', borders: { top: line, left: { width: 0 } }, content: [text] }] },
        {
          repeat: 'items',
          when,
          cells: [{ verticalAlign: 'middle', content: [text, text] }, { content: [{ type: 'paragraph', content: [{ field: 'entry-number' }] }] }],
        },
      ],
    },
    { type: 'table', columns: [1], when, rows: [{ when, cells: [{ content: [text] }] }] },
    { type: 'pdf-page', source: 'pdf/a.pdf', page: 0, width: 100, height: 100, when },
    { type: 'paragraph', style: 'title' },
  ]
  const document: TemplateDocument = {
    ...blankDocument(),
    fallbackFonts: [],
    body,
    firstPage: { header: [text], footer: [] },
    evenPages: { header: [], footer: [text, text] },
    pageNumbers: { format: 'i', start: 5 },
    details: { title: [{ text: 'For ' }, { variable: 'x' }], author: 'Ada' },
    bookmarks: 'none',
    attachments: [{ file: 'attachments/a.pdf', name: 'Terms.pdf', description: 'All terms', relationship: 'supplement', type: 'application/pdf' }],
  }
  expect(fromNode(toNode(document))).toEqual(document)
})
