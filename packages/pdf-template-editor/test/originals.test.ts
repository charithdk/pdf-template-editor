import type { EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { setLook } from '../src/editor/format.js'
import { setFormat } from '../src/editor/paragraphs.js'
import { splitParagraph } from '../src/editor/typing.js'
import type { Paragraph } from '../src/types.js'
import { moveTo, openDocument, run, select, type } from './notation.js'
import { frame, pageIn, pdfDocument, pdfPage, text } from './pdf.js'

const letter = () => openDocument(pdfDocument(pdfPage([frame([text(['The first line', 'the second one', 'and the last'], 100)])])))

const paragraphs = (state: EditorState) => pageIn(state).frames![0]!.content as Paragraph[]

/** The text of the lines that stay where they are, with a `!` if they are written again there. */
function kept({ content = [], original }: Paragraph): string[] {
  const all = content.map((run) => ('text' in run ? run.text : '#')).join('')
  return (original?.lines ?? []).map(({ from, to, pieces }) => `${all.slice(from, to)}${pieces ? '' : '!'}`)
}

test('only the lines that somebody changes are written again', () => {
  const state = run(letter(), moveTo(0, 19), type('very '))
  const [paragraph] = paragraphs(state)
  expect(kept(paragraph!)).toEqual(['The first line ', 'and the last'])
  expect(paragraph!.original).toMatchObject({ y: 100, height: 36, lines: [{ from: 0, y: 109.6 }, { from: 35, to: 47, y: 133.6 }] })

  // Taking the change back brings back everything.
  const back = run(state, select(0, 19, 24), type(''))
  expect(kept(paragraphs(back)[0]!)).toEqual(['The first line ', 'the second one ', 'and the last'])
})

test('text at the end belongs to the last line', () => {
  expect(kept(paragraphs(run(letter(), moveTo(0, 42), type('!')))[0]!)).toEqual(['The first line ', 'the second one '])
})

test('lines stay the same if text in front of them goes', () => {
  expect(kept(paragraphs(run(letter(), select(0, 0, 15), type('')))[0]!)).toEqual(['the second one ', 'and the last'])
  // The beginning of what is left can look like what is gone.
  expect(kept(paragraphs(run(letter(), select(0, 0, 4), type('')))[0]!)).toEqual(['the second one ', 'and the last'])
})

test('text that looks different is written again in the same place', () => {
  const state = run(letter(), select(0, 4, 9), setLook({ bold: true }))
  expect(kept(paragraphs(state)[0]!)).toEqual(['The first line !', 'the second one ', 'and the last'])
})

test('a paragraph that is formatted in another way is laid out again', () => {
  expect(kept(paragraphs(run(letter(), moveTo(0, 0), setFormat({ align: 'center' })))[0]!)).toEqual([])
})

test('both halves of a paragraph keep their lines', () => {
  const [first, second] = paragraphs(run(letter(), moveTo(0, 19), splitParagraph))
  expect([kept(first!), kept(second!)]).toEqual([['The first line '], ['and the last']])
  // Only the first half is where the paragraph was. The other one belongs below it.
  expect(first!.original).toMatchObject({ y: 100, height: 36 })
  expect(second!.original).not.toHaveProperty('y')
})

test('page numbers stay in their lines', () => {
  const footer = text(['Page 1 of 3', 'Lantern Print Studio'], 700)
  const [first, last] = footer.original!.lines!
  // Each number is one letter here, like in every text of a template.
  footer.content = [{ text: 'Page ' }, { field: 'page-number' }, { text: ' of ' }, { field: 'page-count' }, { text: ' Lantern Print Studio' }]
  footer.original!.lines = [
    { ...first!, to: 12, numbers: [1, 3] },
    { ...last!, from: 12, to: 32 },
  ]
  const state = openDocument(pdfDocument(pdfPage([frame([footer], { repeat: true })])))
  const lines = (state: EditorState) => paragraphs(state)[0]!.original!.lines!
  expect(lines(state)).toEqual(footer.original!.lines)
  expect(lines(run(state, moveTo(0, 32), type(' Ltd')))).toEqual([footer.original!.lines[0]])
  // Another field in the same place isn't the same text.
  expect(kept(paragraphs(run(state, select(0, 5, 6), type('')))[0]!)).toEqual(['Lantern Print Studio'])
})
