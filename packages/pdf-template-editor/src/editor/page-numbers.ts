import { Fragment, type Attrs, type Mark, type Node, type ResolvedPos } from 'prosemirror-model'
import type { Command, Transaction } from 'prosemirror-state'
import type { PageField } from '../types.js'
import { addFirstPage, dropFirstPage } from './document.js'
import { sampleOf } from './inputs.js'
import { attrsFor, formatOf, type Styles } from './paragraphs.js'
import type { Span } from './paths.js'
import {
  blocksOf,
  BODY,
  FIRST_FOOTER,
  FIRST_HEADER,
  FOOTER,
  hasFirstPage,
  HEADER,
  isEmpty,
  isFloating,
  isHeader,
  stories,
  storyNode,
  storyStart,
  type Story,
} from './places.js'
import { marks, nodes, schema, type Settings } from './schema.js'
import { settingsOf } from './select.js'
import { alignments, dropUnusedTabs, reachSlot, slotAt, slotFor, slotLine, type Slot, type SlotLine } from './tabs.js'

// How people write page numbers

/**
 * What people write for the first of three pages in a language. What is in parentheses is only there together with the number
 * of all pages.
 */
const sentences: Record<string, string> = {
  af: 'Bladsy 1( van 3)',
  ar: 'صفحة 1( من 3)',
  az: 'Səhifə 1( / 3)',
  be: 'Старонка 1( з 3)',
  bg: 'Страница 1( от 3)',
  bn: 'পৃষ্ঠা 1( / 3)',
  bs: 'Stranica 1( od 3)',
  ca: 'Pàgina 1( de 3)',
  cs: 'Strana 1( z 3)',
  cy: 'Tudalen 1( o 3)',
  da: 'Side 1( af 3)',
  de: 'Seite 1( von 3)',
  el: 'Σελίδα 1( από 3)',
  en: 'Page 1( of 3)',
  es: 'Página 1( de 3)',
  et: 'Lehekülg 1( / 3)',
  fa: 'صفحه 1( از 3)',
  fi: 'Sivu 1( / 3)',
  fil: 'Pahina 1( ng 3)',
  fr: 'Page 1( sur 3)',
  ga: 'Leathanach 1( as 3)',
  gl: 'Páxina 1( de 3)',
  gu: 'પૃષ્ઠ 1( / 3)',
  he: 'עמוד 1( מתוך 3)',
  hi: 'पृष्ठ 1( / 3)',
  hr: 'Stranica 1( od 3)',
  hu: '1. oldal(, összesen 3)',
  hy: 'Էջ 1( / 3)',
  id: 'Halaman 1( dari 3)',
  is: 'Síða 1( af 3)',
  it: 'Pagina 1( di 3)',
  ja: '1( / 3) ページ',
  ka: 'გვერდი 1( / 3)',
  kk: 'Бет 1( / 3)',
  km: 'ទំព័រ 1( នៃ 3)',
  kn: 'ಪುಟ 1( / 3)',
  ko: '1( / 3) 페이지',
  lb: 'Säit 1( vun 3)',
  lt: '1 puslapis( iš 3)',
  lv: '1. lpp.( no 3)',
  mk: 'Страница 1( од 3)',
  ml: 'പേജ് 1( / 3)',
  mn: 'Хуудас 1( / 3)',
  mr: 'पृष्ठ 1( / 3)',
  ms: 'Halaman 1( daripada 3)',
  mt: 'Paġna 1( minn 3)',
  nb: 'Side 1( av 3)',
  ne: 'पृष्ठ 1( / 3)',
  nl: 'Pagina 1( van 3)',
  nn: 'Side 1( av 3)',
  no: 'Side 1( av 3)',
  pa: 'ਪੰਨਾ 1( / 3)',
  pl: 'Strona 1( z 3)',
  pt: 'Página 1( de 3)',
  ro: 'Pagina 1( din 3)',
  ru: 'Страница 1( из 3)',
  si: 'පිටුව 1( / 3)',
  sk: 'Strana 1( z 3)',
  sl: 'Stran 1( od 3)',
  sq: 'Faqja 1( nga 3)',
  sr: 'Страна 1( од 3)',
  'sr-latn': 'Strana 1( od 3)',
  sv: 'Sida 1( av 3)',
  sw: 'Ukurasa 1( / 3)',
  ta: 'பக்கம் 1( / 3)',
  te: 'పేజీ 1( / 3)',
  th: 'หน้า 1( จาก 3)',
  tr: 'Sayfa 1( / 3)',
  uk: 'Сторінка 1( з 3)',
  ur: 'صفحہ 1( / 3)',
  vi: 'Trang 1( / 3)',
  zh: '第 1 页(，共 3 页)',
  'zh-hant': '第 1 頁(，共 3 頁)',
  'zh-hk': '第 1 頁(，共 3 頁)',
  'zh-tw': '第 1 頁(，共 3 頁)',
  zu: 'Ikhasi 1( / 3)',
}

