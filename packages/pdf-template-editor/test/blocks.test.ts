import { history, undo } from 'prosemirror-history'
import { EditorState, NodeSelection, TextSelection, type Command } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { addPage, describePdfPage, joinBlocks, removeBlocks, removePage, setRepeated, splitBlock } from '../src/editor/blocks.js'
import { setFormat } from '../src/editor/paragraphs.js'
import { BODY, storyStart, toPosition } from '../src/editor/places.js'
import { repeatTargets, setRepeat } from '../src/editor/repeating.js'
import { nodes } from '../src/editor/schema.js'
import { backspace, splitParagraph } from '../src/editor/typing.js'
import type { Block, Paragraph, PdfFrame, PdfPage, PdfShape } from '../src/types.js'
import { any, inputs, moveTo, openDocument, pick, run, show, type } from './notation.js'
import { frame, pageIn, pdfDocument, pdfPage, table, text } from './pdf.js'

/** The text blocks of the first page: where they are, and their paragraphs. */
function blocksOf(state: EditorState): { place: number[]; lines: string[] }[] {
  return pageIn(state).frames!.map(({ x, y, width, height, content }) => {
    const lines = (content as Paragraph[]).map(({ content = [] }) => content.map((run) => ('text' in run ? run.text : '#')).join(''))
    return { place: [x, y, width, height], lines }
  })
}

/** Where the lines are on the page: from the left, from the top, and how many letters each has. */
function linesOf(state: EditorState): number[][] {
  return pageIn(state).frames!.flatMap(({ x, content }) => {
    const paragraphs = content as Paragraph[]
    return paragraphs.flatMap(({ original }) => (original?.lines ?? []).map((line) => [x + line.x, line.y, line.to - line.from]))
  })
}

type Spot = [paragraph: number, offset: number]

/** Selects from one paragraph of the page to another. */
function selectTo(from: Spot, to: Spot): Command {
  return (state, dispatch) => {
    const [start, end] = [from, to].map(([paragraph, offset]) => toPosition(state.doc, BODY, { paragraph, offset }))
    dispatch?.(state.tr.setSelection(TextSelection.create(state.doc, start!, end)))
    return true
  }
}

test('text blocks below each other become one, and everything stays where it is', () => {
  const frames = [
    frame([text(['One', 'more'], 100)]),
    frame([text('Two', 140), text('Three', 160, { spaceBefore: 8 })], { x: 60, width: 150 }),
    frame([text('Beside', 140)], { x: 300 }),
  ]
  const state = run(openDocument(pdfDocument(pdfPage(frames))), moveTo(0, 5))
  expect(describePdfPage(state)).toMatchObject({ blocks: 1, canJoin: true, canSplit: true })
  const next = run(state, joinBlocks)
  expect(blocksOf(next)).toEqual([
    { place: [50, 100, 200, 72], lines: ['One more', 'Two', 'Three'] },
    { place: [300, 140, 200, 12], lines: ['Beside'] },
  ])
  const [, two, three] = pageIn(next).frames![0]!.content
  expect(two).toMatchObject({ spaceBefore: 16, indent: { start: 10, end: 40 } })
  expect(three).toMatchObject({ spaceBefore: 8, indent: { start: 10, end: 40 } })
  expect(linesOf(next)).toEqual(linesOf(state))
  expect(show(next)).toEqual(['<page>', 'One m|ore', 'Two', 'Three', '<block>', 'Beside'])
})

test('several selected text blocks become one', () => {
  const frames = [frame([text('One', 100)]), frame([text('Three', 140)]), frame([text('Two', 120)])]
  // In the order in which they are on the page, also if the PDF has another one.
  const state = run(openDocument(pdfDocument(pdfPage(frames))), selectTo([0, 1], [2, 1]))
  expect(describePdfPage(state)).toMatchObject({ blocks: 3, canJoin: true })
  const next = run(state, joinBlocks)
  expect(blocksOf(next)).toEqual([{ place: [50, 100, 200, 52], lines: ['One', 'Two', 'Three'] }])
  const { $from, $to } = next.selection
  expect([$from.parent.textContent, $from.parentOffset, $to.parent.textContent, $to.parentOffset]).toEqual(['One', 1, 'Two', 1])
})

