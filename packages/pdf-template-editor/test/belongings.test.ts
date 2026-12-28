import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { belongingsOf, readBelongings, withBelongings } from '../src/editor/belongings.js'
import { insertVariable } from '../src/editor/insert.js'
import { toNode, type Settings } from '../src/editor/schema.js'
import { settingsOf } from '../src/editor/select.js'
import type { BarcodeKind, Style, TemplateDocument } from '../src/types.js'
import { inputs, open, openDocument, run, sample, show, type } from './notation.js'

const quote: Style = { name: 'Quote', role: 'paragraph', font: 'Caladea', size: 12, color: '#333333', lineSpacing: 1.2 }
const settings = (document: Partial<TemplateDocument>) =>
  toNode({ ...blankDocument(), ...document }).attrs.settings as Settings

test('copies what variables, lists and styles need', () => {
  const state = open('a', 'quote: {customer.name}', [['Name'], ['heading2: {items.name}']])
  const { styles } = settingsOf(state)
  const all = { ...settingsOf(state), styles: { ...styles, quote } }
  const found = belongingsOf(state.doc.child(1).content.cut(3), all)
  expect(found).toEqual({
    inputs: [
      { name: 'customer.name', type: 'text' },
      // Only the fields that are shown.
      { name: 'items', type: 'list', fields: [{ name: 'name', type: 'text' }] },
    ],
    sample: { customer: { name: 'Ada' }, items: [{ name: 'Tea' }, { name: 'Cake' }] },
    styles: { normal: styles.normal, heading2: styles.heading2, quote },
  })
  expect(readBelongings(JSON.stringify(found))).toEqual(found)
})

test('copies what barcodes need', () => {
  const state = open('<code: {customer.name}>', '<barcode: {items.unit_price}>', '')
  const { inputs, sample } = belongingsOf(state.doc.child(1).content, settingsOf(state))
  expect(inputs.map(({ name, fields }) => [name, fields?.map((field) => field.name)])).toEqual([
    ['customer.name', undefined],
    ['items', ['unit_price']],
  ])
  expect(sample).toEqual({ customer: { name: 'Ada' }, items: [{ unit_price: 3 }, { unit_price: 5 }] })
})

test('adds what is missing in another template', () => {
  const belongings = { inputs, sample, styles: { quote, normal: quote } }
  const empty = settings({})
  const added = withBelongings(empty, belongings)
  expect(added).toMatchObject({ inputs, sample })
  expect(added.styles.quote).toEqual(quote)
  // What has the same name stays as it is.
  expect(added.styles.normal).toEqual(empty.styles.normal)
  expect(withBelongings(added, belongings)).toBe(added)

  const known = settings({
    inputs: [
      { name: 'customer', type: 'text' },
      { name: 'items', type: 'list', fields: [{ name: 'name', type: 'text', required: true }] },
    ],
    sample: { customer: 'Bo', items: [{ name: 'Milk' }, { name: 'Eggs' }, { name: 'Rice' }] },
  })
  const joined = withBelongings(known, belongings)
  // `customer.name` can't be there together with `customer`.
  expect(joined.inputs).toEqual([
    { name: 'customer', type: 'text' },
    {
      name: 'items',
      type: 'list',
      fields: [
        { name: 'name', type: 'text', required: true },
        { name: 'unit_price', type: 'number' },
      ],
    },
  ])
  expect(joined.sample).toEqual({
    customer: 'Bo',
    items: [
      { name: 'Milk', unit_price: 3 },
      { name: 'Eggs', unit_price: 5 },
      { name: 'Rice', unit_price: 3 },
    ],
  })
})

test('takes nothing else from the clipboard', () => {
  const text = { name: 'a', type: 'text' }
  const garbage = [
    '',
    'null',
    '[]',
    '{"inputs":{}}',
    { inputs: [{ ...text, name: 'a b' }], styles: {} },
    { inputs: [{ ...text, name: 1 }], styles: {} },
    { inputs: [{ ...text, type: 'other' }], styles: {} },
    { inputs: [{ ...text, type: 'list', fields: [{ ...text, type: 'other' }] }], styles: {} },
    { inputs: [], styles: { a: { name: 'A' } } },
    { inputs: [], styles: { a: null } },
  ]
  for (const json of garbage) expect(readBelongings(typeof json === 'string' ? json : JSON.stringify(json))).toBeUndefined()
  const nested = { name: 'b', type: 'list', fields: [{ name: 'c', type: 'list', fields: [text] }] }
  expect(readBelongings(JSON.stringify({ inputs: [text, nested], sample: {}, styles: {} }))).toBeDefined()
})

test('variables that can never show anything become text', () => {
  const state = open('a{customer.name}{nobody}b{items.name}c|', [['{items.name}{items}']])
  expect(show(run(state, type('d')))).toEqual(['a{customer.name}nobodybitems.namecd|', [['items.nameitems']], ''])
  const cell = run(open([['|']], ''), insertVariable('items.name'), type('x'))
  expect(show(cell)).toEqual([[['{items.name}x|']], ''])
  // Barcodes other than QR codes can't hold any text.
  const code = (kind: BarcodeKind) => ({ barcode: { kind, content: [{ text: 'a' }, { variable: 'items.name' }], width: 9, height: 9 } })
  const codes = openDocument({ ...blankDocument(), inputs, body: [{ type: 'paragraph', content: [code('qr'), code('ean-8')] }] })
  expect(show(run(codes, type('b')))).toEqual(['b|<code: aitems.name><code: >'])
})
