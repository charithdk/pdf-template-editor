import type { Node } from 'prosemirror-model'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { describe, expect, test } from 'vitest'
import { spanOf } from '../src/editor/paths.js'
import { fromNode } from '../src/editor/schema.js'
import type { TemplateDocument } from '../src/types.js'
import { openDocument } from './notation.js'

const folder = fileURLToPath(new URL('../../../parity/templates/', import.meta.url))
const templates = readdirSync(folder).map((name) => name.replace(/\.json$/, ''))

function read(name: string): TemplateDocument {
  const own = `${folder}${name}/template.json`
  return JSON.parse(readFileSync(existsSync(own) ? own : `${folder}${name}.json`, 'utf8'))
}

type Part = Record<string, unknown>
/** What a path can go on with, in the order in which the editor has it. */
const inside = ['shapes', 'frames', 'objects', 'rows', 'cells', 'content']

const partsOf = (part: Part, name: string) => (part.kind && name === 'content' ? [] : ((part[name] as Part[]) ?? []))

/** Every part of a template with its path. */
function* partsIn(parts: Part[], path: string): Generator<[path: string, part: Part]> {
  for (const [i, part] of parts.entries()) {
    yield [`${path}[${i}]`, part]
    for (const name of inside) yield* partsIn(partsOf(part, name), `${path}[${i}].${name}`)
  }
}

const textIn = (part: Part): string => {
  if ('variable' in part && !part.type) return `{${part.variable}}`
  return typeof part.text === 'string' ? part.text : inside.flatMap((name) => partsOf(part, name).map(textIn)).join('')
}

const leaf = ({ type, attrs }: Node) => (type.name === 'variable' ? `{${attrs.name}}` : type.name === 'line_break' ? '\n' : '')

const types: Record<string, string> = {
  image: 'figure',
  barcode: 'barcode_block',
  'form-field': 'form_field_block',
  'page-break': 'page_break',
  'pdf-page': 'pdf_page',
}

describe('finds everything in the document that a path leads to', () => {
  test.each(templates)('%s', (name) => {
    const { doc } = openDocument(read(name))
    const document = fromNode(doc)
    const { header, body, footer, firstPage, evenPages } = document
    const pairs = Object.entries({ firstPage, evenPages }).flatMap(([name, pair]) => {
      return Object.entries(pair ?? {}).map(([kind, blocks]) => [`${name}.${kind}`, blocks] as const)
    })
    let end = 0
    for (const [story, blocks] of [...Object.entries({ header, body, footer }), ...pairs]) {
      for (const [path, part] of partsIn((blocks ?? []) as unknown as Part[], story)) {
        const { from, to } = spanOf(doc, path)!
        expect([path, doc.textBetween(from, to, '', leaf)]).toEqual([path, textIn(part)])
        const { type } = doc.nodeAt(from)!
        if (typeof part.type === 'string') expect([path, type.name]).toEqual([path, types[part.type] ?? part.type])
        end += 1
      }
    }
    expect(end).toBeGreaterThan(4)
  })
})

test('stops at what has a place', () => {
  const { doc } = openDocument(read('faults'))
  const image = spanOf(doc, 'body[3]')!
  expect(doc.nodeAt(image.from)!.type.name).toBe('figure')
  expect(spanOf(doc, 'body[3].alt[0]')).toEqual(image)
  const inText = spanOf(doc, 'body[4].content[3]')!
  expect(doc.nodeAt(inText.from)!.type.name).toBe('image')
  expect(spanOf(doc, 'body[4].content[3].alt[0]')).toEqual(inText)
  const box = spanOf(doc, 'body[8].content[1]')!
  expect(spanOf(doc, 'body[8].content[1].label[0]')).toEqual(box)
  expect(spanOf(doc, 'body[8].content[1].checked')).toEqual(box)
  // A page of a PDF that nobody has opened yet has no text here.
  const { doc: closed } = openDocument({ ...read('plain'), body: [{ type: 'pdf-page', source: 'pdf/a.pdf', page: 0, width: 9, height: 9 }] })
  expect(spanOf(closed, 'body[0].frames[2].content[0]')).toEqual(spanOf(closed, 'body[0]'))
})

test('finds nothing for what is not in the text', () => {
  const { doc } = openDocument(read('faults'))
  const others = ['', 'title', 'body', 'language', 'page', 'styles.note', 'attachments[0]', 'details.title[0]', 'orders.items']
  for (const path of [...others, 'body[99]', 'firstPage.header[0]', 'evenPages.footer[0]']) {
    expect([path, spanOf(doc, path)]).toEqual([path, undefined])
  }
})