test('only text blocks below each other can be joined', () => {
  const canJoin = (...frames: PdfFrame[]) => joinBlocks(run(openDocument(pdfDocument(pdfPage(frames))), moveTo(0, 0)))
  const one = frame([text('One', 100)])
  expect(canJoin(one, frame([text('Two', 120)]))).toBe(true)
  // Lines have some air, which can overlap.
  expect(canJoin(one, frame([text('Two', 110)]))).toBe(true)
  expect(canJoin(one, frame([text('Two', 105)]))).toBe(false)
  expect(canJoin(one, frame([text('Two', 120)], { x: 260 }))).toBe(false)
  expect(canJoin(one, frame([text('Two', 120)], { repeat: true }))).toBe(false)
  expect(canJoin(one, frame([table(120, [{ height: 20, cells: [{ lines: ['a'], above: 4 }] }])]))).toBe(false)
  expect(canJoin(one)).toBe(false)
})

test('a text block is split where the cursor is', () => {
  const content = [text('One', 100), text(['Two', 'has three', 'lines'], 120, { spaceBefore: 8 }), text('Three', 156)]
  const state = openDocument(pdfDocument(pdfPage([frame(content)])))
  const split = (paragraph: number, offset: number) => run(state, moveTo(paragraph, offset), splitBlock)
  // At the end of a paragraph, and at the start of the next.
  const above = split(0, 3)
  const expected = [
    { place: [50, 100, 200, 12], lines: ['One'] },
    { place: [50, 120, 200, 48], lines: ['Two has three lines', 'Three'] },
  ]
  expect(blocksOf(above)).toEqual(expected)
  expect(blocksOf(split(1, 0))).toEqual(expected)
  expect(above.selection.$from.parent.textContent).toBe('One')
  expect(split(1, 0).selection.$from.parent.textContent).toBe('Two has three lines')
  expect(pageIn(above).frames![1]!.content[0]).not.toHaveProperty('spaceBefore')
  expect(linesOf(above)).toEqual(linesOf(state))
  // At the start of a line.
  const line = split(1, 4)
  expect(blocksOf(line)).toEqual([
    { place: [50, 100, 200, 32], lines: ['One', 'Two '] },
    { place: [50, 132, 200, 36], lines: ['has three lines', 'Three'] },
  ])
  expect(linesOf(line)).toEqual(linesOf(state))
  // In a line. That one is written again.
  const inside = split(1, 8)
  expect(blocksOf(inside).map((block) => block.lines)).toEqual([['One', 'Two has '], ['three lines', 'Three']])
  expect(linesOf(inside)).toEqual([[50, 109.6, 3], [50, 129.6, 4], [50, 153.6, 5], [50, 165.6, 5]])
  // The ends have nothing above or below them.
  expect(splitBlock(run(state, moveTo(0, 0)))).toBe(false)
  expect(splitBlock(run(state, moveTo(2, 5)))).toBe(false)
})

test('joining the halves gives the text block back', () => {
  const content = [text('One', 100), text(['Two', 'lines'], 120, { spaceBefore: 8 }), text('Three', 144)]
  const state = openDocument(pdfDocument(pdfPage([frame(content)])))
  for (const [paragraph, offset] of [[0, 3], [1, 0], [1, 9], [2, 0]] as const) {
    const back = run(state, moveTo(paragraph, offset), splitBlock, moveTo(0, 0), joinBlocks)
    expect(pageIn(back)).toEqual(pageIn(state))
  }
})

test('new paragraphs can be at the edge of a text block that is split', () => {
  const content = [text('One', 100), text('Two', 120, { spaceBefore: 8 })]
  const state = openDocument(pdfDocument(pdfPage([frame(content)])))
  // Behind the first paragraph: it's below a new one, which starts a bit above its end.
  const below = run(state, moveTo(0, 3), splitParagraph, type('New'), setFormat({ spaceBefore: 5 }), moveTo(0, 3), splitBlock)
  expect(blocksOf(below)).toEqual([
    { place: [50, 100, 200, 6], lines: ['One'] },
    { place: [50, 111, 200, 21], lines: ['New', 'Two'] },
  ])
  const above = run(state, moveTo(0, 3), splitParagraph, type('New'), splitBlock)
  expect(blocksOf(above)).toEqual([
    { place: [50, 100, 200, 12], lines: ['One', 'New'] },
    { place: [50, 120, 200, 12], lines: ['Two'] },
  ])
})

