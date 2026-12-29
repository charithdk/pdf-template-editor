import type { Command } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { points } from '../src/editor/css.js'
import * as pageSetup from '../src/editor/document.js'
import { replaceMatches, Search } from '../src/editor/find.js'
import { setLook, toggle } from '../src/editor/format.js'
import * as commands from '../src/editor/input-commands.js'
import { nameProblem, valueAt, withValue } from '../src/editor/inputs.js'
import { insertList } from '../src/editor/insert.js'
import { setFormat } from '../src/editor/paragraphs.js'
import { FIRST_FOOTER, FIRST_HEADER, HEADER, hasFirstPage, storyAt, storyStart } from '../src/editor/places.js'
import { fromNode } from '../src/editor/schema.js'
import { cursorAt, selectBetween } from '../src/editor/select.js'
import * as styles from '../src/editor/styles.js'
import { centimetre, parse } from '../src/editor/units.js'
import type { InputType, TemplateDocument } from '../src/types.js'
import { bodyOf, inputs, open, openDocument, paragraph, run, sample, show, tableOf, type } from './notation.js'

const documentOf = (state: ReturnType<typeof open>): TemplateDocument => fromNode(state.doc)

test('a new style looks like the selected text', () => {
  const state = run(open('ab[cd]'), setLook({ size: 20, color: '#FF0000' }), setFormat({ align: 'center', spaceAfter: 0 }))
  const added = run(state, styles.addStyle('My “best” style'))
  expect(documentOf(added).styles.myBestStyle).toEqual({
    name: 'My “best” style',
    role: 'paragraph',
    font: 'Carlito',
    size: 20,
    color: '#FF0000',
    lineSpacing: 1.08,
    align: 'center',
  })
  // What the style says isn't set for the paragraph any more. The other letters stay as they were set by the old style.
  expect(bodyOf(added)[0]).toMatchObject({ style: 'myBestStyle' })
  expect(bodyOf(added)[0]).not.toHaveProperty('align')
  expect(JSON.stringify(bodyOf(added))).not.toContain('FF0000')
  expect(documentOf(run(added, styles.addStyle('my best style'))).styles).toHaveProperty('myBestStyle2')
})

test('changes, updates and removes styles', () => {
  const state = run(open('title: ab|', 'title: cd'), styles.changeStyle('title', { italic: true, spaceAfter: 0 }))
  expect(documentOf(state).styles.title).toMatchObject({ name: 'Title', italic: true })
  expect(documentOf(state).styles.title).not.toHaveProperty('spaceAfter')
  const updated = run(open('title: [ab]', 'title: cd'), toggle('bold'), setFormat({ align: 'end' }), styles.updateStyle)
  expect(documentOf(updated).styles.title).toMatchObject({ name: 'Title', align: 'end' })
  expect(documentOf(updated).styles.title).not.toHaveProperty('bold')
  expect(bodyOf(updated)).toEqual([paragraph('title: ab'), paragraph('title: cd')])
  const removed = run(updated, styles.removeStyle('title'))
  expect(bodyOf(removed)).toEqual([paragraph('ab'), paragraph('cd')])
  expect(documentOf(removed).styles).not.toHaveProperty('title')
  expect(styles.removeStyle('normal')(removed)).toBe(false)
})

test('renaming an input changes the text and the sample', () => {
  const before = run(open('{customer.name}|'), insertList('items'))
  const names = (state: typeof before) => JSON.stringify(show(state)).match(/\{.*?\}/g)
  const renamed = run(before, commands.changeInput(undefined, 'items', { ...inputs[1]!, name: 'order.lines' }))
  expect(names(renamed)).toEqual(['{customer.name}', '{order.lines.unit_price}', '{order.lines.name}'])
  expect(tableOf(renamed).rows[1]!.repeat).toBe('order.lines')
  expect(documentOf(renamed).sample).toEqual({ customer: sample.customer, order: { lines: sample.items } })

  const field = run(before, commands.changeInput('items', 'name', { name: 'title', type: 'text' }))
  expect(names(field)).toEqual(['{customer.name}', '{items.unit_price}', '{items.title}'])
  expect(documentOf(field).sample!.items).toEqual([{ unit_price: 3, title: 'Tea' }, { unit_price: 5, title: 'Cake' }])
  expect(commands.countUses(before.doc, 'items')).toBe(3)
  expect(commands.countUses(before.doc, 'items.name')).toBe(1)
})