/** The sum of 1, if there's also the number of all pages, and 2, if there are words such as "Page". */
export type NumberLook = 0 | 1 | 2 | 3

/**
 * What page numbers can look like in a language, with the first of three pages as an example, in the order of their looks. If
 * the words aren't known, there are only two.
 */
export function numberLooks(language: string): string[] {
  const parts = language.toLowerCase().split('-')
  const tags = parts.map((_, i) => parts.slice(0, parts.length - i).join('-'))
  const sentence = tags.map((tag) => sentences[tag]).find(Boolean)
  const plain = ['1', '1 / 3']
  return sentence ? [...plain, sentence.replace(/\(.*\)/, ''), sentence.replace(/[()]/g, '')] : plain
}

/** Stand for the fields with the number of the page and with that of all pages in the text of a line. */
const [PAGE, COUNT] = ['\ue000', '\ue001']

/** Finds page numbers together with the words that belong to them, in any language. */
const pattern = (() => {
  const parts = Object.values(sentences).map((sentence) => /^(.*)1(.*)\((.*)3(.*)\)(.*)$/.exec(sentence)!.slice(1))
  const oneOf = (...columns: number[]) => {
    const words = new Set(columns.flatMap((column) => parts.map((part) => part[column]!.trim())))
    const longestFirst = [...words].filter(Boolean).sort((one, other) => other.length - one.length)
    return longestFirst.join('|').replaceAll('.', '\\.')
  }
  const gap = '[ \\u00a0]?'
  const before = `(?:(?<!\\p{L})(${oneOf(0)})[:.]?${gap})?`
  const after = (...columns: number[]) => `(?:${gap}(${oneOf(...columns)})(?!\\p{L}))?`
  return new RegExp(`${before}${PAGE}${after(1, 4)}(?:${gap}(?:${oneOf(2)})${gap}(${COUNT})${after(3, 4)})?`, 'giu')
})()

function contentFor(text: string, look: readonly Mark[] = []): Fragment {
  const field = (field: PageField) => nodes.page_field.create({ field }, null, look)
  const parts = text.split(/([13])/).filter(Boolean)
  return Fragment.from(
    parts.map((part) => (part === '1' ? field('page-number') : part === '3' ? field('page-count') : schema.text(part, look))),
  )
}

// Where they are

/** A place for page numbers. */
export interface NumberPlace {
  kind: 'header' | 'footer'
  side: 'left' | 'center' | 'right'
}

type Side = NumberPlace['side']

/** What the page numbers in the headers and footers of a document are like. */
export interface PageNumbers {
  look: NumberLook
  /** In tables, text boxes and lists, numbers aren't at any of these places. */
  place: NumberPlace | undefined
  /** Whether the first page has one, too. */
  isOnFirst: boolean
}

/** A page number together with the words that belong to it. */
interface Found extends Span {
  look: NumberLook
}

