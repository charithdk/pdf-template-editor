import type { EditorState } from 'prosemirror-state'
import { beforeAll, expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import { Layout } from '../src/editor/layout.js'
import { readingOrder, type Reading } from '../src/editor/reading.js'
import { changeAt } from '../src/editor/repairs.js'
import { nodes } from '../src/editor/schema.js'
import type { Engine } from '../src/engine.js'
import { createTemplate, type Placement } from '../src/generate.js'
import { open, run, show, type Text } from './notation.js'
import * as opened from './opened.js'

let engine: Engine
beforeAll(async () => {
  ;({ engine } = await opened.open(await createTemplate(blankDocument())))
})

const layoutOf = ({ doc }: EditorState) => new Layout(engine, doc, false)
const order = (state: EditorState, page = 0) => readingOrder(state.doc, layoutOf(state), page)
const say = ({ kind, text, isSkipped }: Reading) => `${isSkipped ? 'skipped ' : ''}${kind}${text && `: ${text}`}`
const read = (state: EditorState, page?: number) => order(state, page).map(say)

/** Where the images and shapes are on the first page, whatever their order. */
function places(state: EditorState): number[][] {
  const { layers } = layoutOf(state).page(0)
  const round = (value: number) => Math.round(value * 10) / 10
  return layers[1].objects.map(({ x, y, width }) => [x, y, width].map(round)).sort(([a], [b]) => a! - b!)
}

/** Changes the places of objects, one after the other. */
function place(state: EditorState, ...placements: Partial<Placement & { width: number }>[]): EditorState {
  const found: number[] = []
  state.doc.descendants((node, pos) => void (node.attrs.placement && found.push(pos)))
  return run(
    state,
    ...placements.map(({ width = 100, ...change }, i) => {
      const { placement } = state.doc.nodeAt(found[i]!)!.attrs
      return changeAt(found[i]!, { width, placement: { ...placement, ...change } })
    }),
  )
}

/** Reads the only image or shape with this text at another time. */
function move(state: EditorState, text: string, direction: 'earlier' | 'later'): EditorState {
  return run(state, order(state).find((reading) => reading.text === text)![direction]!)
}

test('reads a page from the top to the bottom', () => {
  const state = open(
    'title: Your order',
    'Dear {customer.name}, this is <pic> and <field: checkbox tea>  Tea',
    '* An entry',
    '',
    '<pic>',
    [['Tea', '3'], ['Cake\nwith cream', '{items.unit_price}']],
    '<barcode: 1{customer.name}>',
    'Your name',
    '<form-field: text name>',
    '<ellipse front: Sale / until Friday>',
    'The end',
    '---',
    'Another page',
  )
  expect(read(state)).toEqual([
    'heading: Your order',
    'text: Dear {customer.name}, this is and [Tea] Tea',
    'entry: An entry',
    'image',
    'table: Tea, 3, Cake with cream, {items.unit_price}',
    'barcode: 1{customer.name}',
    'text: Your name',
    'field: Your name',
    'shape: Sale until Friday',
    'text: The end',
  ])
  expect(read(state, 1)).toEqual(['text: Another page'])
})

test('reads the question together with each of its answers', () => {
  const state = open(
    'Do you sail?  <field: radio sails = yes> Yes  <field: radio sails = no> No',
    'Fee  <field: radio fee = 1>',
    '<field: text note>',
  )
  expect(read(state)).toEqual([
    'text: Do you sail? [Do you sail? yes] Yes [Do you sail? no] No',
    'text: Fee [Fee: 1]',
    // Without a label, there's only the name.
    'text: [note]',
  ])
})

test('reads tables that only put things next to each other cell by cell', () => {
  const state = open([['Tea', '3'], ['', 'Cake']], 'End')
  const table = state.doc.child(1).firstChild!
  const start = state.doc.child(0).nodeSize + 1
  expect(read(state)).toEqual(['table: Tea, 3, Cake', 'text: End'])
  const next = run(state, changeAt(start, { layout: true }))
  expect(read(next)).toEqual(['text: Tea', 'text: 3', 'text: Cake', 'text: End'])
  const [tea] = order(next)
  expect(next.doc.nodeAt(tea!.from)!.type).toBe(nodes.table_cell)
  expect(table.nodeSize).toBeGreaterThan(tea!.to - tea!.from)
})

test('says what is skipped, and what nobody has described', () => {
  const state = open('<image>', '<pic>', '<pic> <pic>', '<rectangle front>', '<image square>', 'End')
  const all: number[] = []
  state.doc.descendants((node, pos) => void ('decorative' in node.attrs && all.push(pos)))
  const next = run(state, ...all.slice(1, 3).map((pos) => changeAt(pos, { decorative: true })))
  expect(read(next)).toEqual(['image', 'skipped image', 'image', 'skipped shape', 'image', 'text: End'])
  const described = run(state, changeAt(all[0]!, { alt: [{ text: 'By ' }, { variable: 'customer.name' }] }))
  expect(read(described)[0]).toBe('image: By {customer.name}')
  // What is skipped is never read, neither earlier nor later.
  expect(order(next).filter(({ earlier, later }) => earlier ?? later)).toMatchObject([{ kind: 'image', isSkipped: false }])
})

test('a paragraph can go on on the next page', () => {
  const long = 'Many words. '.repeat(600).trim()
  const state = open('First', long, 'Last')
  const isLong = (text: string) => text.startsWith('text: Many words.') && text.endsWith('…') && text.length < 310
  const pages = [0, 1].map((page) => read(state, page))
  expect(pages.map((texts) => texts.map((text) => (isLong(text) ? 'long' : text)))).toEqual([['text: First', 'long'], ['long', 'text: Last']])
})

const three: Text[] = ['One', '<image square>', 'Two', '<ellipse front: Sale>', 'Three', 'Four']

test('something can be read at another time and stays in its place', () => {
  const state = place(open(...three), { x: 200, y: 30 }, { x: 50, y: 80 })
  expect(read(state)).toEqual(['text: One', 'image', 'text: Two', 'shape: Sale', 'text: Three', 'text: Four'])
  const before = places(state)
  const earlier = move(state, 'Sale', 'earlier')
  expect(show(earlier)).toEqual(['One', '<image square>', '[<ellipse front: Sale>]', 'Two', 'Three', 'Four'])
  expect(places(earlier)).toEqual(before)
  const first = move(move(earlier, 'Sale', 'earlier'), 'Sale', 'earlier')
  expect(show(first)).toEqual(['[<ellipse front: Sale>]', 'One', '<image square>', 'Two', 'Three', 'Four'])
  expect(places(first)).toEqual(before)
  expect(order(first)[0]!.earlier).toBe(undefined)
  // And back again.
  let last = first
  for (let i = 0; i < 4; i++) last = move(last, 'Sale', 'later')
  expect(show(last)).toEqual(['One', '<image square>', 'Two', 'Three', '[<ellipse front: Sale>]', 'Four'])
  expect(places(last)).toEqual(before)
  // The last paragraph has nothing behind it that the shape could belong to.
  expect(order(last).find(({ text }) => text === 'Sale')!.later).toBe(undefined)
})

test('text above an object cannot flow around it', () => {
  const state = place(open(...three), { x: 200, y: 5 }, { x: 50, y: 80 })
  const canMove = (state: EditorState) => order(state).flatMap(({ kind, earlier, later }) => (kind === 'image' ? [!!earlier, !!later] : []))
  expect(canMove(state)).toEqual([true, false])
  const lower = place(state, { y: 60 })
  expect(canMove(lower)).toEqual([true, true])
  const image = order(lower).find(({ kind }) => kind === 'image')!
  const later = run(lower, image.later!)
  expect(show(later)).toEqual(['One', 'Two', '[<image square>]', '<ellipse front: Sale>', 'Three', 'Four'])
  expect(places(later)).toEqual(places(lower))
})

test('what has its place on the page keeps it there', () => {
  const state = place(open(...three), { x: 200, y: 300, origin: 'page' }, { x: 50, y: 80 })
  const later = run(state, order(state).find(({ kind }) => kind === 'image')!.later!)
  expect(show(later)).toEqual(['One', 'Two', '[<image square>]', '<ellipse front: Sale>', 'Three', 'Four'])
  expect(places(later)).toEqual(places(state))
  expect(later.selection.$from.nodeAfter!.attrs.placement).toMatchObject({ y: 300, origin: 'page' })
})

test('nothing leaves its page, or what repeats', () => {
  const state = place(open('One', '---', '<ellipse front: Sale>', 'Two', { items: ['<ellipse front: Tea>', '{items.name}'] }, 'Three'), {}, { x: 150 })
  const canMove = (text: string) => {
    const { earlier, later } = order(state, 1).find((reading) => reading.text === text)!
    return [!!earlier, !!later]
  }
  expect(read(state, 1)).toEqual(['shape: Sale', 'text: Two', 'shape: Tea', 'text: {items.name}', 'text: Three'])
  expect([canMove('Sale'), canMove('Tea')]).toEqual([[false, false], [false, false]])
})
