import { expect, test } from 'vitest'
import * as format from '../src/editor/format.js'
import * as paragraphs from '../src/editor/paragraphs.js'
import { selectStory } from '../src/editor/select.js'
import { tab } from '../src/editor/tabs.js'
import { splitParagraph } from '../src/editor/typing.js'
import type { ListItem, Paragraph } from '../src/types.js'
import { bodyOf, moveTo, open, paragraph, run, show, type } from './notation.js'

const { setLook, sharedLook, toggle } = format
const { changeIndent, setFormat, setStyle, sharedFormat, toggleList } = paragraphs
const contentOf = (state: ReturnType<typeof open>, i = 0) => (bodyOf(state)[i] as Paragraph).content
const listsOf = (state: ReturnType<typeof open>) => bodyOf(state).map((block) => (block as Paragraph).list)

test('bold follows the style of the paragraph', () => {
  const state = open('title: a[bc]d')
  expect(sharedLook(state).bold).toBe(true)
  const off = run(state, toggle('bold'))
  expect(sharedLook(off).bold).toBe(false)
  expect(contentOf(off)).toEqual([{ text: 'a' }, { text: 'bc', bold: false }, { text: 'd' }])
  expect(bodyOf(run(off, toggle('bold')))).toEqual([paragraph('title: abcd')])
})

test('only knows the look that all of the selected text has', () => {
  const state = run(open('a[b', 'title: c]d'))
  expect(sharedLook(state)).toMatchObject({ font: 'Carlito', italic: false, highlight: null })
  expect(sharedLook(state)).not.toHaveProperty('size')
  expect(sharedLook(state)).not.toHaveProperty('bold')
  // Mixed text becomes bold first.
  expect(sharedLook(run(state, toggle('bold'))).bold).toBe(true)
})

test('fonts, sizes and colours', () => {
  const state = run(open('a[bc]d'), setLook({ font: 'Caladea', size: 20, color: '#FF0000', highlight: '#FFFF00' }))
  expect(contentOf(state)![1]).toEqual({ text: 'bc', font: 'Caladea', size: 20, color: '#FF0000', highlight: '#FFFF00' })
  const back = run(state, setLook({ font: 'Carlito', size: 11, color: '#000000', highlight: null }))
  expect(contentOf(back)).toEqual([{ text: 'abcd' }])
  // Without a selection, it's for what is typed next.
  const typed = run(open('ab|'), setLook({ size: 8 }), format.togglePosition('superscript'), type('x'))
  expect(contentOf(typed)).toEqual([{ text: 'ab' }, { text: 'x', size: 8, position: 'superscript' }])
})

test('larger and smaller text', () => {
  const state = run(open('[ab]'), format.changeSize(1))
  expect(sharedLook(state).size).toBe(12)
  expect(sharedLook(run(state, format.changeSize(-1), format.changeSize(-1))).size).toBe(10)
  expect(sharedLook(run(state, setLook({ size: 72 }), format.changeSize(1))).size).toBe(84)
  expect(sharedLook(run(state, setLook({ size: 1 }), format.changeSize(-1))).size).toBe(1)
  expect(contentOf(run(state, format.changeSize(-1)))).toEqual([{ text: 'ab' }])
})

test('clears formatting, but not links', () => {
  const look = { bold: true, link: 'https://example.com', size: 30 }
  const state = run(open('title: a[bc]d'), setLook(look), setFormat({ align: 'center' }))
  expect(contentOf(run(state, format.clearFormatting))![1]).toEqual({ text: 'bc', link: 'https://example.com' })
  expect(bodyOf(run(state, format.clearFormatting))[0]).toMatchObject({ style: 'title', align: 'center' })
  const whole = run(open('title: |ab'), setFormat({ align: 'center' }), format.clearFormatting)
  expect(bodyOf(whole)).toEqual([paragraph('ab')])
})

test('links', () => {
  const look = { color: '#0563C1', underline: true }
  const linked = run(open('a[bc]d'), format.setLink('https://example.com'))
  expect(contentOf(linked)![1]).toEqual({ text: 'bc', link: 'https://example.com', ...look })
  // The cursor is enough to change or remove all of it.
  const inside = run(linked, moveTo(0, 2))
  expect(format.linkRange(inside)).toMatchObject({ address: 'https://example.com' })
  expect(contentOf(run(inside, format.setLink('mailto:a@b.example')))![1]).toMatchObject({ text: 'bc', link: 'mailto:a@b.example' })
  expect(contentOf(run(inside, format.setLink(null)))).toEqual([{ text: 'abcd' }])
  // Another address doesn't change how a link looks.
  const other = run(open('a[bc]d'), setLook({ link: 'https://example.com', color: '#C00000' }), format.setLink('https://example.org'))
  expect(contentOf(other)![1]).toEqual({ text: 'bc', link: 'https://example.org', color: '#C00000' })
  const inserted = run(open('a|d'), format.setLink('mailto:a@b.example'))
  expect(contentOf(inserted)![1]).toEqual({ text: 'a@b.example', link: 'mailto:a@b.example', ...look })
  // What is typed after it isn't part of it.
  expect(contentOf(run(inserted, type('x')))![2]).toEqual({ text: 'xd' })
})

test('typed addresses become links', () => {
  const typed = (text: string) => {
    const state = run(open('|'), type(text))
    const command = format.linkTyped(state, state.selection.head)
    return command ? contentOf(run(state, command)) : undefined
  }
  expect(typed('See www.example.com/a.')).toEqual([
    { text: 'See ' },
    { text: 'www.example.com/a', link: 'https://www.example.com/a', color: '#0563C1', underline: true },
    { text: '.' },
  ])
  expect(typed('(ada@mail.example)')![1]).toMatchObject({ link: 'mailto:ada@mail.example' })
  expect(typed('http://x.example')![0]).toMatchObject({ link: 'http://x.example' })
  expect(typed('and/or')).toBeUndefined()
})