const usual: Story[] = [HEADER, FOOTER]
const first: Story[] = [FIRST_HEADER, FIRST_FOOTER]

/** The headers and footers that a document has. */
const furniture = (doc: Node): Story[] => stories.slice(0, doc.childCount).filter((story) => story !== BODY)

/** The text of a paragraph in which everything has the place that it has in the document. */
function textOf(paragraph: Node): string {
  const leaf = ({ type, attrs: { field } }: Node) => {
    if (type === nodes.line_break) return '\n'
    return field === 'page-number' ? PAGE : field === 'page-count' ? COUNT : '\ufffc'
  }
  return paragraph.textBetween(0, paragraph.content.size, undefined, leaf)
}

// Nodes never change, so this is only worked out again after an edit in the same header or footer.
const known = new WeakMap<Node, readonly Found[]>()

/** The page numbers in a header or footer. Their places count from the start of its content. */
function numbersOf(story: Node): readonly Found[] {
  let found = known.get(story)
  if (!found) {
    const all: Found[] = []
    story.descendants((node, pos) => {
      if (!node.isTextblock) return true
      for (const { 0: text, index, ...words } of textOf(node).matchAll(pattern)) {
        const from = pos + 1 + index
        const look = (Number(words[3] !== undefined) + 2 * Number(Boolean(words[1] ?? words[2] ?? words[4]))) as NumberLook
        all.push({ look, from, to: from + text.length })
      }
      return false
    })
    found = all
    known.set(story, found)
  }
  return found
}

/** The page numbers in a header or footer, with their places in the document. */
export function numbersIn(doc: Node, story: Story): Found[] {
  if (stories.indexOf(story) >= doc.childCount) return []
  const start = storyStart(doc, story)
  return numbersOf(storyNode(doc, story)).map(({ look, from, to }) => ({ look, from: start + from, to: start + to }))
}

/** The same for several of them, the last one first. So one can be changed after the other. */
const lastFirst = (doc: Node, wanted: readonly Story[]): Found[] =>
  wanted.flatMap((story) => numbersIn(doc, story)).sort((one, other) => other.from - one.from)

const isRtlLetter = /[\p{Script=Adlam}\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Nko}\p{Script=Syriac}\p{Script=Thaana}]/u

/** Whether a line with this text runs from right to left. That depends on its first letter. */
const isRtl = (text: string): boolean => isRtlLetter.test(/\p{L}/u.exec(text)?.[0] ?? '')

/** What some text says with the sample data. There are hardly ever more pages than have two digits. */
function wordsOf({ content }: Fragment, settings: Settings): string {
  const words = ({ text, type, attrs }: Node) => {
    return text ?? (type === nodes.variable ? sampleOf(settings, attrs.name) : type === nodes.page_field ? '10' : '')
  }
  return content.map((node) => String(words(node) ?? '')).join('')
}

/** At which side of the page a page number is. */
function sideOf($number: ResolvedPos): Side {
  const { parent, pos, doc } = $number
  const settings = settingsOf({ doc })
  const line = slotLine($number)
  const slot = line ? slotAt(line, pos) : slotFor(formatOf(parent, settings.styles).align)
  return slot === 1 ? 'center' : (slot === 0) === isRtl(wordsOf(parent.content, settings)) ? 'right' : 'left'
}

const slotOn = (side: Side, isRtl: boolean): Slot => (side === 'center' ? 1 : (side === 'left') === isRtl ? 2 : 0)

/** Describes the page numbers in the headers and footers, if there are any. If they differ, the one of most pages counts. */
export function describeNumbers(doc: Node): PageNumbers | undefined {
  const all = [...usual, ...first]
  const story = all.find((story) => numbersIn(doc, story).length > 0)
  if (story === undefined) return undefined
  const { look, from } = numbersIn(doc, story)[0]!
  const $number = doc.resolve(from)
  const place = slotLine($number) && ({ kind: isHeader(story) ? 'header' : 'footer', side: sideOf($number) } as const)
  const isOnFirst = !hasFirstPage(doc) || first.some((story) => numbersIn(doc, story).length > 0)
  return { look, place, isOnFirst }
}

