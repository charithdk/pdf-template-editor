import { expect, test } from 'vitest'
import * as conditions from '../src/editor/conditions.js'
import { usableInputs } from '../src/editor/inputs.js'
import { insertTable, insertVariable } from '../src/editor/insert.js'
import { insertLineBreak, insertText, splitParagraph } from '../src/editor/typing.js'
import * as typing from '../src/editor/typing.js'
import { toggle } from '../src/editor/format.js'
import { toggleHeadingRow } from '../src/editor/tables.js'
import type { Condition, Input } from '../src/types.js'
import { any, bodyOf, moveTo, open, openWith, pick, run, select, show, type, when } from './notation.js'

const { conditionTargets, setCondition, comparisonsFor, wordsFor, describeCondition } = conditions
const backspace = any(typing.backspace)
const targetsOf = (state: ReturnType<typeof open>) => conditionTargets(state).targets.map(({ kind, count }) => [kind, count])
const likelyIn = (state: ReturnType<typeof open>) => conditionTargets(state).likely

/** Sets the condition of all test documents for what people most likely mean, or for another part. */
const setFor = (state: ReturnType<typeof open>, target = likelyIn(state)) => run(state, setCondition(target, when))

test('finds everything around the cursor that can have a condition', () => {
  expect(targetsOf(open('a|b'))).toEqual([['blocks', 1]])
  expect(targetsOf(open('a[b', 'c', 'd]e'))).toEqual([['text', 3], ['blocks', 3]])
  // Selecting all of a paragraph means the paragraph.
  expect(targetsOf(open('[ab]'))).toEqual([['blocks', 1]])
  expect(targetsOf(open({ items: ['a|'] }, ''))).toEqual([['blocks', 1], ['section', 1]])
  const cell = open([['a|', 'b'], ['c', 'd']], '')
  expect(targetsOf(cell)).toEqual([['blocks', 1], ['rows', 1], ['table', 1]])
  expect(likelyIn(cell)).toBe(1)
  expect(targetsOf(open([['[a', 'b'], ['c', 'd]']], ''))).toEqual([['rows', 2], ['table', 1]])
  expect(targetsOf(open('<rectangle: a|>', ''))).toEqual([['blocks', 1], ['object', 1]])
  expect(targetsOf(run(open('a', '<image>', 'b'), pick()))).toEqual([['object', 1]])
  expect(targetsOf(run(open('a<pic>b'), pick()))).toEqual([['object', 1], ['blocks', 1]])
})

test('sets conditions', () => {
  expect(show(setFor(open('a', 'b|', 'c')))).toEqual(['a', '? b|', 'c'])
  expect(show(setFor(open('a[b]c')))).toEqual(['a«b»c'])
  expect(show(setFor(open('a[b', 'c]d')))).toEqual(['a«b»', '«c»d'])
  expect(show(setFor(open('a[b', 'c]d'), 1))).toEqual(['? ab', '? cd'])
  expect(show(setFor(run(open('a<pic>b'), pick())))).toEqual(['a«<pic>»b'])
  expect(bodyOf(setFor(run(open('a', '<image square>', 'b'), pick())))[1]).toMatchObject({ type: 'image', when })
  expect(bodyOf(setFor(open([['a|']], '')))[0]).toMatchObject({ rows: [{ when }] })
  expect(bodyOf(setFor(open([['a|']], ''), 2))[0]).toMatchObject({ when })
  expect(bodyOf(setFor(open({ items: ['a|'] }, ''), 1))[0]).toMatchObject({ type: 'section', when })
  // With the cursor in a piece of text, it's about all of that piece.
  const piece = open('a«bc»d')
  for (const offset of [1, 2, 3]) {
    const { targets, likely } = conditionTargets(run(piece, moveTo(0, offset)))
    expect(targets[likely]).toMatchObject({ kind: 'text', count: 1, when })
  }
  expect(targetsOf(run(piece, moveTo(0, 0)))).toEqual([['blocks', 1]])
  expect(show(run(piece, moveTo(0, 2), setCondition(0, null)))).toEqual(['ab|cd'])
  // Several with different conditions have none in common.
  const [text, blocks] = conditionTargets(open('? a[b', 'c]')).targets
  expect(text).toEqual({ kind: 'text', count: 2, lists: [], when: null })
  expect(blocks).toEqual({ kind: 'blocks', count: 2, lists: [] })
})