/** A page with a letterhead, some text and a line of page numbers. */
function letter(place: { repeat?: boolean } = {}) {
  const numbers: Paragraph = {
    ...text('Page 1 of 3', 770),
    content: [{ text: 'Page ' }, { field: 'page-number' }, { text: ' of ' }, { field: 'page-count' }],
  }
  const line = { ...numbers.original!.lines![0]!, numbers: [1, 3] as [number, number] }
  numbers.original = { ...numbers.original, lines: [line] }
  const frames = [frame([text('Letterhead', 30)], place), frame([text('Text', 100)]), frame([numbers], { repeat: true })]
  const line2: PdfShape = { pieces: [0], x: 50, y: 760, width: 200, height: 0.5 }
  const document = pdfDocument(pdfPage(frames, [line2]))
  return EditorState.create({ doc: openDocument(document).doc, plugins: [...openDocument(document).plugins, history()] })
}

const roomIn = (state: EditorState) => [pageIn(state).top, pageIn(state).bottom]

test('page numbers become text where they don’t count on', () => {
  const state = run(letter(), moveTo(2, 0))
  expect(describePdfPage(state)).toMatchObject({ isRepeated: true })
  const [, , same] = pageIn(run(state, setRepeated(false, [1, 3]))).frames!
  expect(same).not.toHaveProperty('repeat')
  const [paragraph] = same!.content as Paragraph[]
  expect(paragraph!.content).toEqual([{ text: 'Page 1 of 3' }])
  expect(paragraph!.original!.lines).toEqual([expect.objectContaining({ from: 0, to: 11, pieces: [expect.any(Number)] })])
  expect(paragraph!.original!.lines![0]).not.toHaveProperty('numbers')
  // The letters of the PDF show other numbers.
  const [, , other] = pageIn(run(state, setRepeated(false, [12, 13]))).frames!
  const [changed] = other!.content as Paragraph[]
  expect(changed!.content).toEqual([{ text: 'Page 12 of 13' }])
  expect(changed!.original!.lines![0]).toMatchObject({ from: 0, to: 13 })
  expect(changed!.original!.lines![0]).not.toHaveProperty('pieces')
})

test('text on further pages starts below what is repeated', () => {
  const state = letter()
  expect(roomIn(state)).toEqual([40, 760])
  // 30 points below the letterhead at the most.
  const withHeader = run(state, moveTo(0, 0), setRepeated(true, [1, 1]))
  expect(roomIn(withHeader)).toEqual([72, 770])
  expect(roomIn(run(withHeader, undo))).toEqual([40, 760])
  // Typing somewhere else changes nothing.
  expect(roomIn(run(withHeader, moveTo(1, 0), type('x')))).toEqual([72, 770])
  expect(roomIn(run(withHeader, setRepeated(false, [1, 1])))).toEqual([30, 770])
  // However it's deleted.
  expect(roomIn(run(withHeader, removeBlocks))).toEqual([80, 770])
  const without = run(withHeader, selectTo([0, 0], [1, 4]), any(backspace))
  expect(show(without)).toEqual(['<page>', '|', '<block>', 'Page <page-number> of <page-count>'])
})

test('without anything that is repeated, text on further pages has the usual margins', () => {
  const state = run(letter(), moveTo(2, 0), removeBlocks)
  expect(show(state)).toEqual(['<page>', 'Letterhead', '<block>', 'Text|'])
  expect(roomIn(state)).toEqual([30, 764])
})

test('lines and pictures can be repeated too', () => {
  const state = run(letter(), (state, dispatch) => {
    let line = 0
    state.doc.descendants((node, pos) => void (node.type === nodes.pdf_shape && (line = pos)))
    dispatch?.(state.tr.setSelection(NodeSelection.create(state.doc, line)))
    return true
  })
  expect(show(state)).toContain('[<part>]')
  expect(describePdfPage(state)).toMatchObject({ part: 'line', blocks: 0, isRepeated: false, canJoin: false, canSplit: false })
  const next = run(state, setRepeated(true, [1, 1]))
  expect(pageIn(next).shapes).toMatchObject([{ repeat: true }])
  expect(roomIn(next)).toEqual([30, 760])
})