// Taking them away

/** What can stand between a page number and other text. */
const separator = '[ \\u00a0]*[|·•–—,;/-][ \\u00a0]*'

/** Takes a page number away, and what has no use without it: a sign beside it, such as a dash, and a line that is empty now. */
function remove(tr: Transaction, { from, to }: Span): void {
  const { parent, parentOffset } = tr.doc.resolve(from)
  const text = textOf(parent)
  // Only up to the next tab or line break.
  let before = text.slice(0, parentOffset).split(/[\t\n]/).at(-1)!
  let after = text.slice(parentOffset + to - from).split(/[\t\n]/)[0]!
  let [start, end] = [from, to]
  if (['()', '[]'].includes(`${before.at(-1)}${after[0]}`)) {
    ;[before, after, start, end] = [before.slice(0, -1), after.slice(1), start - 1, end + 1]
  }
  const [left, right] = [new RegExp(`${separator}$`).exec(before)?.[0], new RegExp(`^${separator}`).exec(after)?.[0]]
  const isRest = !/^[\s|·•–—,;/.-]*$/.test(before + after)
  const isFirst = !before.trim()
  start -= (isRest && !isFirst ? (left ?? /\s*$/.exec(before)![0]) : before).length
  if (!isRest) end += after.length
  else if (isFirst) end += (right ?? /^\s*/.exec(after)![0]).length
  tr.delete(start, end)

  const $start = tr.doc.resolve(start)
  const rest = textOf($start.parent)
  const lineStart = rest.slice(0, $start.parentOffset).lastIndexOf('\n') + 1
  const lineEnd = $start.parentOffset + rest.slice($start.parentOffset).split('\n')[0]!.length
  if (rest.slice(lineStart, lineEnd).trim()) return
  const [first, isLast] = [$start.start(), lineEnd === rest.length]
  // Cells and text boxes can't be without any paragraph.
  const isNeeded = $start.depth > 2 && $start.node(-1).childCount === 1
  if (lineStart > 0 || !isLast) tr.delete(first + lineStart - Number(isLast), first + lineEnd + Number(!isLast))
  else if (isNeeded) tr.delete(first, first + rest.length)
  else tr.delete($start.before(), $start.after())
}

function removeAll(tr: Transaction, from: readonly Story[]): void {
  for (const number of lastFirst(tr.doc, from)) remove(tr, number)
  for (const story of from) dropUnusedTabs(tr, story)
}

/** Whether the first page has the same header and footer as the others, although it has its own. */
function hasSameOnFirst(doc: Node): boolean {
  return usual.every((story, i) => {
    const other = first[i]!
    return (isEmpty(doc, story) && isEmpty(doc, other)) || storyNode(doc, story).content.eq(storyNode(doc, other).content)
  })
}

// Adding them

/** The least distance between two texts on a line, in points. */
const DISTANCE = 12

/** How large the text of a style is. Page numbers don't belong beside titles, because they would be as large. */
const sizeOf = (styles: Styles, style: string): number => styles[style]?.size ?? 0
const largest = (styles: Styles): number => Math.max(sizeOf(styles, 'normal'), sizeOf(styles, 'headerFooter'))

/** The line closest to the edge of the page that can have a page number beside its text. */
function lineAtEdge(doc: Node, story: Story): SlotLine | undefined {
  const { styles } = settingsOf({ doc })
  const blocks = blocksOf(storyNode(doc, story)).filter(({ node: { isTextblock, attrs }, sections }) => {
    return isTextblock && sections.length === 0 && attrs.when === null && sizeOf(styles, attrs.style) <= largest(styles)
  })
  const block = isHeader(story) ? blocks[0] : blocks.at(-1)
  if (!block) return undefined
  const start = storyStart(doc, story) + block.pos + 1
  return slotLine(doc.resolve(isHeader(story) ? start : start + block.node.content.size))
}

