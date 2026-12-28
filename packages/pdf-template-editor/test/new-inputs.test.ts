import { expect, test } from 'vitest'
import { insertVariable } from '../src/editor/insert.js'
import { nameFrom } from '../src/editor/labels.js'
import { canMakeInput, canMakeList, currentList, inputFromSelection, makeInput, makeList } from '../src/editor/new-inputs.js'
import { setLook } from '../src/editor/format.js'
import { changeObject, currentObject } from '../src/editor/objects.js'
import { settingsOf } from '../src/editor/select.js'
import { toggleHeadingRow } from '../src/editor/tables.js'
import type { Table } from '../src/types.js'
import { bodyOf, moveTo, open, openDocument, pick, run, select, show, tableOf } from './notation.js'
import { frame, pageIn, pdfDocument, pdfPage, table } from './pdf.js'
import { print } from './print.js'

/** Makes the selected text an input like the button does. */
const use = (state: ReturnType<typeof open>) => run(state, makeInput(inputFromSelection(state, print)!))

test('selected text becomes the sample value of an input', () => {
  const state = use(open('Invoice no.: [ INV-1 ], thank you'))
  expect(show(state)).toEqual(['Invoice no.:  {invoice_no}| , thank you'])
  const { inputs: made, sample } = settingsOf(state)
  expect(made.at(-1)).toEqual({ name: 'invoice_no', type: 'text' })
  expect(sample).toMatchObject({ customer: { name: 'Ada' }, invoice_no: 'INV-1' })
  // Several lines are one value.
  const address = use(open('Bill to:', '[Ada Lovelace', '12 St James’s Square]', 'London'))
  expect(show(address)).toEqual(['Bill to:', '{bill_to}|', 'London'])
  expect(settingsOf(address).sample.bill_to).toBe('Ada Lovelace\n12 St James’s Square')
  // The look stays, but the link would lead to the old address.
  const linked = run(open('[a@b.org]'), setLook({ bold: true, link: 'mailto:a@b.org', color: '#0563C1' }))
  const { marks } = use(linked).doc.child(1).firstChild!.firstChild!
  expect(marks.map((mark) => mark.type.name).sort()).toEqual(['bold', 'color'])
})

test('only text and images can become an input', () => {
  expect(canMakeInput(open('ab|c'))).toBeUndefined()
  expect(canMakeInput(open('a[ ]b'))).toBeUndefined()
  expect(canMakeInput(open('a[b{customer.name}]'))).toBeUndefined()
  expect(canMakeInput(open('a[b<pic>]'))).toBeUndefined()
  expect(canMakeInput(open([['[a', 'b]']], ''))).toBeUndefined()
  expect(canMakeInput(open([['[a]', 'b']], ''))).toBe('text')
  expect(canMakeInput(run(open('<image>', ''), pick()))).toBe('image')
  expect(canMakeInput(run(open('<ellipse>', ''), pick()))).toBeUndefined()
})

test('the selected image becomes the sample image of an input', () => {
  const state = use(run(open('a <pic>|', { items: ['<image square>', 'b'] }, ''), pick()))
  expect(bodyOf(state)[0]).toMatchObject({ content: [{ text: 'a ' }, { image: { variable: 'pic', width: 20, height: 10 } }] })
  expect(settingsOf(state).inputs.at(-1)).toEqual({ name: 'pic', type: 'image' })
  expect(settingsOf(state).sample).toMatchObject({ pic: 'images/pic.png' })
  // It stays selected, but it already is one.
  expect(currentObject(state)?.isSelected).toBe(true)
  expect(canMakeInput(state)).toBeUndefined()
  // In what repeats, each entry has its own.
  const inside = use(run(open({ items: ['<image square>', 'b'] }, ''), pick()))
  expect(bodyOf(inside)[0]).toMatchObject({ content: [{ type: 'image', variable: 'items.a' }, {}] })
  expect(settingsOf(inside).sample.items).toMatchObject([{ name: 'Tea', a: 'images/a.png' }, { name: 'Cake' }])
  // Files that are called after their content don't say what they are.
  const unnamed = run(open('<image>', ''), pick(), changeObject({ source: 'images/0c1d5af38e6b.jpg' }))
  expect(inputFromSelection(unnamed, print)?.name).toBe('image')
})

