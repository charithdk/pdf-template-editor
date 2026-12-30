import type { EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { Assets } from '../src/assets.js'
import { setCondition } from '../src/editor/conditions.js'
import { fontsIn } from '../src/fonts.js'
import { hintsFor, type Hints } from '../src/editor/hints.js'
import { Layout } from '../src/editor/layout.js'
import { BODY, partsOf, storyStart } from '../src/editor/places.js'
import { setRepeat } from '../src/editor/repeating.js'
import { Engine } from '../src/engine.js'
import type { Block, Condition, Input, TemplateDocument } from '../src/types.js'
import { blankDocument } from '../src/blank.js'
import { bodyOf, moveTo, open, openDocument, openWith, paragraph, run, when } from './notation.js'
import { frame, pdfDocument, pdfPage, text } from './pdf.js'

const inputs: Input[] = [
  { name: 'customer.name', type: 'text' },
  { name: 'total', type: 'number' },
  { name: 'stamp', type: 'image' },
  {
    name: 'orders',
    type: 'list',
    fields: [
      { name: 'number', type: 'number' },
      { name: 'items', type: 'list', fields: [{ name: 'name', type: 'text' }] },
    ],
  },
]

const assets = new Assets()
await assets.need(fontsIn(blankDocument()))
const engine = await Engine.start(assets, { withPdfs: false })

function hintsOn({ doc }: EditorState, page = 0, scale = 4 / 3): Hints {
  return hintsFor(page, new Layout(engine, doc, false), doc, 841.9, scale)
}

/** What stands beside the text, from the top to the bottom. */
const names = (hints: Hints) =>
  hints.marks.map(({ name, title }) => {
    const { repeat, condition } = name ?? {}
    return name ? [repeat && `↻ ${repeat}`, condition].filter(Boolean).join(' ') : `(${title})`
  })

test('knows the parts that repeat or have a condition', () => {
  const state = open('a', { items: ['b', '? c', [['d', 'e']], '<rectangle: f>'] }, '«g»h', '? <pic>')
  const parts = partsOf(state.doc, BODY).map(({ node, pos, paragraphs, objects, isInBox }) => {
    expect(state.doc.nodeAt(storyStart(state.doc, BODY) + pos)).toBe(node)
    return [node.type.name, ...paragraphs, ...objects, isInBox]
  })
  expect(parts).toEqual([
    ['section', 1, 6, 0, 1, false],
    ['paragraph', 2, 3, 0, 0, false],
    ['text', 6, 7, 1, 1, false],
    ['paragraph', 7, 8, 1, 1, false],
  ])
})

test('has no marks for what is on every page of a PDF', () => {
  const state = openDocument(pdfDocument(pdfPage([frame([text('a', 50)]), frame([text('b', 700)], { repeat: true })])))
  expect(partsOf(state.doc, BODY)).toEqual([])
})

test('marks what repeats and what has a condition', () => {
  const state = openWith({ inputs }, 'a', { orders: ['b', '? c', { 'orders.items': ['d', 'e'] }] }, '? f', '? g', 'h«i»')
  const { marks, ...others } = hintsOn(state)
  expect(names({ marks, ...others })).toEqual([
    '(Shown only if customer.name is there)',
    '↻ orders',
    'if customer.name is there',
    '↻ orders.items',
    // Neighbours with the same condition share a line.
    'if customer.name is there',
  ])
  const [text, orders, c, items, f] = marks
  expect(text!.isText && text!.boxes).toHaveLength(1)
  expect(orders!.title).toBe('Repeats for each entry of orders')
  expect([f!.first, f!.last]).toEqual([3, 4])
  // The lines of what is inside are closer to the text.
  const [outer, first, second, last] = [orders, c, items, f].map((mark) => mark!.boxes[0]!)
  expect(outer![0]).toBeCloseTo(first![0] - 4.5)
  expect(first![0]).toBeCloseTo(second![0])
  expect(last![0]).toBeCloseTo(first![0])
  const [top, bottom] = [outer![1], outer![1] + outer![3]]
  expect(top).toBeLessThan(first![1])
  expect(bottom).toBeCloseTo(second![1] + second![3])
  expect(last![1]).toBeGreaterThanOrEqual(bottom)
  // Names stand left of all lines, and never on each other.
  const boxes = marks.flatMap(({ name }) => (name ? [name.box] : []))
  boxes.forEach(([x, y, width, height], i) => {
    expect(x + width).toBeLessThan(outer![0] + 4.6)
    for (const other of boxes.slice(i + 1)) expect(other[1]).toBeGreaterThanOrEqual(y + height * 0.9)
  })
})

test('names that start at the same height stand below each other', () => {
  const state = openWith({ inputs }, { orders: [{ 'orders.items': ['? a', 'b', 'c', 'd'] }] }, 'e')
  const hints = hintsOn(state)
  const { marks } = hints
  expect(names(hints)).toEqual(['↻ orders', '↻ orders.items', 'if customer.name is there'])
  const [first, second, third] = marks.map((mark) => mark.name!.box)
  expect(second![1]).toBeCloseTo(first![1] + first![3])
  expect(third![1]).toBeCloseTo(second![1] + second![3])
  expect(new Set(marks.map((mark) => Math.round(mark.boxes[0]![0]))).size).toBe(3)
})

test('marks rows, and only with a line what is in a cell', () => {
  const cells = [['a', 'b'], ['c', 'd'], ['e', '? f'], ['? g', 'h']]
  const state = run(openWith({ inputs }, cells, 'i'), moveTo(2, 0), setRepeat(0, 'orders'), moveTo(4, 0), setRepeat(0, 'orders'))
  const hints = hintsOn(state)
  const { marks } = hints
  // Rows that repeat together share a line.
  expect(names(hints)).toEqual([
    '↻ orders',
    '(Shown only if customer.name is there)',
    '(Shown only if customer.name is there)',
  ])
  expect(marks[0]).toMatchObject({ first: 0, last: 1, isRepeat: true })
  const [rows, right, left] = marks.map(({ boxes }) => boxes[0]!)
  expect(rows![3]).toBeGreaterThan(30)
  expect(right![0]).toBeGreaterThan(200)
  expect(left![0]).toBeGreaterThan(rows![0])
})

test('a condition of what repeats names its fields in short', () => {
  const body = (condition: Condition): Block[] => [
    { type: 'section', repeat: 'orders', when: condition, content: [paragraph('a')] },
  ]
  const state = openDocument({
    ...blankDocument(),
    inputs,
    body: body({ any: [{ input: 'orders.number', is: 'more-than', value: 5 }, { input: 'total', is: 'less-than', value: 7 }] }),
  })
  const hints = hintsOn(state)
  const [mark] = hints.marks
  expect(names(hints)).toEqual(['↻ orders if number is more than 5 or total is less than 7'])
  expect(mark!.title).toBe('Repeats for each entry of orders, only if orders.number is more than 5 or total is less than 7')
})

test('objects with a place of their own get an outline', () => {
  const state = run(open('a', '<rectangle square>', '<image>', 'b'))
  const document = { ...blankDocument(), inputs, body: bodyOf(state) }
  const [, shape, image] = document.body as [Block, Block, Block]
  const conditional = [shape, image].map((block) => ({ ...block, when })) as Block[]
  document.body = [paragraph('a'), ...conditional.map((block) => (block.type === 'image' ? { ...block, variable: 'stamp', source: undefined } : block)) as Block[], paragraph('b')]
  const hints = hintsOn(openDocument(JSON.parse(JSON.stringify(document))))
  expect(hints.conditional).toHaveLength(1)
  expect(hints.conditional[0]!.slice(2)).toEqual([100, 50])
  // One that is in line with the text has a line, like a paragraph.
  expect(names(hints)).toEqual(['if customer.name is there'])
  // Only the shape would be invisible otherwise, but not an image that isn't there yet.
  expect(hints.outlines).toEqual(hints.conditional)
})

test('says which header and footer a page has', () => {
  const document = { ...blankDocument(), header: [paragraph('a')] }
  expect(hintsOn(openDocument(document)).edges).toMatchObject([
    { name: 'header', label: 'Header', help: 'double-click to edit' },
    { name: 'footer', label: 'Footer', help: 'double-click to write here' },
  ])
  // The text only fills one page, but people can edit what the others will have.
  const { doc } = openDocument({ ...document, firstPage: { footer: [paragraph('b')] } })
  const layout = new Layout(engine, doc, false)
  layout.setExtraPages(1)
  expect(layout.pageCount).toBe(2)
  const [first, second] = [0, 1].map((page) => hintsFor(page, layout, doc, 841.9, 1))
  expect(first!.edges.map(({ label }) => label)).toEqual(['Header of the first page', 'Footer of the first page'])
  expect(first!.note).toBeUndefined()
  expect(second!.edges.map(({ label }) => label)).toEqual(['Header of the other pages', 'Footer of the other pages'])
  expect(second!.note).toContain('only here to show its header and footer')
  layout.setExtraPages(0)
  expect(layout.pageCount).toBe(1)
})

test('says which pages have an even number', () => {
  const labels = (document: Partial<TemplateDocument>) => {
    const { doc } = openDocument({ ...blankDocument(), evenPages: {}, ...document })
    const layout = new Layout(engine, doc, false)
    layout.setExtraPages(2)
    return [0, 1, 2].map((page) => hintsFor(page, layout, doc, 841.9, 1).edges.map(({ label }) => label.replace(/^.* of the /, '')))
  }
  const [odd, even, first] = ['odd', 'even', 'first'].map((name) => Array<string>(2).fill(`${name} page${name === 'first' ? '' : 's'}`))
  expect(labels({})).toEqual([odd, even, odd])
  expect(labels({ firstPage: {} })).toEqual([first, even, odd])
  // That depends on what is printed there.
  expect(labels({ pageNumbers: { start: 4 } })).toEqual([even, odd, even])
  expect(labels({ pageNumbers: { start: 0 }, firstPage: {} })).toEqual([first, odd, even])
})

test('goes on on the next page', () => {
  const state = openWith({ inputs }, 'a', { orders: [`${'word '.repeat(900)}`, 'b'] }, 'c')
  const [first, second] = [hintsOn(state, 0), hintsOn(state, 1)]
  expect(names(first)).toEqual(['↻ orders'])
  expect(names(second)).toEqual(['↻ orders'])
  const [above, below] = [first, second].map(({ marks }) => marks[0]!.boxes[0]!)
  expect(above![3]).toBeGreaterThan(500)
  expect(below![1]).toBeCloseTo(72, 0)
})

test('a target for each condition', () => {
  const state = run(open('a', '[b', 'c]', 'd'), setCondition(0, when))
  const { marks } = hintsOn(state)
  expect(marks).toHaveLength(1)
  expect(marks[0]).toMatchObject({ story: BODY, first: 0, last: 1, isRepeat: false })
})