test('an input for numbers has only numbers in the sample', () => {
  const toNumber = (list: string | undefined, name: string) => commands.changeInput(list, name, { name, type: 'number' })
  const state = run(open('|'), commands.setSample('items', 'name', '12.50'), toNumber('items', 'name'), toNumber(undefined, 'customer.name'))
  expect(documentOf(state).sample).toEqual({ items: [{ unit_price: 3, name: '12.50' }, { unit_price: 5 }] })
})

test('an input for images has only names of images in the sample', () => {
  const change = (type: InputType) => commands.changeInput(undefined, 'customer.name', { name: 'customer.name', type })
  const state = run(open('|'), change('image'))
  expect(documentOf(state).sample).not.toHaveProperty('customer')
  const text = run(state, commands.setSample(undefined, 'customer.name', 'images/a.png'), change('text'))
  expect(documentOf(text).sample).not.toHaveProperty('customer')
})

test('inputs can have names in any language', () => {
  const wrong = (names: string[]) => names.filter((name) => nameProblem(name, []))
  expect(wrong(['customer.name', 'unit-price_2', 'cafe\u0301', 'प्रिय', 'ลูกค้า', 'имя', '名前'])).toEqual([])
  const names = ['', '.', 'a..b', 'a b', 'a/b', '{a}', 'a\u200bb', '€']
  expect(wrong(names)).toEqual(names)
})

test('changes the sample', () => {
  const state = run(
    open('|'),
    commands.setSample(undefined, 'customer.name', 'Grace'),
    commands.setSample('items', 'unit_price', '4.50'),
    commands.addInput('items', { name: 'note', type: 'text' }),
    commands.removeInput('items', 'name'),
  )
  expect(documentOf(state).sample).toEqual({ customer: { name: 'Grace' }, items: [{ unit_price: '4.50' }, { unit_price: 5 }] })
  expect(documentOf(state).inputs![1]!.fields!.map((field) => field.name)).toEqual(['unit_price', 'note'])
  const empty = run(state, commands.setSample(undefined, 'customer.name', ''), commands.removeInput(undefined, 'items'))
  expect(documentOf(empty)).toMatchObject({ sample: {}, inputs: [{ name: 'customer.name' }] })
})

test('finds text everywhere', () => {
  const state = openDocument({
    ...blankDocument(),
    inputs,
    header: [paragraph('Total 1')],
    body: [
      paragraph('The total (total) of all totals, “Total”.'),
      { type: 'table', columns: [1], rows: [{ cells: [{ content: [paragraph('a total')] }] }] },
      { type: 'shape', shape: 'rectangle', width: 9, height: 9, content: [paragraph('total{customer.name}TOTAL')] },
    ],
  })
  const count = (text: string, options = {}) =>
    new Search({ text, matchCase: false, wholeWords: false, ...options }).find(state.doc).length
  expect(count('total')).toBe(8)
  expect(count('total', { matchCase: true })).toBe(5)
  expect(count('total', { wholeWords: true })).toBe(7)
  expect(count('"total".')).toBe(1)
  expect(count('(total)')).toBe(1)
  expect(count('')).toBe(0)
  // Variables aren't text.
  expect(count('customer')).toBe(0)
  const search = new Search({ text: 'total', matchCase: true, wholeWords: true })
  expect(search.find(state.doc, (story) => story === HEADER)).toEqual([])
  const replaced = run(state, replaceMatches(search.find(state.doc), 'sum'))
  expect(show(replaced)).toEqual(['|The sum (sum) of all totals, “Total”.', [['a sum']], '<rectangle: sum{customer.name}TOTAL>', ''])
  expect(show(run(state, replaceMatches(search.find(state.doc), '')))[0]).toBe('|The  () of all totals, “Total”.')
})

test('paper and margins', () => {
  const page = blankDocument().page!
  expect(pageSetup.paperOf(page)?.name).toBe('A4')
  const margins = { top: 10, right: 20, bottom: 30, left: 40 }
  const state = run(open('|'), pageSetup.setPage({ margins }), pageSetup.turnPage)
  const turned = documentOf(state).page!
  expect(turned).toMatchObject({ width: page.height, height: page.width })
  expect(pageSetup.isLandscape(turned)).toBe(true)
  expect(pageSetup.paperOf(turned)?.name).toBe('A4')
  expect(documentOf(run(state, pageSetup.turnPage)).page).toMatchObject({ width: page.width, margins })
  expect(pageSetup.pageProblem(page)).toBeUndefined()
  expect(pageSetup.pageProblem({ ...page, width: 170 })).toBe('That leaves no room for text.')
})