test('inputs are called like what stands before them', () => {
  const nameOf = (...blocks: Parameters<typeof open>) => inputFromSelection(open(...blocks), print)?.name
  expect(nameOf('Dear [Ada],')).toBe('name')
  expect(nameOf('Date: today. Customer number: [17]')).toBe('customer_number')
  expect(nameOf('We received your order on [3 May 2024] and')).toBe('date')
  expect(nameOf('All of them together cost [€ 12.50] per week')).toBe('amount')
  expect(nameOf('Total due on [3/5/2024]')).toBe('total_due')
  expect(nameOf('Please write to [ada@example.org] soon')).toBe('email')
  expect(nameOf('All of this is just [some text]')).toBe('input')
  expect(nameOf([['E-mail', '[x]']], '')).toBe('email')
  // There's already one with this name.
  expect(nameOf('Customer:', '[Ada]')).toBe('customer2')
  expect(nameFrom('  Unit price (excl. VAT) ')).toBe('unit_price')
  expect(nameFrom('P.U. HT, Net')).toBe('pu_ht')
  expect(nameFrom('(net)')).toBe('net')
  expect(nameFrom('Kunden-Nr.')).toBe('kunden_nr')
  expect(nameFrom('#')).toBeUndefined()
  // Emojis have signs that a name can't have, or that nobody can see.
  expect(nameFrom('1\uFE0F\u20E3 Price')).toBe('1_price')
  expect(nameFrom('\u2709\uFE0F E-mail')).toBe('email')
  expect(nameOf('1\uFE0F\u20E3 Price: [12]')).toBe('1_price')
})

test('in a row that repeats, text becomes a field', () => {
  const heading = [['Item', 'Net weight'], ['|', '[100 g]']]
  const state = run(open(heading, ''), moveTo(0, 0), toggleHeadingRow, moveTo(2, 0), insertVariable('items.name'))
  const next = use(run(state, select(3, 0, 5)))
  expect(show(next)[0]).toEqual([['Item', 'Net weight'], ['{items.name}', '{items.net_weight}|']])
  expect(settingsOf(next).inputs[1]!.fields!.at(-1)).toEqual({ name: 'net_weight', type: 'text' })
  expect(settingsOf(next).sample.items).toEqual([
    { unit_price: 3, name: 'Tea', net_weight: '100 g' },
    { unit_price: 5, name: 'Cake' },
  ])
})

const rows = [
  ['Pos', 'Item', 'Price', ''],
  ['1', 'Tea', '3.00', '€'],
  ['2', 'Cake\nwith cream', '', '€'],
  ['3', 'Coffee', '2.50', '€'],
  ['', '', 'Sum: 5.50', '€'],
]

/** A table with a heading, and the cursor in one of its cells. */
function openTable(content: string[][], row: number, cell = 0) {
  const paragraphs = content.slice(0, row).flat().join('\n').split('\n').length
  const state = run(open(content, ''), moveTo(0, 0), toggleHeadingRow)
  return run(state, moveTo(paragraphs + cell, 0))
}

test('rows of a table become a list', () => {
  const state = openTable(rows, 2)
  expect(canMakeList(state)).toBe(true)
  const next = run(state, makeList(print))
  expect(show(next)).toEqual([
    [
      ['Pos', 'Item', 'Price', ''],
      ['|{items2.pos}', '{items2.item}\n{items2.item2}', '{items2.price}', '€'],
      ['', '', 'Sum: 5.50', '€'],
    ],
    '',
  ])
  expect(currentList(next)).toEqual({ name: 'items2', count: 3 })
  expect(settingsOf(next).sample.items2).toEqual([
    { pos: '1', item: 'Tea', price: 3 },
    { pos: '2', item: 'Cake', item2: 'with cream' },
    { pos: '3', item: 'Coffee', price: 2.5 },
  ])
  expect(settingsOf(next).inputs.at(-1)!.fields!.map((field) => field.name)).toEqual(['pos', 'item', 'item2', 'price'])
  expect(tableOf(next)).toMatchObject({ headerRows: 1, rows: [{}, { repeat: 'items2' }, {}] })
  expect(canMakeList(next)).toBe(false)
})

test('headings and rows with inputs can’t become a list', () => {
  expect(canMakeList(openTable(rows, 0))).toBe(false)
  expect(canMakeList(open('|text'))).toBe(false)
  expect(canMakeList(open([['|', '']], ''))).toBe(false)
  expect(canMakeList(run(open([['a|', 'b']], ''), insertVariable('customer.name')))).toBe(false)
  // If rows are selected, it's these.
  const selected = open([['a', 'b'], ['[c', 'd'], ['e', 'f]'], ['g', 'h']], '')
  expect(tableOf(run(selected, makeList(print))).rows.map((row) => row.repeat)).toEqual([undefined, 'items2', undefined])
})

