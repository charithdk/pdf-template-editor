import type { Command, EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { setCondition } from '../src/editor/conditions.js'
import { joinConditions } from '../src/editor/inputs.js'
import { insertField, insertTable, insertVariable } from '../src/editor/insert.js'
import { moveInText, nudgeObject } from '../src/editor/objects.js'
import { toPosition, BODY } from '../src/editor/places.js'
import { repeatNeeds, repeatTargets, setNewPage, setRepeat } from '../src/editor/repeating.js'
import { settingsOf } from '../src/editor/select.js'
import { toggleHeadingRow } from '../src/editor/tables.js'
import * as typing from '../src/editor/typing.js'
import type { Condition, Input, Paragraph, Section, Table } from '../src/types.js'
import * as notation from './notation.js'
import { any, bodyOf, inputs, moveTo, open, openWith, pick, run, select, show, type, when, type Text } from './notation.js'

const { splitParagraph, insertPageBreak } = typing
const backspace = any(typing.backspace)
const deleteForward = any(typing.deleteForward)

const nested: Input[] = [
  { name: 'customer.name', type: 'text' },
  {
    name: 'orders',
    type: 'list',
    fields: [
      { name: 'number', type: 'text' },
      { name: 'items', type: 'list', fields: [{ name: 'name', type: 'text' }] },
    ],
  },
]

/** A document with orders that have items. */
const withOrders = (...body: Text[]) => openWith({ inputs: nested }, ...body)

/** The number of the blocks around the cursor, or of the section around them, among what can repeat. */
const targetIn = (state: EditorState, isSection: boolean) =>
  repeatTargets(state).targets.findIndex(({ kind }) => kind !== 'rows' && (kind === 'section') === isSection)

const repeatBlocks =
  (list: string): Command =>
  (state, dispatch) =>
    setRepeat(targetIn(state, false), list)(state, dispatch)

const setSection =
  (list: string | null): Command =>
  (state, dispatch) =>
    setRepeat(targetIn(state, true), list)(state, dispatch)

test('blocks repeat for a list', () => {
  const state = run(open('a', 'b|', 'c'), repeatBlocks('items'))
  expect(show(state)).toEqual(['a', { items: ['b|'] }, 'c'])
  expect(repeatTargets(state)).toEqual({
    targets: [{ kind: 'section', count: 1, repeat: 'items', newPage: false, lists: ['items'] }],
    likely: 0,
  })
  expect(bodyOf(run(state, setNewPage(0, true)))[1]).toMatchObject({ type: 'section', repeat: 'items', newPage: true })
  expect(show(run(state, setSection(null)))).toEqual(['a', 'b|', 'c'])
  // All of the blocks that something is selected in.
  expect(show(run(open('a', 'b[b', [['c', 'd']], '<image>', 'e]e', 'f'), repeatBlocks('items')))).toEqual([
    'a',
    { items: ['bb', [['c', 'd']], '<image>', 'ee'] },
    'f',
  ])
  // A table is repeated as a whole, and what is beside the text goes along with it.
  expect(show(run(open([['a', 'b|']], ''), repeatBlocks('items')))).toEqual([{ items: [[['a', 'b|']]] }, ''])
  expect(show(run(open('a', '<image square>', 'b|'), repeatBlocks('items')))).toEqual(['a', { items: ['<image square>', 'b|'] }, ''])
  expect(show(run(open('a', '<image>', 'b'), pick(), repeatBlocks('items')))).toEqual(['a', { items: ['[<image>]'] }, 'b'])
  // A header can have sections, too, but cells and shapes can't have any inside.
  expect(show(run(open('<rectangle: a|>', 'b'), repeatBlocks('items')))).toEqual([{ items: ['<rectangle: a|>'] }, 'b'])
})

test('what can repeat at the cursor', () => {
  const kinds = (state: EditorState) => {
    const { targets, likely } = repeatTargets(state)
    return targets.map(({ kind, count }, i) => `${i === likely ? '> ' : ''}${kind} ${count}`)
  }
  expect(kinds(open('a', '<image square>', 'b|'))).toEqual(['> blocks 1'])
  expect(kinds(open('a[b', '<image square>', 'c]d'))).toEqual(['> blocks 2'])
  expect(kinds(run(open('a', '<image>'), pick()))).toEqual(['> object 1'])
  expect(kinds(open('<ellipse: a|>', ''))).toEqual(['> object 1'])
  // In a table, that's most likely a row.
  expect(kinds(open([['a|'], ['b']], ''))).toEqual(['> rows 1', 'table 1'])
  expect(kinds(run(open([['a|'], ['b']], ''), toggleHeadingRow))).toEqual(['> table 1'])
  // Where something already repeats, it's that, unless several blocks in it are selected.
  expect(kinds(withOrders({ orders: ['a|', 'b'] }, ''))).toEqual(['blocks 1', '> section 2'])
  expect(kinds(withOrders({ orders: ['a[b', 'c]d', 'e'] }, ''))).toEqual(['> blocks 2', 'section 3'])
  expect(kinds(withOrders({ orders: [{ 'orders.items': ['a|'] }, 'b'] }, ''))).toEqual(['> section 1', 'section 2'])
  // Without lists, nothing can.
  expect(repeatTargets(openWith({ inputs: [{ name: 'name', type: 'text' }] }, 'a|'))).toEqual({ targets: [], likely: 0 })
})

test('lists inside of lists', () => {
  const outer = run(withOrders('a', 'b', 'c'), select(1, 0, 1), repeatBlocks('orders'))
  expect(show(outer)).toEqual(['a', { orders: ['b'] }, 'c'])
  const inner = run(outer, repeatBlocks('orders.items'), insertVariable('orders.items.name'), type(' in '), insertVariable('orders.number'))
  expect(show(inner)).toEqual(['a', { orders: [{ 'orders.items': ['{orders.items.name} in {orders.number}|'] }] }, 'c'])
  // Nothing repeats for a list twice.
  expect(show(run(outer, repeatBlocks('orders')))).toEqual(show(outer))
  expect(repeatTargets(outer).targets.map(({ lists }) => lists)).toEqual([['orders.items'], ['orders', 'orders.items']])
  // What shows fields of a list has to repeat for it.
  expect(repeatNeeds(inner, targetIn(inner, true), null)).toEqual(['orders.items'])
  expect(show(run(inner, setSection(null)))).toEqual(show(inner))
  // The orders themselves don't have to repeat, because it's known which one each item belongs to.
  const alone = run(withOrders('a', 'b|'), repeatBlocks('orders.items'), insertVariable('orders.number'))
  expect(show(alone)).toEqual(['a', { 'orders.items': ['b{orders.number}|'] }, ''])
  expect(repeatNeeds(alone, 0, 'orders')).toEqual([])
  expect(show(run(alone, setSection('orders')))).toEqual(['a', { orders: ['b{orders.number}|'] }, ''])
  // The table around a row that repeats can't repeat for the same list.
  const row = run(open([['|']], ''), setRepeat(0, 'items'))
  expect(repeatNeeds(row, 1, 'items')).toEqual(['items'])
  expect(show(run(row, repeatBlocks('items')))).toEqual(show(row))
})

test('what was in a section keeps its condition', () => {
  const given = { all: [{ input: 'items', is: 'given' }] } satisfies Condition
  const repeating = run(open({ items: ['a|', '? b', [['c']]] }, ''), setCondition(1, given))
  const once = run(repeating, setSection(null))
  expect(show(once)).toEqual(['? a|', '? b', [['c']], ''])
  const both = { all: [{ input: 'items', is: 'given' }, { input: 'customer.name', is: 'given' }] }
  expect(bodyOf(once).map((block) => (block as Paragraph).when)).toEqual([given, both, given, undefined])
  // One that checks the entries needs them.
  const tea: Condition = { all: [{ input: 'items.name', is: 'equal-to', value: 'Tea' }] }
  const picky = run(repeating, setCondition(1, tea))
  expect(repeatNeeds(picky, targetIn(picky, true), null)).toEqual(['items'])
  expect(run(picky, setSection(null)).doc.eq(picky.doc)).toBe(true)
  // A list of comparisons either needs all of them, or one.
  const either: Condition = { any: [...given.all, { input: 'customer.name', is: 'missing' }] }
  expect(joinConditions({ any: given.all }, when)).toEqual(both)
  expect(joinConditions(given, both as Condition)).toEqual(both)
  expect(joinConditions(either, when)).toBe(when)
  expect(joinConditions(either, null)).toBe(either)
})

test('puts right what uses an input that isn’t there', () => {
  const needs = (input: string): Condition => ({ all: [{ input, is: 'given' }, { input: 'customer.name', is: 'given' }] })
  const state = notation.openDocument({
    ...blankDocument(),
    inputs,
    body: [
      { type: 'section', repeat: 'gone', when: needs('gone.size'), content: [notation.paragraph('a'), notation.paragraph('b')] },
      { type: 'paragraph', content: [{ variable: 'items.name', when: needs('items.name') }, { text: ' c', when: needs('items') }] },
      { type: 'image', variable: 'items.photo', width: 60, height: 40, when: needs('items.photo') },
    ],
  })
  expect(bodyOf(run(state, type('x')))).toMatchObject([
    { type: 'paragraph', when, content: [{ text: 'xa' }] },
    { type: 'paragraph', when, content: [{ text: 'b' }] },
    { type: 'paragraph', content: [{ text: 'items.name', when }, { text: ' c', when: needs('items') }] },
    { type: 'shape', width: 60, height: 40, when, content: [{ content: [{ text: 'items.photo' }] }] },
    { type: 'paragraph' },
  ])
})

test('formats of another type go', () => {
  const format = { type: 'number', decimals: 2 } as const
  const code = (variable: string) => ({ variable, format })
  const state = notation.openDocument({
    ...blankDocument(),
    inputs: [{ name: 'total', type: 'text' }, { name: 'sum', type: 'number' }],
    body: [
      { type: 'paragraph', content: [code('total'), code('sum')] },
      { type: 'barcode', kind: 'code-128', width: 140, height: 45, content: [code('total'), code('sum')] },
    ],
  })
  expect(bodyOf(run(state, type('x')))).toMatchObject([
    { content: [{ text: 'x' }, { variable: 'total' }, code('sum')] },
    { content: [{ variable: 'total' }, code('sum')] },
    {},
  ])
  expect(JSON.stringify(bodyOf(run(state, type('x')))).match(/decimals/g)).toHaveLength(2)
})

test('tables in sections', () => {
  const state = run(
    withOrders({ orders: ['a', [['|', '']]] }, 'b'),
    ...[insertVariable('orders.number'), type(': '), insertVariable('orders.items.name')],
  )
  expect(show(state)).toEqual([{ orders: ['a', [['{orders.number}: {orders.items.name}|', '']]] }, 'b'])
  // The row repeats for the items, because the table already does for the orders.
  const [section] = bodyOf(state) as [Section]
  expect((section.content![1] as Table).rows).toMatchObject([{ repeat: 'orders.items' }])
  expect(show(run(open({ items: ['a|'] }, 'b'), insertTable(1, 1), type('x')))).toEqual([
    { items: ['a', [['noSpacing: x|']]] },
    'b',
  ])
})

test('Enter in a section', () => {
  expect(show(run(open({ items: ['a|b'] }, 'c'), splitParagraph))).toEqual([{ items: ['a', '|b'] }, 'c'])
  expect(show(run(open({ items: ['ab|'] }, 'c'), splitParagraph))).toEqual([{ items: ['ab', '|'] }, 'c'])
  // On an empty line at the end, it leads out of the section.
  expect(show(run(open({ items: ['ab', '|'] }, 'c'), splitParagraph))).toEqual([{ items: ['ab'] }, '|', 'c'])
  expect(show(run(open({ items: ['ab', { items: ['c'] }] }), moveTo(1, 1), splitParagraph))).toEqual([{ items: ['ab', 'c', '|'] }, ''])
  expect(show(run(withOrders({ orders: [{ 'orders.items': ['ab', '|'] }, 'c'] }, 'd'), splitParagraph))).toEqual([
    { orders: [{ 'orders.items': ['ab'] }, '|', 'c'] },
    'd',
  ])
  // In the middle, or as the only line, it doesn't.
  expect(show(run(open({ items: ['ab', '|', 'c'] }, 'd'), splitParagraph))).toEqual([{ items: ['ab', '', '|', 'c'] }, 'd'])
  expect(show(run(open({ items: ['|'] }, 'd'), splitParagraph))).toEqual([{ items: ['', '|'] }, 'd'])
})

test('text never leaves its section by itself', () => {
  expect(show(run(open('a', { items: ['|b'] }, 'c'), backspace))).toEqual(['a|', { items: ['b'] }, 'c'])
  expect(show(run(open('a', { items: ['b'] }, '|c'), backspace))).toEqual(['a', { items: ['b|'] }, 'c'])
  expect(show(run(open('a|', { items: ['b'] }, 'c'), deleteForward))).toEqual(['a', { items: ['|b'] }, 'c'])
  expect(show(run(open('a', { items: ['b|'] }, 'c'), deleteForward))).toEqual(['a', { items: ['b'] }, '|c'])
  // Empty lines go, but not the last one in a section.
  expect(show(run(open('a', { items: ['b'] }, '|', 'c'), backspace))).toEqual(['a', { items: ['b|'] }, 'c'])
  expect(show(run(open('a', { items: ['b', '|'] }, 'c'), deleteForward))).toEqual(['a', { items: ['b'] }, '|c'])
  expect(show(run(open('a', { items: ['b', '|'] }, 'c'), backspace))).toEqual(['a', { items: ['b|'] }, 'c'])
  // With nothing in it any more, nothing repeats.
  expect(show(run(open('a', { items: ['|'] }, 'c'), backspace))).toEqual(['a', '|', 'c'])
  // Page breaks go wherever they are.
  expect(show(run(open('a', { items: ['b', '---'] }, '|c'), backspace))).toEqual(['a', { items: ['b'] }, '|c'])
  expect(show(run(open('a', { items: ['---', 'b'] }, 'c'), moveTo(0, 1), deleteForward))).toEqual(['a|', { items: ['b'] }, 'c'])
})

test('deletes what is selected across sections', () => {
  expect(show(run(open('a[b', { items: ['c]d', 'e'] }, 'f'), backspace))).toEqual(['a|', { items: ['d', 'e'] }, 'f'])
  expect(show(run(open({ items: ['a', 'b[c'] }, 'd]e'), backspace))).toEqual([{ items: ['a', 'b|'] }, 'e'])
  expect(show(run(open('a[b', { items: ['c', 'd'] }, 'e]f'), backspace))).toEqual(['a|f'])
  expect(show(run(open('a', { items: ['[b', 'c]'] }, 'd'), backspace))).toEqual(['a', { items: ['|'] }, 'd'])
  expect(show(run(open('[a', { items: ['b'] }, 'c]'), backspace))).toEqual(['|'])
  expect(show(run(open('a', { items: ['[b'] }, 'c]d'), backspace))).toEqual(['a', '|d'])
  // Inside of one, it's like anywhere else.
  expect(show(run(open({ items: ['a[b', '---', 'c]d'] }, ''), backspace))).toEqual([{ items: ['a|d'] }, ''])
  expect(show(run(open({ items: ['a[b', [['c', 'd]']], 'e'] }, ''), backspace))).toEqual([{ items: ['a|', 'e'] }, ''])
})

test('objects in sections', () => {
  const state = open('a', { items: ['<image square>', 'b'] }, 'c')
  expect(show(run(state, pick(), backspace))).toEqual(['a', { items: ['|b'] }, 'c'])
  expect(show(run(state, pick(), nudgeObject(5, 5)))).toEqual(['a', { items: ['[<image square>]', 'b'] }, 'c'])
  // The only thing in a section takes it along.
  expect(show(run(open('a', { items: ['<image>'] }, 'c'), pick(), backspace))).toEqual(['a', '|c'])
  const inside = open('<image>', 'a', { items: ['b'] }, '')
  expect(show(run(inside, pick(), moveInText(toPosition(inside.doc, BODY, { paragraph: 1, offset: 0 }))))).toEqual([
    'a',
    { items: ['[<image>]', 'b'] },
    '',
  ])
  // An object belongs to the text below it. At the end of a section, that would be the next entry.
  expect(show(run(open('a|', { items: ['b', '<image square>'] }, ''), type('x')))).toEqual(['ax|', { items: ['b', '<image square>', ''] }, ''])
})

test('page breaks in sections', () => {
  expect(show(run(open({ items: ['a|b'] }, ''), insertPageBreak))).toEqual([{ items: ['a', '---', '|b'] }, ''])
  expect(show(run(open('a', { items: ['|b'] }, ''), insertPageBreak))).toEqual(['a', { items: ['---', '|b'] }, ''])
})

test('entries have numbers', () => {
  const state = run(open({ items: ['|'] }, ''), insertField('entry-number'), type('. '), insertVariable('items.name'))
  expect(show(state)).toEqual([{ items: ['<entry-number>. {items.name}|'] }, ''])
  // Outside, they would always be the first.
  expect(show(run(state, moveTo(1, 0), insertField('entry-number')))).toEqual([{ items: ['<entry-number>. {items.name}'] }, '1|'])
  expect(settingsOf(state).inputs).toEqual(inputs)
})