/** Roughly how wide a text is, in points. In most fonts, letters are about half as wide as the font is high. */
function widthOf({ content }: Fragment, size: number, settings: Settings): number {
  return content.reduce((width, node) => {
    const own: number = marks.size.isInSet(node.marks)?.attrs.value ?? size
    return width + (node.attrs.width ?? (wordsOf(Fragment.from(node), settings).length * own) / 2)
  }, 0)
}

/** Whether a text goes on a line together with those that are there. */
function hasRoom(doc: Node, line: SlotLine, slot: Slot, text: Fragment): boolean {
  const settings = settingsOf({ doc })
  const { width, margins } = settings.page
  const size = sizeOf(settings.styles, doc.resolve(line.from).parent.attrs.style)
  const texts = [0, 1, 2].map((i) => (i === slot ? text : doc.slice(line.slots[i]?.from ?? 0, line.slots[i]?.to ?? 0).content))
  const [start, middle, end] = texts.map((text) => widthOf(text, size, settings)) as [number, number, number]
  const room = width - margins.left - margins.right
  return middle > 0 ? Math.max(start, end) + DISTANCE + middle / 2 <= room / 2 : start + DISTANCE + end <= room
}

/** The font, size and colour of the text on a line, unless it's a title. */
function lookOn(doc: Node, { from, to }: SlotLine): Mark[] {
  const texts = doc.slice(from, to).content.content.filter(({ text }) => text?.trim())
  const look = texts[0]?.marks.filter(({ type }) => [marks.font, marks.size, marks.color].includes(type)) ?? []
  const isTitle = (marks.size.isInSet(look)?.attrs.value ?? 0) > largest(settingsOf({ doc }).styles)
  return isTitle ? [] : look
}

/** Makes a page number with a look. */
type MakeNumber = (look?: readonly Mark[]) => Fragment

/**
 * Adds a page number to a header or footer: beside other text if there's room, or else on a line of its own at the edge of the
 * page. `like` is what that line has in common with the one where the number was before.
 */
function add(tr: Transaction, story: Story, side: Side, make: MakeNumber, like?: Attrs): void {
  const start = storyStart(tr.doc, story)
  if (isEmpty(tr.doc, story)) tr.delete(start, start + storyNode(tr.doc, story).content.size)
  const { doc } = tr
  const settings = settingsOf(tr)
  const words = wordsOf(make(), settings)
  const line = like?.when ? undefined : lineAtEdge(doc, story)
  if (line) {
    const slot = slotOn(side, isRtl(wordsOf(doc.resolve(line.from).parent.content, settings) + words))
    const text = line.slots[slot]
    const isFree = !text || text.from === text.to
    const number = make(lookOn(doc, line))
    if (isFree && hasRoom(doc, line, slot, number)) return void tr.insert(reachSlot(tr, line, slot), number)
  }
  const { styles } = settings
  const empty = nodes.paragraph.create(like ?? { style: 'headerFooter' in styles ? 'headerFooter' : 'normal' })
  const align = attrsFor(empty, { align: alignments[slotOn(side, isRtl(words))]! }, styles)
  // Objects belong to the line below them. So a logo stays where it is, and the number goes beside it.
  const { children } = storyNode(doc, story)
  const index = isHeader(story) ? children.findIndex((node) => !isFloating(node)) : -1
  const pos = doc.resolve(start).posAtIndex(index < 0 ? children.length : index)
  tr.insert(pos, nodes.paragraph.create({ ...empty.attrs, ...align }, make()))
}

/** Whether there's nothing else in the paragraph of a page number. */
function isAlone(doc: Node, { from, to }: Span): boolean {
  const { parent, parentOffset } = doc.resolve(from)
  const text = textOf(parent)
  return !(text.slice(0, parentOffset) + text.slice(parentOffset + to - from)).trim()
}