test('the first page can have a header of its own', () => {
  const state = run(open('ab|'), pageSetup.setFirstPage(true))
  expect(hasFirstPage(state.doc)).toBe(true)
  const inHeader = run(state, (state, dispatch) => {
    const tr = state.tr.insert(storyStart(state.doc, FIRST_HEADER), state.doc.child(1).firstChild!)
    dispatch?.(tr.setSelection(cursorAt(tr.doc, storyStart(tr.doc, FIRST_HEADER))).setMeta('cursor', {}))
    return true
  })
  expect(storyAt(inHeader.selection.$head)).toBe(FIRST_HEADER)
  expect(documentOf(inHeader).firstPage).toEqual({ header: [paragraph('ab')], footer: [] })
  // Without it, the cursor has to go elsewhere.
  const back = run(inHeader, pageSetup.setFirstPage(false))
  expect(documentOf(back)).not.toHaveProperty('firstPage')
  expect(show(back)).toEqual(['|ab'])
})

test('the cursor stays in the header that is being edited', () => {
  const at = (story: 1 | 4) => (state: ReturnType<typeof open>) => cursorAt(state.doc, storyStart(state.doc, story))
  const state = run(
    openDocument({ ...blankDocument(), header: [paragraph('ab')], firstPage: { footer: [paragraph('cd')] } }),
    (state, dispatch) => (dispatch?.(state.tr.setSelection(at(HEADER)(state)).setMeta('cursor', {})), true),
  )
  // Deleting all of it leaves an empty line, as long as the cursor is there.
  const start = storyStart(state.doc, HEADER)
  const empty = state.apply(state.tr.delete(start, start + 4))
  expect(show(empty, 0)).toEqual(['headerFooter: |'])
  expect(show(run(empty, type('x')), 0)).toEqual(['headerFooter: x|'])
  const inFooter = run(state, (state, dispatch) => (dispatch?.(state.tr.setSelection(at(FIRST_FOOTER)(state)).setMeta('cursor', {})), true))
  expect(show(inFooter, 4)).toEqual(['|cd'])
  // For its own "Select all", Firefox names the start and the end of the whole document.
  const selectAll: Command = ({ tr, doc }, dispatch) => {
    dispatch?.(tr.setSelection(selectBetween(doc, 0, doc.content.size)))
    return true
  }
  const typed = run(inFooter, selectAll, type('x'))
  expect([0, 1, 4].map((story) => show(typed, story))).toEqual([['ab'], [''], ['x|']])
})

test('takes headers away', () => {
  const state = openDocument({ ...blankDocument(), header: [paragraph('ab'), paragraph('cd')], footer: [paragraph('ef')] })
  const without = run(state, pageSetup.clearStory(HEADER))
  expect(documentOf(without).header).toEqual([])
  expect(documentOf(without).footer).toEqual([paragraph('ef')])
  expect(pageSetup.clearStory(HEADER)(without)).toBe(false)
  // Somebody who is in the header can go on writing there.
  const goToHeader: Command = ({ tr, doc }, dispatch) => {
    dispatch?.(tr.setSelection(cursorAt(doc, storyStart(doc, HEADER) + 5)).setMeta('cursor', {}))
    return true
  }
  const empty = run(state, goToHeader, pageSetup.clearStory(HEADER))
  expect(show(empty, 0)).toEqual(['headerFooter: |'])
  expect(show(run(empty, type('x')), 0)).toEqual(['headerFooter: x|'])
})

test('words that every object in JavaScript knows are names like any other', () => {
  expect(valueAt({ house: {} }, 'house.constructor')).toBeUndefined()
  expect(valueAt(withValue({}, 'constructor.name', 'Ada'), 'constructor')).toEqual({ name: 'Ada' })
  expect(points('3constructor')).toBeUndefined()
  expect(parse('3 constructor', centimetre)).toBeUndefined()
  expect(parse('3 mm', centimetre)).toBe(8.5)
})