test('conditions only check what there is', () => {
  const tea: Condition = { all: [{ input: 'items.name', is: 'equal-to', value: 'Tea' }] }
  expect(show(run(open('a|'), setCondition(0, tea)))).toEqual(['a|'])
  const repeating = open({ items: ['a|'] }, '')
  expect(conditionTargets(repeating).targets.map(({ lists }) => lists)).toEqual([['items'], ['items']])
  expect(bodyOf(run(repeating, setCondition(1, tea)))[0]).toMatchObject({ when: tea })
  expect(bodyOf(run(repeating, setCondition(1, { all: [{ input: 'items.name', is: 'yes' }] })))[0]).not.toHaveProperty('when')
  expect(bodyOf(run(repeating, setCondition(1, { all: [{ input: 'items.unit_price', is: 'at-least', value: 'x' }] })))[0]).not.toHaveProperty('when')
})

test('new text goes on without the condition of a piece', () => {
  const piece = open('a«bc»d')
  expect(show(run(piece, moveTo(0, 2), type('x')))).toEqual(['a«bx|c»d'])
  expect(show(run(piece, moveTo(0, 3), type('x')))).toEqual(['a«bc»x|d'])
  expect(show(run(piece, moveTo(0, 1), type('x')))).toEqual(['ax|«bc»d'])
  expect(show(run(piece, moveTo(0, 2), insertVariable('customer.name')))).toEqual(['a«b{customer.name}|c»d'])
  expect(show(run(piece, moveTo(0, 3), insertVariable('customer.name')))).toEqual(['a«bc»{customer.name}|d'])
  expect(show(run(piece, moveTo(0, 2), splitParagraph, type('x')))).toEqual(['a«b»', '«x|c»d'])
  expect(show(run(open('«ab»'), moveTo(0, 2), splitParagraph, type('x')))).toEqual(['«ab»', 'x|'])
  expect(show(run(open('«ab»'), moveTo(0, 2), insertLineBreak, insertText('x')))).toEqual(['«ab»\nx|'])
  // Deleted text leaves its look for what comes next, but not its condition.
  expect(bodyOf(run(open('[«ab»]'), toggle('bold'), backspace, type('x')))).toEqual([
    { type: 'paragraph', content: [{ text: 'x', bold: true }] },
  ])
})

test('paragraphs keep their condition when they are split and joined', () => {
  expect(show(run(open('? a|b', 'c'), splitParagraph))).toEqual(['? a', '? |b', 'c'])
  // On an empty line at the end, Enter goes on without the condition.
  expect(show(run(open('? a|', 'c'), splitParagraph, splitParagraph))).toEqual(['? a', '|', 'c'])
  expect(show(run(open('? a', '? |', '? b'), splitParagraph))).toEqual(['? a', '? ', '? |', '? b'])
  expect(show(run(open('a', '? |b'), backspace))).toEqual(['a|b'])
  // A table that takes the place of a line gets its condition.
  expect(bodyOf(run(open('? |', 'b'), insertTable(1, 1)))[0]).toMatchObject({ type: 'table', when })
})

test('the inputs and comparisons to choose from', () => {
  const inputs: Input[] = [
    { name: 'paid', type: 'boolean' },
    { name: 'orders', type: 'list', fields: [{ name: 'day', type: 'date' }, { name: 'items', type: 'list', fields: [{ name: 'price', type: 'number' }] }] },
  ]
  const names = (lists: string[]) => usableInputs(inputs, lists).map(({ name }) => name)
  expect(names([])).toEqual(['paid', 'orders'])
  expect(names(['orders'])).toEqual(['paid', 'orders', 'orders.day', 'orders.items'])
  expect(names(['orders', 'orders.items'])).toEqual(['paid', 'orders', 'orders.day', 'orders.items', 'orders.items.price'])
  expect(comparisonsFor('boolean')).toEqual(['given', 'missing', 'yes', 'no'])
  expect(comparisonsFor('list')).toEqual(['given', 'missing'])
  expect(comparisonsFor('text')).toEqual(['given', 'missing', 'equal-to', 'not-equal-to'])
  expect(wordsFor('more-than', 'date')).toBe('is after')
  const all: Condition = { all: [{ input: 'orders', is: 'given' }, { input: 'orders.day', is: 'at-least', value: '2026-12-24' }] }
  expect(describeCondition(all, inputs)).toBe('orders has entries and orders.day is on or after 2026-12-24')
  const any: Condition = { any: [{ input: 'paid', is: 'no' }, { input: 'gone', is: 'equal-to', value: 'x' }] }
  expect(describeCondition(any, inputs)).toBe('paid is no or gone is “x”')
  // Heading rows can have conditions, too, but only about what is there once.
  const heading = run(openWith({ inputs }, [['a|'], ['b']], ''), toggleHeadingRow)
  expect(conditionTargets(run(heading, select(0, 0, 1))).targets.map(({ lists }) => lists)).toEqual([[], [], []])
})