test('empty pages go before and after a page of a PDF', () => {
  const page = pdfPage([frame([text('One', 100)])])
  const text2 = { type: 'paragraph' as const, content: [{ text: 'Text' }] }
  const only = run(openDocument(pdfDocument(page)), moveTo(0, 0))
  expect(show(run(only, addPage(-1)))).toEqual(['|', '<page>', 'One'])
  expect(show(run(only, addPage(1)))).toEqual(['<page>', 'One', '|'])
  // Text beside it stays on its page.
  const between = run(openDocument(pdfDocument(text2, page, text2)), moveTo(1, 0))
  expect(show(run(between, addPage(-1)))).toEqual(['Text', '---', '|', '<page>', 'One', 'Text'])
  expect(show(run(between, addPage(1)))).toEqual(['Text', '<page>', 'One', '|', '---', 'Text'])
  expect(addPage(1)(run(between, moveTo(0, 0)))).toBe(false)
})

test('empty pages beside one that repeats', () => {
  const page = pdfPage([frame([text('One', 100)])])
  const section = (content: Block[]): Block => ({ type: 'section', repeat: 'items', content })
  const openPages = (...body: Block[]) => openDocument({ ...pdfDocument(...body), inputs })
  const only = run(openPages(section([page])), moveTo(0, 0))
  // There's no empty paragraph after it, which would be on a page of its own.
  expect(show(run(only, type('A')))).toEqual([{ items: ['<page>', 'A|One'] }])
  expect(describePdfPage(only)).toMatchObject({ isFirst: true, isLast: true })
  expect(show(run(only, addPage(1)))).toEqual([{ items: ['<page>', 'One', '|'] }, ''])
  expect(show(run(only, addPage(1, true)))).toEqual([{ items: ['<page>', 'One'] }, '|'])
  expect(show(run(only, addPage(-1)))).toEqual([{ items: ['|', '<page>', 'One'] }])
  expect(show(run(only, addPage(-1, true)))).toEqual(['|', { items: ['<page>', 'One'] }])
  // Between the pages of two lists, nothing else is needed. Text stays on its page.
  const a = { type: 'paragraph' as const, content: [{ text: 'a' }] }
  const several = run(openPages(section([page, pdfPage([], [], 1)]), section([page]), a), moveTo(0, 0))
  expect(describePdfPage(several)).toMatchObject({ isFirst: true, isLast: false })
  const last = run(several, moveTo(1, 0))
  expect(show(run(last, addPage(-1, true))).slice(1)).toEqual(['|', { items: ['<page>', 'One'] }, 'a'])
  expect(show(run(last, addPage(1, true))).slice(2)).toEqual(['|', '---', 'a'])
})

test('what is selected on a page without text stays so when it repeats', () => {
  const open = (page: PdfPage) => openDocument({ ...pdfDocument(page), inputs })
  const box = { type: 'shape', shape: 'rectangle', width: 50, height: 20, placement: { wrap: 'front', x: 9, y: 9 } } as const
  const repeated = run(open({ ...pdfPage([]), objects: [box] }), pick('rectangle'), setRepeat(0, 'items'))
  expect(repeated.selection).toMatchObject({ node: { attrs: { width: 50 } } })
  // Now it's the section around the page that can repeat for something else.
  expect(repeatTargets(repeated).targets.map(({ kind, repeat }) => [kind, repeat])).toEqual([['section', 'items']])
  const selectPage: Command = (state, dispatch) => {
    dispatch?.(state.tr.setSelection(NodeSelection.create(state.doc, storyStart(state.doc, BODY))))
    return true
  }
  expect(show(run(open(pdfPage([])), selectPage, setRepeat(0, 'items')))).toEqual([{ items: ['[<page>]'] }])
})

test('a page of a PDF is deleted with everything on it', () => {
  const [one, two] = [pdfPage([frame([text('One', 100)])]), pdfPage([], [], 1)]
  const state = run(openDocument(pdfDocument(one, two)), moveTo(0, 0))
  const next = run(state, removePage)
  expect(show(next)).toEqual(['[<page>]'])
  expect(show(run(next, removePage))).toEqual(['|'])
  // A section with nothing else in it goes along.
  const repeated = pdfDocument({ type: 'paragraph' }, { type: 'section', repeat: 'items', content: [one] })
  expect(show(run(openDocument({ ...repeated, inputs }), moveTo(1, 0), removePage))).toEqual(['|'])
})