test('in tables from PDFs, the lines of a cell are one value and stay where they are', () => {
  const rows = [
    { height: 40, shapes: [0], cells: [{ lines: ['1'], above: 14 }, { lines: ['Tea', 'green'], above: 8 }, { lines: ['3.00'], above: 20 }] },
    { height: 28, shapes: [1], cells: [{ lines: ['2'], above: 8 }, { lines: ['Cake'], above: 8 }, { lines: ['12.50'], above: 8 }] },
    { height: 52, shapes: [2], cells: [{ lines: ['3'], above: 20 }, { lines: ['Coffee', 'black', 'strong'], above: 8 }, { lines: ['2'], above: 32 }] },
  ]
  const state = run(openDocument(pdfDocument(pdfPage([frame([table(100, rows)])]))), moveTo(1, 0), makeList(print))
  expect(settingsOf(state).sample.items).toEqual([
    { number: '1', text: 'Tea\ngreen', amount: '3.00' },
    { number: '2', text: 'Cake', amount: '12.50' },
    { number: '3', text: 'Coffee\nblack\nstrong', amount: '2' },
  ])
  const [found] = pageIn(state).frames![0]!.content as Table[]
  expect(found!.rows).toHaveLength(1)
  // The colours of the rows take turns. An entry can be as low as the lowest one was.
  expect(found!.rows[0]).toMatchObject({ repeat: 'items', height: 28, original: { shapes: [0] }, alternate: { shapes: [1] } })
  const [number, name, price] = found!.rows[0]!.cells
  expect(number).toMatchObject({ verticalAlign: 'middle', content: [{ content: [{ variable: 'items.number' }] }] })
  expect(name).not.toHaveProperty('verticalAlign')
  expect(name!.content).toMatchObject([{ lineHeight: 12, spaceBefore: 8, content: [{ variable: 'items.text' }] }])
  expect(price).toMatchObject({ verticalAlign: 'bottom', content: [{ content: [{ variable: 'items.amount' }] }] })
})

test('the entries of a list have the same distance as the rows in the PDF', () => {
  const row = (height: number, above: number, ...texts: string[]) => {
    return { height, cells: texts.map((text) => ({ lines: text ? [text] : [], above })) }
  }
  // The texts of the entries are 20 points below each other. The first row has less space above it, and the last one below.
  const rows = [row(14, 1, 'Item', 'Price'), row(18, 3, 'Tea', '3'), row(20, 5, 'Cake', '4'), row(17, 5, 'Coffee', '5')]
  const made = (all: typeof rows) => {
    const [y, height] = [100, all.reduce((sum, { height }) => sum + height, 0)]
    // Lines beside the whole table, beside the entries and beside two of them.
    const spans = [{ y, height, shapes: [1] }, { y: 114, height: 55, shapes: [2] }, { y: 132, height: 37, shapes: [3] }]
    const page = pdfPage([frame([{ ...table(100, all), headerRows: 1, original: { y, height, spans } }])])
    const [frameNow] = pageIn(run(openDocument(pdfDocument(page)), moveTo(2, 0), makeList(print))).frames!
    return { frame: frameNow!, table: frameNow!.content[0] as Table }
  }
  const spaces = (row: Table['rows'][number], cell = 0) => row.cells[cell]!.content![0]
  const alone = made(rows)
  const [heading, entry] = alone.table.rows
  expect(entry).toMatchObject({ height: 20, original: { y: 110, height: 20 } })
  expect(spaces(entry!)).toMatchObject({ spaceBefore: 7, spaceAfter: 1 })
  // The heading ends where the first entry starts, and its text stays where it is.
  expect(heading).toMatchObject({ height: 10, original: { y: 100, height: 10 } })
  expect(spaces(heading!)).toMatchObject({ spaceBefore: 1, spaceAfter: -4 })
  // What is below the table keeps its distance to the new end.
  expect(alone.table.original).toEqual({
    y: 100,
    height: 70,
    spans: [{ y: 100, height: 70, shapes: [1] }, { y: 110, height: 60, shapes: [2] }, { y: 132, height: 38, shapes: [3] }],
  })
  expect(alone.frame).toMatchObject({ y: 100, height: 70 })

  // With a sum below, that row gets what is left of the last entry.
  const { table: withSum, frame: around } = made([...rows, row(20, 5, '', 'Sum')])
  expect(withSum.rows.at(-1)).toMatchObject({ height: 19, original: { y: 170, height: 19 } })
  expect(spaces(withSum.rows.at(-1)!, 1)).toMatchObject({ spaceBefore: 4 })
  expect([withSum.original, around]).toMatchObject([{ y: 100, height: 89 }, { y: 100, height: 89 }])
  expect(withSum.original!.spans).toMatchObject([{ y: 100, height: 89 }, { y: 110, height: 60 }, { y: 132, height: 38 }])
})

test('rows with another look aren’t part of a list', () => {
  const lines = (size: number, ...texts: string[]) => texts.map((text) => ({ content: [{ type: 'paragraph' as const, content: [{ text, size }] }] }))
  const rows = [lines(10, 'Computers', '$5'), lines(8, 'Charges', '$4'), lines(8, 'VAT', '$1'), lines(10, 'Storage', '$2')]
  const body = [{ type: 'table' as const, columns: [1, 1], rows: rows.map((cells) => ({ cells })) }]
  const state = run(openDocument({ ...pdfDocument(), body }), moveTo(2, 0), makeList(print))
  expect(settingsOf(state).sample.items).toEqual([{ text: 'Charges', amount: 4 }, { text: 'VAT', amount: 1 }])
})
