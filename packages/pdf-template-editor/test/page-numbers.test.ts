import type { Command, EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { blankDocument } from '../src/blank.js'
import {
  describeNumbers,
  numberLooks,
  placeNumbers,
  removeNumbers,
  setNumberLook,
  setNumberOnFirst,
  setNumbersMirrored,
  type NumberChoice,
  type NumberLook,
  type NumberPlace,
} from '../src/editor/page-numbers.js'
import { fromNode } from '../src/editor/schema.js'
import type { Align, Block, Inline, Paragraph, TemplateDocument } from '../src/types.js'
import { openDocument, run, show } from './notation.js'

const footerStyle = 'headerFooter'

/** `#` is the number of the page, and `$` that of all pages. */
function line(text: string, align?: Align, style = footerStyle): Paragraph {
  const content = text.split(/([#$])/).filter(Boolean).map((part): Inline => {
    return part === '#' ? { field: 'page-number' } : part === '$' ? { field: 'page-count' } : { text: part }
  })
  return { type: 'paragraph', style, ...(align && { align }), ...(content.length > 0 && { content }) }
}

const edit = (document: Partial<TemplateDocument>): EditorState =>
  openDocument({ ...blankDocument(), body: [line('body', undefined, 'normal')], ...document })

const stories = {
  header: 'header',
  footer: 'footer',
  firstHeader: 'first_header',
  firstFooter: 'first_footer',
  evenHeader: 'even_header',
  evenFooter: 'even_footer',
}

/** The lines of a header or footer, with their alignment. If there's none like this, there's nothing. */
function linesOf(state: EditorState, story: keyof typeof stories): string[] | undefined {
  const index = state.doc.children.findIndex(({ type }) => type.name === stories[story])
  if (index < 0) return undefined
  const lines = show(state, index) as string[]
  const { header, footer, firstPage, evenPages } = fromNode(state.doc)
  const blocks = {
    header,
    footer,
    firstHeader: firstPage?.header,
    firstFooter: firstPage?.footer,
    evenHeader: evenPages?.header,
    evenFooter: evenPages?.footer,
  }[story]!
  return (blocks as Paragraph[]).map(({ align }, i) => {
    const text = lines[i]!.replace('|', '').replace(/^headerFooter: /, '')
    return `${align ? `${align}: ` : ''}${text.replaceAll('<page-number>', '#').replaceAll('<page-count>', '$')}`
  })
}

const place = (
  kind: NumberPlace['kind'],
  side: NumberPlace['side'],
  look: NumberLook = 0,
  { isOnFirst = true, isMirrored = false }: Partial<NumberChoice> = {},
): Command => placeNumbers({ kind, side }, { look, isOnFirst, isMirrored })

test('shows page numbers in the language of the document', () => {
  expect(numberLooks('en-US')).toEqual(['1', '1 / 3', 'Page 1', 'Page 1 of 3'])
  expect(numberLooks('de')).toEqual(['1', '1 / 3', 'Seite 1', 'Seite 1 von 3'])
  expect(numberLooks('ja')).toEqual(['1', '1 / 3', '1 ページ', '1 / 3 ページ'])
  expect(numberLooks('zh-Hant-TW')).toEqual(['1', '1 / 3', '第 1 頁', '第 1 頁，共 3 頁'])
  expect(numberLooks('zh-CN')[2]).toBe('第 1 页')
  expect(numberLooks('hu').slice(2)).toEqual(['1. oldal', '1. oldal, összesen 3'])
  // Words that aren't known can't be offered.
  expect(numberLooks('eo')).toEqual(['1', '1 / 3'])
})

test('adds page numbers at one of six places', () => {
  const blank = edit({})
  expect(linesOf(run(blank, place('footer', 'center', 3)), 'footer')).toEqual(['center: Page # of $'])
  expect(linesOf(run(blank, place('footer', 'left')), 'footer')).toEqual(['#'])
  expect(linesOf(run(blank, place('header', 'right', 1)), 'header')).toEqual(['end: # / $'])
  const state = run(blank, place('header', 'right', 1))
  expect(describeNumbers(state.doc)).toEqual({ look: 1, place: { kind: 'header', side: 'right' }, isOnFirst: true, isMirrored: false })
  expect(describeNumbers(blank.doc)).toBeUndefined()
  // An empty line that somebody left there isn't needed.
  expect(linesOf(run(edit({ footer: [line('')] }), place('footer', 'right')), 'footer')).toEqual(['end: #'])
})

test('page numbers go beside other text if there is room', () => {
  const footer = [line('Lantern Works', 'center')]
  expect(linesOf(run(edit({ footer }), place('footer', 'right')), 'footer')).toEqual(['\tLantern Works\t#'])
  expect(linesOf(run(edit({ footer }), place('footer', 'left')), 'footer')).toEqual(['#\tLantern Works'])
  // The place is taken.
  expect(linesOf(run(edit({ footer }), place('footer', 'center')), 'footer')).toEqual(['center: Lantern Works', 'center: #'])
  // The last line of a footer and the first one of a header are closest to the edge.
  const lines = [line('one'), line('two')]
  expect(linesOf(run(edit({ footer: lines }), place('footer', 'right')), 'footer')).toEqual(['one', 'two\t\t#'])
  expect(linesOf(run(edit({ header: lines }), place('header', 'right')), 'header')).toEqual(['one\t\t#', 'two'])
  expect(linesOf(run(edit({ header: lines }), place('header', 'left')), 'header')).toEqual(['#', 'one', 'two'])
  // Titles, lists and lines that are nearly full have none.
  const title = [line('Lantern Works', undefined, 'title')]
  expect(linesOf(run(edit({ header: title }), place('header', 'right')), 'header')).toEqual(['end: #', 'title: Lantern Works'])
  const long = [line('Lantern Works, 12 Harbour Street, Port Ellen, telephone 0123 456789, lantern-works.example', 'center')]
  expect(linesOf(run(edit({ footer: long }), place('footer', 'right', 3)), 'footer')).toHaveLength(2)
})

test('page numbers look like the text beside them', () => {
  const text = { text: 'Lantern Works', bold: true, font: 'Arimo', size: 8, color: '#123456' }
  const state = run(edit({ footer: [{ type: 'paragraph', content: [text] }] }), place('footer', 'right'))
  const [block] = fromNode(state.doc).footer as Paragraph[]
  expect(block!.content!.at(-1)).toEqual({ field: 'page-number', font: 'Arimo', size: 8, color: '#123456' })
  // But not like a large name.
  const large = run(edit({ footer: [{ type: 'paragraph', content: [{ ...text, size: 20 }] }] }), place('footer', 'right'))
  expect((fromNode(large.doc).footer as Paragraph[])[0]!.content!.at(-1)).toEqual({ field: 'page-number' })
})

test('page numbers move with their look', () => {
  const footer: Block[] = [{ ...line('', 'center'), content: [{ text: 'page ', bold: true }, { field: 'page-number', bold: true }], spaceBefore: 6 }]
  const state = run(edit({ header: [line('Lantern Works', undefined, 'title')], footer }), place('header', 'right', 1))
  expect([linesOf(state, 'header'), linesOf(state, 'footer')]).toEqual([['end: page #', 'title: Lantern Works'], []])
  expect((fromNode(state.doc).header as Paragraph[])[0]).toMatchObject({ spaceBefore: 6, content: [{ bold: true }, { bold: true }] })
  // What is on the line stays there.
  const shared = run(edit({ footer: [line('Care guide, page # of $', 'center')] }), place('footer', 'right'))
  expect(linesOf(shared, 'footer')).toEqual(['\tCare guide\tpage # of $'])
  expect(linesOf(run(shared, place('footer', 'left')), 'footer')).toEqual(['page # of $\tCare guide'])
  expect(linesOf(run(shared, place('header', 'left')), 'footer')).toEqual(['\tCare guide'])
})

test('taking page numbers away leaves nothing behind that belongs to them', () => {
  const after = (...lines: (string | Paragraph)[]) => {
    const footer = lines.map((text) => (typeof text === 'string' ? line(text) : text))
    return linesOf(run(edit({ footer }), removeNumbers), 'footer')
  }
  expect(after('Page # of $')).toEqual([])
  expect(after('one', '– # –', 'two')).toEqual(['one', 'two'])
  expect(after('one\t\tPage #')).toEqual(['one'])
  expect(after('\tone\tPage #')).toEqual(['\tone'])
  expect(after('Lantern Works · Page # · Confidential')).toEqual(['Lantern Works · Confidential'])
  expect(after('Page # – Confidential')).toEqual(['Confidential'])
  expect(after('Annex (page # of $)')).toEqual(['Annex'])
  expect(after('On page # you find more')).toEqual(['On you find more'])
  expect(after('one\nPage #\ntwo')).toEqual(['one\ntwo'])
  expect(after('one\nPage #')).toEqual(['one'])
  expect(after('Page #\none')).toEqual(['one'])
  expect(after('Seite #/$', 'Side # av $ ', '第 # 页，共 $ 页')).toEqual([])
  // This is no page number.
  expect(after('$ pages')).toEqual(['$ pages'])
  expect(removeNumbers(edit({ footer: [line('$ pages')] }))).toBe(false)
})

test('page numbers can be in tables', () => {
  const cell = (...content: Block[]) => ({ content: content as Paragraph[] })
  const footer: Block[] = [{ type: 'table', columns: [1, 1], rows: [{ cells: [cell(line('Confidential')), cell(line('Page # of $', 'end'))] }] }]
  const state = edit({ footer })
  expect(describeNumbers(state.doc)).toEqual({ look: 3, place: undefined, isOnFirst: true, isMirrored: false })
  const shown = (state: EditorState) => show(state, 2)
  expect(shown(run(state, setNumberLook(1)))).toEqual([[['headerFooter: Confidential', 'headerFooter: <page-number> / <page-count>']]])
  expect(shown(run(state, removeNumbers))).toEqual([[['headerFooter: Confidential', 'headerFooter: ']]])
  const moved = run(state, place('footer', 'center'))
  expect(shown(moved)).toEqual([[['headerFooter: Confidential', 'headerFooter: ']], 'headerFooter: Page <page-number> of <page-count>'])
})

test('page numbers change their look wherever they are', () => {
  const state = edit({ header: [line('Page #')], footer: [line('Care guide, page # of $', 'center')] })
  const plain = run(state, setNumberLook(1))
  expect([linesOf(plain, 'header'), linesOf(plain, 'footer')]).toEqual([['# / $'], ['center: Care guide, # / $']])
  // In a sentence, the first letter stays small.
  expect(linesOf(run(state, setNumberLook(2)), 'footer')).toEqual(['center: Care guide, page #'])
  expect(linesOf(run(edit({ language: 'de', footer: [line('Page # of $')] }), setNumberLook(3)), 'footer')).toEqual(['Seite # von $'])
  // Without words for this language, there's no such look.
  expect(linesOf(run(edit({ language: 'eo', footer: [line('Page #')] }), setNumberLook(3)), 'footer')).toEqual(['Page #'])
})

test('in languages from right to left, page numbers stay at their side', () => {
  const blank = edit({ language: 'ar' })
  const words = run(blank, place('footer', 'right', 3))
  // Such a line starts at the right.
  expect(linesOf(words, 'footer')).toEqual(['صفحة # من $'])
  expect(describeNumbers(words.doc)!.place).toEqual({ kind: 'footer', side: 'right' })
  const plain = run(words, setNumberLook(1))
  expect(linesOf(plain, 'footer')).toEqual(['end: # / $'])
  expect(describeNumbers(plain.doc)!.place).toEqual({ kind: 'footer', side: 'right' })
  expect(linesOf(run(plain, setNumberLook(3)), 'footer')).toEqual(['صفحة # من $'])
  const beside = run(edit({ language: 'ar', footer: [line('سري')] }), place('footer', 'left'))
  expect(linesOf(beside, 'footer')).toEqual(['سري\t\t#'])
  expect(describeNumbers(beside.doc)!.place).toEqual({ kind: 'footer', side: 'left' })
})

test('the first page can go without a number', () => {
  const header = [line('Lantern Works')]
  const state = run(edit({ header }), place('footer', 'center', 0, { isOnFirst: false }))
  expect([linesOf(state, 'header'), linesOf(state, 'footer')]).toEqual([['Lantern Works'], ['center: #']])
  expect([linesOf(state, 'firstHeader'), linesOf(state, 'firstFooter')]).toEqual([['Lantern Works'], []])
  expect(describeNumbers(state.doc)!.isOnFirst).toBe(false)
  // With the number, it's like all others again.
  const again = run(state, setNumberOnFirst(true))
  expect([fromNode(again.doc).firstPage, linesOf(again, 'footer')]).toEqual([undefined, ['center: #']])
  expect(fromNode(run(again, setNumberOnFirst(false)).doc)).toEqual(fromNode(state.doc))
  // Without any page numbers, it needs no header of its own either.
  expect(fromNode(run(state, removeNumbers).doc).firstPage).toBeUndefined()
})

test('a first page with a header of its own keeps it', () => {
  const firstPage = { header: [line('Welcome')], footer: [] }
  const state = run(edit({ footer: [line('Lantern Works')], firstPage }), place('footer', 'right'))
  expect([linesOf(state, 'footer'), linesOf(state, 'firstFooter')]).toEqual([['Lantern Works\t\t#'], ['end: #']])
  const without = run(state, setNumberOnFirst(false))
  expect([linesOf(without, 'footer'), linesOf(without, 'firstFooter')]).toEqual([['Lantern Works\t\t#'], []])
  const again = run(without, setNumberOnFirst(true))
  expect([linesOf(again, 'firstHeader'), linesOf(again, 'firstFooter')]).toEqual([['Welcome'], ['end: #']])
  const moved = run(without, place('header', 'left', 0, { isOnFirst: false }))
  expect([linesOf(moved, 'header'), linesOf(moved, 'firstHeader')]).toEqual([['#'], ['Welcome']])
  expect(fromNode(run(state, removeNumbers).doc).firstPage).toEqual(firstPage)
})

test('even pages can have their numbers at the other side', () => {
  const mirrored = { isMirrored: true }
  const footers = (state: EditorState) => [linesOf(state, 'footer'), linesOf(state, 'evenFooter')]
  const header = [line('Lantern Works')]
  const state = run(edit({ header, footer: [line('Care guide', 'center')] }), place('footer', 'right', 2, mirrored))
  expect(footers(state)).toEqual([['\tCare guide\tPage #'], ['Page #\tCare guide']])
  expect(linesOf(state, 'evenHeader')).toEqual(['Lantern Works'])
  expect(describeNumbers(state.doc)).toEqual({ look: 2, place: { kind: 'footer', side: 'right' }, isOnFirst: true, isMirrored: true })
  // They move and change together.
  expect(footers(run(state, place('footer', 'left', 2, mirrored)))).toEqual([['Page #\tCare guide'], ['\tCare guide\tPage #']])
  expect(footers(run(state, setNumberLook(1)))).toEqual([['\tCare guide\t# / $'], ['# / $\tCare guide']])
  // At the same side again, even pages don't need a header and footer of their own. In the middle, they never do.
  const same = run(state, setNumbersMirrored(false))
  expect(footers(same)).toEqual([['\tCare guide\tPage #'], undefined])
  expect(fromNode(run(same, setNumbersMirrored(true)).doc)).toEqual(fromNode(state.doc))
  expect(linesOf(run(state, place('header', 'center', 2, mirrored)), 'evenHeader')).toBeUndefined()
  expect(fromNode(run(state, removeNumbers).doc)).toEqual(fromNode(edit({ header, footer: [line('\tCare guide')] }).doc))
})

test('even pages with a header of their own keep it', () => {
  const evenPages = { header: [line('Chapter one')], footer: [] }
  const state = run(edit({ evenPages }), place('footer', 'right'))
  expect([linesOf(state, 'footer'), linesOf(state, 'evenFooter')]).toEqual([['end: #'], ['end: #']])
  const mirrored = run(state, setNumbersMirrored(true))
  expect([linesOf(mirrored, 'footer'), linesOf(mirrored, 'evenFooter')]).toEqual([['end: #'], ['#']])
  expect(fromNode(run(mirrored, setNumbersMirrored(false)).doc)).toEqual(fromNode(state.doc))
  expect(fromNode(run(mirrored, removeNumbers).doc).evenPages).toEqual(evenPages)
})

test('the first page has its number where its own number says', () => {
  const firstPage = { header: [line('Welcome')], footer: [] }
  const sides = (start: number, isOnFirst: boolean) => {
    const state = run(edit({ firstPage, pageNumbers: { start } }), place('footer', 'right', 0, { isMirrored: true, isOnFirst }))
    return [linesOf(state, 'firstFooter'), linesOf(state, 'evenFooter'), linesOf(state, 'footer')]
  }
  expect(sides(1, true)).toEqual([['end: #'], ['#'], ['end: #']])
  expect(sides(2, true)).toEqual([['#'], ['#'], ['end: #']])
  expect(sides(2, false)).toEqual([[], ['#'], ['end: #']])
  // Without its own header, it's one of the even pages.
  const state = run(edit({ pageNumbers: { start: 2 } }), place('footer', 'right', 0, { isMirrored: true, isOnFirst: false }))
  expect(linesOf(state, 'firstFooter')).toEqual([])
  expect(linesOf(run(state, setNumberOnFirst(true)), 'firstFooter')).toBeUndefined()
})