test('a style takes the place of what was set by hand', () => {
  const state = run(open('[abcd]'), setLook({ size: 30, highlight: '#FFFF00' }), setFormat({ align: 'end' }), setStyle('title'))
  expect(bodyOf(state)).toEqual([{ type: 'paragraph', style: 'title', content: [{ text: 'abcd', highlight: '#FFFF00' }] }])
  // A single bold word stays.
  const word = run(open('ab [cd] efgh'), toggle('bold'), setStyle('heading1'))
  expect(contentOf(word)).toHaveLength(1)
  const italic = run(open('ab [cd] efgh'), toggle('italic'), setStyle('heading1'))
  expect(contentOf(italic)![1]).toEqual({ text: 'cd', italic: true })
})

test('formats that the style already has are not stored', () => {
  const centered = run(open('a[b', 'c]d'), setFormat({ align: 'center', lineSpacing: 2 }))
  expect(bodyOf(centered)).toMatchObject([{ align: 'center', lineSpacing: 2 }, { align: 'center' }])
  expect(sharedFormat(centered)).toMatchObject({ align: 'center', lineSpacing: 2, spaceAfter: 8, style: 'normal' })
  expect(bodyOf(run(centered, setFormat({ align: 'start', lineSpacing: 1.08 })))).toEqual([paragraph('ab'), paragraph('cd')])
  expect(bodyOf(run(centered, paragraphs.resetFormat))).toEqual([paragraph('ab'), paragraph('cd')])
  expect(sharedFormat(open('[a', 'heading1: b]'))).toEqual({ align: 'start', lineSpacing: 1.08, indent: { start: 0, end: 0, firstLine: 0 }, list: null })
})

test('indents go in steps', () => {
  const indentOf = (state: ReturnType<typeof open>) => (bodyOf(state)[0] as Paragraph).indent
  const state = run(open('ab|'), changeIndent(1), changeIndent(1))
  expect(indentOf(state)).toEqual({ start: 72, end: 0, firstLine: 0 })
  expect(indentOf(run(state, setFormat({ indent: { start: 50, end: 0, firstLine: 0 } }), changeIndent(1)))).toMatchObject({ start: 72 })
  expect(indentOf(run(state, setFormat({ indent: { start: 50, end: 0, firstLine: 0 } }), changeIndent(-1)))).toMatchObject({ start: 36 })
  expect(indentOf(run(state, changeIndent(-1), changeIndent(-1), changeIndent(-1)))).toBeUndefined()
  // In the middle of a line, Tab makes a gap.
  const gap = run(open('a|b'), tab(1), tab(-1))
  expect([show(gap), indentOf(gap)]).toEqual([['a\t|b'], undefined])
})

test('changing one of the three indents leaves the others alone', () => {
  const state = run(open('ab', '|cd'), tab(1), selectStory)
  expect(sharedFormat(state).indent).toEqual({ start: 0, end: 0 })
  const changed = run(state, setFormat({ indent: { start: 20 } }))
  expect(sharedFormat(changed).indent).toEqual({ start: 20, end: 0 })
  expect(bodyOf(changed)).toMatchObject([{ indent: { start: 20, firstLine: 0 } }, { indent: { start: 20, firstLine: 36 } }])
})

test('lists', () => {
  const state = run(open('a[b', 'c]d'), toggleList('number'))
  expect(show(run(state, changeIndent(1)))).toEqual(['  1. ab', '  1. cd'])
  expect(show(run(state, toggleList('bullet')))).toEqual(['* ab', '* cd'])
  expect(show(run(state, toggleList('number')))).toEqual(['ab', 'cd'])
  expect(show(run(open('* ab|'), tab(1), tab(1), tab(-1)))).toEqual(['  * ab|'])
})

test('knows what the entries of a list have in common', () => {
  const listIn = (...texts: string[]) => sharedFormat(open(...texts)).list
  expect(listIn('1. a[b', '1. c]d')).toEqual({ type: 'number', level: 0, label: '1.' })
  expect(listIn('* a[b', '  * c]d')).toEqual({ type: 'bullet' })
  expect(listIn('* a[b', '1. c]d')).toEqual({ level: 0 })
  expect(listIn('* a[b', 'c]d')).toBeUndefined()
  expect(listIn('a[b', 'c]d')).toBeNull()
})

test('labels are the same in the whole list', () => {
  const state = run(open('1. a', '  1. b', '1. c|', 'd', '1. e'), paragraphs.setListLabel('number', 'A)'))
  expect(listsOf(state)).toEqual<(ListItem | undefined)[]>([
    { type: 'number', level: 0, label: 'A)' },
    { type: 'number', level: 1 },
    { type: 'number', level: 0, label: 'A)' },
    undefined,
    { type: 'number', level: 0 },
  ])
  // On another level, an entry has the usual label again.
  expect(listsOf(run(state, changeIndent(1)))[2]).toEqual({ type: 'number', level: 1 })
  const nested = run(open('1. a', '1. b|'), paragraphs.setListLabel('number', '1.1.'), changeIndent(1), splitParagraph)
  expect(listsOf(nested)[2]).toEqual({ type: 'number', level: 1, label: '1.1.' })
  expect(listsOf(run(open('1. a', 'b', '1. c|'), paragraphs.setListStart('continue')))[2]).toEqual({
    type: 'number',
    level: 0,
    start: 'continue',
  })
})