/** What a page number takes along from its paragraph when it goes somewhere else. */
function attrsAround(doc: Node, number: Span): Attrs {
  const { attrs } = doc.resolve(number.from).parent
  return isAlone(doc, number) ? { ...attrs, list: null } : { style: attrs.style }
}

// Commands

/** Gives all page numbers another look, with the words of the document's language. */
export function setNumberLook(look: NumberLook): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    const settings = settingsOf(state)
    const text = numberLooks(settings.language)[look]
    if (text === undefined) return false
    for (const old of lastFirst(doc, furniture(doc))) {
      const { from, to } = old
      const $from = doc.resolve(from)
      const { marks } = doc.slice(from, to).content.content.find(({ type }) => type === nodes.page_field)!
      const isLower = /^\p{Ll}/u.test(doc.textBetween(from, to))
      const number = contentFor(isLower ? text[0]!.toLowerCase() + text.slice(1) : text, marks)
      const side = sideOf($from)
      tr.replaceWith(from, to, number)
      if (sideOf(tr.doc.resolve(from)) === side || !isAlone(doc, old)) continue
      // In languages that are written from right to left, the words turn the line around. The number stays at its side.
      const align = alignments[slotOn(side, isRtl(wordsOf(number, settings)))]!
      tr.replaceWith($from.start(), tr.doc.resolve(from).end(), number)
      const attrs = attrsFor($from.parent, { align }, settings.styles)
      tr.setNodeMarkup($from.before(), null, { ...$from.parent.attrs, ...attrs })
    }
    if (tr.docChanged) dispatch?.(tr)
    return true
  }
}

/**
 * Moves the page numbers to a place, or adds some if there are none yet. If the first page has none, it gets a header and
 * footer of its own, with what the others have.
 */
export function placeNumbers({ kind, side }: NumberPlace, look: NumberLook, isOnFirst: boolean): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    const text = numberLooks(settingsOf(state).language)[look] ?? '1'
    const old = [...usual, ...first].flatMap((story) => numbersIn(doc, story))[0]
    const make: MakeNumber = (look) => (old ? doc.slice(old.from, old.to).content : contentFor(text, look))
    if (!isOnFirst) addFirstPage(tr, true)
    removeAll(tr, furniture(tr.doc))
    const wanted = isOnFirst && hasFirstPage(tr.doc) ? [usual, first] : [usual]
    for (const stories of wanted) add(tr, stories[kind === 'header' ? 0 : 1]!, side, make, old && attrsAround(doc, old))
    dispatch?.(tr)
    return true
  }
}

/** Shows the page numbers on the first page, too, or not. */
export function setNumberOnFirst(isOnFirst: boolean): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    if (!isOnFirst) {
      addFirstPage(tr, true)
      removeAll(tr, first)
    } else if (hasFirstPage(doc)) {
      const { tr: without } = state
      removeAll(without, usual)
      if (hasSameOnFirst(without.doc)) dropFirstPage(tr)
      else {
        for (const [i, story] of usual.entries()) {
          for (const number of numbersIn(doc, story)) {
            const make = () => doc.slice(number.from, number.to).content
            add(tr, first[i]!, sideOf(doc.resolve(number.from)), make, attrsAround(doc, number))
          }
        }
      }
    }
    if (tr.docChanged) dispatch?.(tr)
    return true
  }
}

/** Takes all page numbers away. */
export const removeNumbers: Command = (state, dispatch) => {
  const { tr } = state
  removeAll(tr, furniture(tr.doc))
  if (!tr.docChanged) return false
  // The first page may have had its own header and footer only because of its number.
  if (hasFirstPage(tr.doc) && hasSameOnFirst(tr.doc)) dropFirstPage(tr)
  dispatch?.(tr)
  return true
}
