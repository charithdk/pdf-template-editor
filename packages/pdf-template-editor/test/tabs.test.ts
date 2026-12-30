import type { Command, EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { toggle } from '../src/editor/format.js'
import { FOOTER, HEADER, isEmpty } from '../src/editor/places.js'
import { fromNode, toNode } from '../src/editor/schema.js'
import { describeText } from '../src/editor/snapshot.js'
import { dropUnusedTabs, goToSlot, setAlign, tab } from '../src/editor/tabs.js'
import type { Align, Block, Paragraph, TemplateDocument } from '../src/types.js'
import { open, openDocument, paragraph, run, show, type } from './notation.js'

const aligned = (align: Align, text: string): Paragraph => ({ ...paragraph(text), align })

/** Starts editing a header with these lines. */
const inHeader = (...lines: (string | Block)[]): EditorState =>
  openDocument({
    ...blankDocument(),
    header: lines.map((line) => (typeof line === 'string' ? paragraph(line) : line)),
    body: [paragraph('body')],
  })

const headerOf = (state: EditorState) => show(state, 0)
const alignmentsOf = (state: EditorState) => fromNode(state.doc).header!.map((block) => (block as Paragraph).align)

const drop: Command = (state, dispatch) => {
  const { tr } = state
  dropUnusedTabs(tr, HEADER)
  dispatch?.(tr)
  return true
}

test('Tab goes to the middle and the end of a line in a header', () => {
  const state = run(inHeader('|'), type('a'), tab(1), type('b'), tab(1), type('c'))
  expect(headerOf(state)).toEqual(['a\tb\tc|'])
  // After that comes the next line. If there's none, the cursor stays.
  expect(headerOf(run(state, tab(1)))).toEqual(['a\tb\tc|'])
  expect(headerOf(run(inHeader('a\tb\tc|', 'd\te'), tab(1)))).toEqual(['a\tb\tc', 'd|\te'])
  expect(headerOf(run(inHeader('a\tb\tc|\n\td'), tab(1), tab(1), tab(1)))).toEqual(['a\tb\tc\n\td\t|'])

  expect(headerOf(run(state, tab(-1)))).toEqual(['a\tb|\tc'])
  expect(headerOf(run(state, tab(-1), tab(-1)))).toEqual(['a|\tb\tc'])
  expect(headerOf(run(state, tab(-1), tab(-1), tab(-1)))).toEqual(['a|\tb\tc'])
  expect(headerOf(run(inHeader('a\tb', 'c|'), tab(-1)))).toEqual(['a\tb|', 'c'])
  expect(headerOf(run(inHeader('a\tb\nc|'), tab(-1)))).toEqual(['a\tb|\nc'])
})

test('Tab takes along what is behind the cursor', () => {
  expect(headerOf(run(inHeader('ab|cd'), tab(1)))).toEqual(['ab\t|cd'])
  expect(headerOf(run(inHeader('ab|cd'), tab(1), tab(1)))).toEqual(['ab\t\t|cd'])
  expect(headerOf(run(inHeader('ab|cd\tef'), tab(1)))).toEqual(['ab\t|cd\tef'])
  // There is no place for more.
  expect(headerOf(run(inHeader('ab|cd\tef\tgh'), tab(1)))).toEqual(['abcd\tef|\tgh'])
  // A selection stays as it is.
  expect(headerOf(run(inHeader('a[b]c'), tab(1), type('d')))).toEqual(['abc\td|'])
  expect(headerOf(run(inHeader('a\tb[\tc]'), tab(-1), type('d')))).toEqual(['ad|\tb\tc'])
})

test('text that is in the middle or at the end stays there when something comes beside it', () => {
  const state = inHeader(aligned('center', 'ab|'))
  const end = run(state, tab(1))
  expect([headerOf(end), alignmentsOf(end)]).toEqual([['\tab\t|'], [undefined]])
  const start = run(state, tab(-1))
  expect([headerOf(start), alignmentsOf(start)]).toEqual([['|\tab'], [undefined]])
  expect(headerOf(run(state, goToSlot(2)))).toEqual(['\tab\t|'])
  expect(headerOf(run(inHeader(aligned('center', 'a|b')), tab(1)))).toEqual(['\ta\t|b'])
  expect(headerOf(run(inHeader(aligned('end', 'ab|')), tab(-1)))).toEqual(['\t|\tab'])
  expect(headerOf(run(inHeader(aligned('end', 'ab|')), goToSlot(0)))).toEqual(['|\t\tab'])
  expect(headerOf(run(inHeader(aligned('justify', 'ab|')), goToSlot(2)))).toEqual(['ab\t\t|'])
  // Without anything in it, the line starts anew.
  expect(headerOf(run(inHeader(aligned('end', '|')), goToSlot(0), type('a'), drop))).toEqual(['a|'])
  // Other lines of the paragraph are still in the middle.
  const lines = run(inHeader(aligned('center', 'ab|\ncd')), tab(-1))
  expect([headerOf(lines), alignmentsOf(lines)]).toEqual([['|\tab\ncd'], ['center']])
})

test('on a line with tabs, alignment moves the text to another place', () => {
  const align = (state: EditorState) => describeText(state).format.align
  const state = inHeader('a|b\tcd')
  expect(align(state)).toBe('start')
  const centered = run(state, setAlign('center'))
  expect([headerOf(centered), align(centered), alignmentsOf(centered)]).toEqual([['cd\ta|b'], 'center', [undefined]])
  const atEnd = run(centered, setAlign('end'))
  expect([headerOf(atEnd), align(atEnd)]).toEqual([['cd\t\ta|b'], 'end'])
  expect(headerOf(run(atEnd, setAlign('center')))).toEqual(['cd\ta|b'])
  expect(headerOf(run(atEnd, setAlign('justify')))).toEqual(['a|b\t\tcd'])
  expect(headerOf(run(inHeader('\ta|b'), setAlign('start')))).toEqual(['a|b'])
  // Here, the alignment would put it somewhere else.
  expect(headerOf(run(inHeader(aligned('center', 'a\n\tb|')), setAlign('start')))).toEqual(['a\nb|\t'])

  // What is selected stays selected. Gaps don't count.
  const selected = run(inHeader('[\tab]\tcd'), setAlign('end'))
  expect([headerOf(selected), selected.selection.content().content.textBetween(0, 4)]).toEqual([['\tcd\tab'], 'ab'])
  const several = inHeader('a[b\tc]d')
  expect(align(several)).toBeUndefined()
  expect(headerOf(run(several, setAlign('end')))).toEqual(['ab\tcd'])

  // Without tabs, it's the alignment of the paragraph.
  const usual = run(inHeader('a|b'), setAlign('center'))
  expect([headerOf(usual), align(usual), alignmentsOf(usual)]).toEqual([['a|b'], 'center', ['center']])
})

test('tabs that lead to nothing go again', () => {
  const lines = ['ab\t\t', '\t', '\tcd\t', aligned('center', 'a\t\t\nb\t\tc\t')]
  expect(headerOf(run(inHeader(...lines), drop))).toEqual(['ab', '', '\tcd', 'a\t\nb\t\tc'])
  const { doc } = inHeader('\t\t', '')
  expect([isEmpty(doc, HEADER), isEmpty(inHeader('\ta').doc, HEADER), isEmpty(doc, FOOTER)]).toEqual([true, false, true])
})

test('the gap looks like the text before it, but has no line under it', () => {
  const state = run(inHeader('|'), toggle('bold'), toggle('underline'), type('a'), tab(1), type('b'))
  expect((fromNode(state.doc).header![0] as Paragraph).content).toEqual([
    { text: 'a', bold: true, underline: true },
    { text: '\tb', bold: true },
  ])
  // What was switched on for the next letters counts, too.
  const empty = run(inHeader('|'), toggle('bold'), goToSlot(1), type('a'))
  expect((fromNode(empty.doc).header![0] as Paragraph).content).toEqual([{ text: '\ta', bold: true }])
})

test('lists and text boxes in a header have no such places', () => {
  expect(headerOf(run(inHeader('* a|b'), tab(1)))).toEqual(['  * a|b'])
  expect(run(inHeader('* a|b'), goToSlot(1)).doc.textContent).toBe('abbody')
  const box: Block = { type: 'shape', shape: 'rectangle', width: 100, height: 50, content: [paragraph('a|b')] }
  expect(headerOf(run(inHeader(box), tab(1)))).toEqual(['<rectangle: a\t|b>', 'headerFooter: '])
  expect(alignmentsOf(run(inHeader('[a', 'b]'), setAlign('end')))).toEqual(['end', 'end'])
})

test('in the text of the page, Tab leaves a gap', () => {
  expect(show(run(open('a|b'), tab(1), type('c')))).toEqual(['a\tc|b'])
  expect(show(run(open('ab|'), tab(1), tab(-1)))).toEqual(['ab\t|'])
  // Lines of an exact height come from PDFs, where everything has its place.
  const document = { ...blankDocument(), body: [{ ...paragraph('a|b'), lineHeight: 14 }] }
  expect(show(run(openDocument(document), tab(1)))).toEqual(['a|b'])
})

test('before version 6, tabs were spaces', () => {
  const document = (version: TemplateDocument['version']): TemplateDocument => ({
    ...blankDocument(),
    version,
    header: [{ type: 'table', columns: [1], rows: [{ cells: [{ content: [paragraph('a\tb')] }] }] }],
    body: [{ type: 'paragraph', content: [{ text: 'a\t', bold: true }, { text: '\tb' }] }],
  })
  const texts = (version: TemplateDocument['version']) => toNode(document(version)).children.map((story) => story.textContent)
  expect(texts(5)).toEqual(['a b', 'a  b', ''])
  expect(texts(6)).toEqual(['a\tb', 'a\t\tb', ''])
  expect(fromNode(toNode(document(5)))).toMatchObject({ version: 6, body: [{ content: [{ text: 'a ', bold: true }, { text: ' b' }] }] })
})
