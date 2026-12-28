import type { Node, ResolvedPos } from 'prosemirror-model'
import { EditorState, type Transaction } from 'prosemirror-state'
import { TableMap } from 'prosemirror-tables'
import type { Words, WordsPart } from '../types.js'
import { headingOf, linesOn, positionOf, type PdfLine } from './labels.js'
import type { Box } from './layout.js'
import { fieldsOf, isFloating, type FieldAt, type NodeAt } from './places.js'
import { isField, isSame, nodes } from './schema.js'
import { tableRow, type TableRowInfo } from './tables.js'
import { partsOf, tidyWords, wordsToText } from './words.js'

const { paragraph, line_break, variable, pdf_page } = nodes

// Who sees a page also sees which text belongs to a field. For everybody else, the field has to say it itself. In the
// editor, a field without a label takes over what the text around it says. It's only written down for the template.

/** What the text around a field says about it. */
export interface Description {
  /** What to fill in or to tick, or the question that a radio button is an answer to. */
  label: Words | null
  /** What a radio button stands for. */
  option: string | null
  /** Whether that is only a number, because there's no text next to the button. */
  isNumbered: boolean
}

const known = new WeakMap<Node, ReadonlyMap<number, Description>>()

/** What the text around each field of a document says, by the positions of the fields. */
export function descriptionsOf(doc: Node): ReadonlyMap<number, Description> {
  const before = known.get(doc)
  if (before) return before
  const found = new Map<number, Description>()
  for (const fields of groupsOf(doc).values()) {
    const isRadio = fields[0]!.node.attrs.kind === 'radio'
    const isAcross = isRadio && areAcross(doc, fields)
    const options = isRadio ? optionsOf(doc, fields, isAcross) : undefined
    let label: Words | null = null
    for (const field of fields) label ??= tidyWords(labelOf(doc, field, isAcross))
    fields.forEach(({ pos }, i) => found.set(pos, { label, ...(options?.[i] ?? { option: null, isNumbered: false }) }))
  }
  known.set(doc, found)
  return found
}

/** The fields by their names. Those with the same name are one field that is there in several places. */
export function groupsOf(doc: Node): Map<string, FieldAt[]> {
  const groups = new Map<string, FieldAt[]>()
  for (const field of fieldsOf(doc)) {
    const { name } = field.node.attrs
    groups.set(name, [...(groups.get(name) ?? []), field])
  }
  return groups
}

/** What screen readers say for the field at a position. For a radio button, that's the question and its answer. */
export function nameOfField(doc: Node, pos: number): string {
  const { attrs } = doc.nodeAt(pos)!
  const around = descriptionsOf(doc).get(pos)!
  const label = wordsToText(attrs.label ?? around.label).trim()
  const option: string | null = attrs.option ?? around.option
  if (!label || !option) return label || (option ?? '')
  return `${label}${/[?!.:;…؟？！：]$/.test(label) ? '' : ':'} ${option}`
}

/** The document as a template needs it: every field says itself what it's about, as far as that is known. */
export function withDescriptions(doc: Node): Node {
  const descriptions = descriptionsOf(doc)
  if (descriptions.size === 0) return doc
  const { tr } = EditorState.create({ doc })
  for (const [pos, { label, option }] of descriptions) {
    const { attrs } = doc.nodeAt(pos)!
    if (attrs.label === null && label !== null) tr.setNodeAttribute(pos, 'label', label)
    if (attrs.option === null && option !== null) tr.setNodeAttribute(pos, 'option', option)
  }
  return tr.doc
}

/** Labels that only repeat the text around their field go along with that text from now on. */
export function releaseLabels(tr: Transaction): Transaction {
  for (const [pos, { label }] of descriptionsOf(tr.doc)) {
    const own: Words | null = tr.doc.nodeAt(pos)!.attrs.label
    if (own !== null && label !== null && isSame(tidyWords(partsOf(own)), label)) tr.setNodeAttribute(pos, 'label', null)
  }
  return tr
}

// Labels

function labelOf(doc: Node, field: NodeAt, isAcross: boolean): WordsPart[] {
  const { kind } = field.node.attrs
  const $pos = doc.resolve(field.pos)
  const { parent } = $pos
  if (kind === 'checkbox') {
    const [answer = []] = answersAt($pos, field.node, isAcross)
    if (answer.length > 0) return answer
  }
  if (parent.type === pdf_page) return inFrontOf(parent, boxOf(field.node))
  if (!parent.isTextblock) {
    // What stands beside the text belongs to the block below.
    const beside = isFloating(field.node) ? textBeside(parent, $pos.index(), 1) : []
    return beside.length > 0 ? beside : around(parent, $pos.index(), kind)
  }
  const { parts, previous } = lastPiece(parent.cut(0, $pos.parentOffset))
  // What stands between two buttons is the answer of the first one.
  if (kind === 'radio' && previous?.attrs.kind === kind) return []
  if (parts.length > 0 || previous) return parts
  const above = around($pos.node(-1), $pos.index(-1), kind)
  const cell = above.length > 0 ? undefined : cellAt($pos)
  if (!cell) return above
  const { heading, before, aboveTable } = cell
  if (kind === 'radio') return (isAcross ? before[0] : undefined) ?? (aboveTable.length > 0 ? aboveTable : heading)
  if (heading.length === 0) return before.at(-1) ?? aboveTable
  const both = before[0] ? tidy([...before[0], { text: ', ' }, ...heading]) : heading
  return isShort(both) ? both : heading
}

/** The text above something. Who signs is often below the signature, above all in letters. */
function around(parent: Node, index: number, kind: string): WordsPart[] {
  const above = textBeside(parent, index, -1)
  const below = kind === 'signature' ? textBeside(parent, index, 1) : []
  const isGreeting = /,\s*$/.test(parent.maybeChild(index - 1)?.textContent ?? '')
  return above.length === 0 || (below.length > 0 && isGreeting) ? below : above
}

// What boxes and buttons stand for

/** What a box or button can stand for, with the most likely text first. */
function answersAt($pos: ResolvedPos, { attrs }: Node, isAcross: boolean): WordsPart[][] {
  const { parent, parentOffset } = $pos
  if (parent.type === pdf_page) return [behind(parent, boxOf($pos.nodeAfter!))]
  if (!parent.isTextblock) return []
  const text = firstPiece(parent.cut(parentOffset + 1))
  if (text.length > 0) return [text]
  // In tables, the text can have a cell of its own.
  const isAlone = parent.childCount === 1 && $pos.node(-1).childCount === 1
  const cell = isAlone ? cellAt($pos) : undefined
  if (!cell) return []
  if (attrs.kind === 'checkbox') return cell.heading.length > 0 ? [] : [cell.after]
  return isAcross ? [cell.heading] : [cell.after, cell.before[0] ?? [], cell.heading]
}

function optionsOf(doc: Node, fields: readonly FieldAt[], isAcross: boolean): Pick<Description, 'option' | 'isNumbered'>[] {
  const taken = new Set<string>(fields.map(({ node }) => node.attrs.option))
  return fields.map(({ node, pos }, i) => {
    if (node.attrs.option !== null) return { option: node.attrs.option, isNumbered: false }
    const texts = answersAt(doc.resolve(pos), node, isAcross).filter((parts) => isShort(parts, LONGEST_ANSWER))
    const text = texts.map(withoutInputs).find((text) => text && !taken.has(text))
    let option = text
    for (let number = i + 1; !option; number++) if (!taken.has(`Option ${number}`)) option = `Option ${number}`
    taken.add(option)
    return { option, isNumbered: !text }
  })
}

/** Options are the same for everybody. Of a text with inputs, it's what stands before the first of them. */
function withoutInputs(parts: WordsPart[]): string {
  const end = parts.findIndex((part) => 'variable' in part)
  const [before, all] = [end < 0 ? parts : parts.slice(0, end), parts.filter((part) => 'text' in part)]
  return [before, all].map((parts) => wordsToText(tidy(parts, /[\s:,;([{–—-]+$/))).find(Boolean) ?? ''
}

/** Whether radio buttons are next to each other in a table row, with the question in front and the answers as headings. */
function areAcross(doc: Node, [first, ...others]: readonly FieldAt[]): boolean {
  const $first = doc.resolve(first!.pos)
  const row = tableRow($first)
  if (!row) return false
  if (others.length > 0) return others.every(({ pos }) => tableRow(doc.resolve(pos))?.pos === row.pos)
  return isQuestion($first)
}

/** Whether a row of a table seems to be a question with an answer in each column. */
export function isQuestion($pos: ResolvedPos): boolean {
  const cell = cellAt($pos)
  if (!cell || cell.heading.length === 0 || cell.before.length === 0) return false
  const { node } = cell.row
  return [cell.index - 1, cell.index + 1].some((index) => index > 0 && node.maybeChild(index) && textIn(node.child(index)).length === 0)
}

// The text around a field

/** Longer texts than these are rather about something else. */
const [LONGEST, LONGEST_ANSWER] = [80, 200]

const isShort = (parts: WordsPart[], most: number = LONGEST) => wordsToText(parts).length <= most

/** What the table around a field says about it. */
interface CellInfo {
  row: TableRowInfo
  /** Which cell of the row it is. */
  index: number
  heading: WordsPart[]
  /** The texts of the cells before it, without empty ones. */
  before: WordsPart[][]
  /** The text of the next cell. */
  after: WordsPart[]
  aboveTable: WordsPart[]
}

export function cellAt($pos: ResolvedPos): CellInfo | undefined {
  const row = tableRow($pos)
  if (!row) return undefined
  const { table, tablePos, node } = row
  const $table = $pos.doc.resolve(tablePos)
  const index = $pos.index($table.depth + 2)
  const { left } = TableMap.get(table).findCell(positionOf(table, row.index, index))
  const next = node.maybeChild(index + 1)
  return {
    row,
    index,
    heading: tidy([{ text: (row.isHeading ? undefined : headingOf(table, left)) ?? '' }]),
    before: node.children.slice(0, index).map(textIn).filter((parts) => parts.length > 0),
    after: next ? textIn(next) : [],
    aboveTable: textBeside($table.parent, $table.index(), -1),
  }
}

const partOf = ({ type, text, attrs }: Node): WordsPart => {
  if (type === variable) return { variable: attrs.name, ...(attrs.format && { format: attrs.format }) }
  return { text: text ?? ' ' }
}

/**
 * The text at the end of a paragraph, from the previous field or line break on, with that field if there's one. Of a long
 * text, it's only the last sentence.
 */
function lastPiece({ children }: Node): { parts: WordsPart[]; previous: Node | undefined } {
  let parts: WordsPart[] = []
  let previous: Node | undefined
  for (const node of [...children].reverse()) {
    if (isField(node.type)) previous = node
    if (previous || (node.type === line_break && tidy(parts).length > 0)) break
    parts = node.type === line_break ? [] : [partOf(node), ...parts]
  }
  const last = tidy(fromGap(parts))
  return { parts: isShort(last) ? last : lastSentence(last), previous }
}

/** The text behind a box, up to the next field or line break. */
function firstPiece({ children }: Node): WordsPart[] {
  const end = children.findIndex(({ type }) => type === line_break || isField(type))
  const parts = join(children.slice(0, end < 0 ? children.length : end).map(partOf))
  const gap = parts.findIndex((part) => 'text' in part && /\S\s{3}/.test(part.text))
  if (gap < 0) return tidy(parts)
  const { text } = parts[gap] as { text: string }
  return tidy([...parts.slice(0, gap), { text: /^.*?\S(?=\s{3})/s.exec(text)![0] }])
}

/** Where the space for more begins behind a field in a line. The text behind a box belongs to it. */
export function endOfField($pos: ResolvedPos): number {
  const { parent, parentOffset, nodeAfter } = $pos
  const { kind } = nodeAfter!.attrs
  let end = parentOffset + 1
  if (kind !== 'checkbox' && kind !== 'radio') return $pos.start() + end
  parent.forEach((node, offset) => {
    if (offset !== end || node.type === line_break || isField(node.type)) return
    const gap = node.isText ? /(?<=\S)\s{3,}/.exec(node.text!) : null
    end = offset + (gap ? gap.index : node.nodeSize)
  })
  return $pos.start() + end
}

/** Whether there's a text behind a box in its line. */
export function hasTextBehind($pos: ResolvedPos): boolean {
  return $pos.parent.isTextblock && firstPiece($pos.parent.cut($pos.parentOffset + 1)).length > 0
}

/** Wide gaps separate what is next to each other in a line. */
function fromGap(all: WordsPart[]): WordsPart[] {
  let parts: WordsPart[] = []
  for (const part of join(all).reverse()) {
    const pieces = 'text' in part ? part.text.split(/\s{3,}(?=\S)/) : []
    if (pieces.length > 1) return [{ text: pieces.at(-1)! }, ...parts]
    parts = [part, ...parts]
  }
  return parts
}

function lastSentence(parts: WordsPart[]): WordsPart[] {
  const last = parts.at(-1)!
  const sentences = 'text' in last ? last.text.split(/[.!?]\s+/) : []
  const sentence = sentences.length > 1 ? tidy([{ text: sentences.at(-1)! }]) : []
  return isShort(sentence) ? sentence : []
}

/** All text of a paragraph or cell, if there's no field in it. */
function textIn(node: Node): WordsPart[] {
  const parts: WordsPart[] = []
  let hasField = false
  node.descendants((child) => {
    hasField ||= isField(child.type)
    parts.push(child.isInline ? partOf(child) : { text: ' ' })
    return true
  })
  return hasField ? [] : tidy(parts)
}

/** The text of the paragraph above or below, if it can say something about what is here. */
function textBeside(parent: Node, index: number, step: 1 | -1): WordsPart[] {
  let next = parent.maybeChild((index += step))
  while (next && isFloating(next)) next = parent.maybeChild((index += step))
  if (next?.type !== paragraph) return []
  const parts = textIn(next)
  if (isShort(parts)) return parts
  return step < 0 && /[?:]\s*$/.test(next.textContent) ? lastSentence(parts) : []
}

/** Lines and dots to write on, and what else can stand at the edges of a label. */
const [atStart, atEnd] = [/^[\s:*_…․.,;/|–—-]+/, /[\s:*_…․.,;/|–—-]+$/]

/** Joins pieces of text that follow each other. */
function join(parts: readonly WordsPart[]): WordsPart[] {
  const joined: WordsPart[] = []
  for (const part of parts) {
    const last = joined.at(-1)
    if ('text' in part && last && 'text' in last) joined[joined.length - 1] = { text: last.text + part.text }
    else joined.push(part)
  }
  return joined
}

/** The shortest way to write a text, without what only leads to the field. If there's no word in it, it's none. */
function tidy(all: readonly WordsPart[], end: RegExp = atEnd): WordsPart[] {
  const parts = join(all)
  const edit = (index: number, edge: RegExp) => {
    const part = parts.at(index)
    if (part && 'text' in part) parts.splice(index, 1, { text: part.text.replace(edge, '') })
  }
  edit(0, atStart)
  edit(-1, end)
  const kept = parts.flatMap((part): WordsPart[] => {
    return 'variable' in part ? [part] : part.text ? [{ text: part.text.replace(/\s+/g, ' ') }] : []
  })
  return kept.some((part) => 'variable' in part || /[\p{L}\p{N}]/u.test(part.text)) ? kept : []
}

// On pages of PDFs, fields lie on top of the text

/** How far a text can be away from a field, in points. */
const [BESIDE, ABOVE, BELOW] = [160, 16, 14]
/** How far they can overlap, because letters have some space around them. */
const OVERLAP = 4

const boxOf = ({ attrs: { placement, width, height } }: Node): Box => [placement?.x ?? 0, placement?.y ?? 0, width, height]

const lines = new WeakMap<Node, PdfLine[]>()

function linesOf(page: Node): PdfLine[] {
  const found = lines.get(page) ?? linesOn(page)
  lines.set(page, found)
  return found
}

const wordsIn = (text: string | undefined): WordsPart[] => tidy([{ text: text ?? '' }])

/** What the text on a page asks for in a box: what stands in front of it, above it, or below it. */
function inFrontOf(page: Node, [x, y, width, height]: Box): WordsPart[] {
  const all = linesOf(page)
  const isNear = ({ y: line, left, right }: PdfLine) => {
    return line > y && line < y + height + OVERLAP && left < x && right > x - BESIDE
  }
  for (const line of all.filter(isNear).sort((a, b) => b.left - a.left)) {
    const parts = wordsIn(line.right <= x + OVERLAP ? line.text : textUntil(line, x))
    if (parts.length > 0) return isShort(parts) ? parts : lastSentence(parts)
  }
  const isOver = ({ left, right }: PdfLine) => left < x + width && right > x - OVERLAP
  const above = all.filter((line) => isOver(line) && line.y <= y + OVERLAP && line.y > y - ABOVE)
  const below = all.filter((line) => isOver(line) && line.y > y + height && line.y < y + height + BELOW)
  const [closest] = [...above.sort((a, b) => b.y - a.y), ...below.sort((a, b) => a.y - b.y)]
  const parts = wordsIn(closest?.text)
  return isShort(parts) ? parts : []
}

/** What stands behind a box to tick. */
function behind(page: Node, [x, y, width, height]: Box): WordsPart[] {
  const isBehind = ({ y: line, left }: PdfLine) => {
    return line > y && line < y + height + OVERLAP && left > x + width - OVERLAP && left < x + width + ABOVE
  }
  const [closest] = linesOf(page).filter(isBehind).sort((a, b) => a.left - b.left)
  return wordsIn(closest?.text)
}

/** The label in front of a place in a line such as `Name: ______ Date: ______`. */
function textUntil({ text, left, right }: PdfLine, x: number): string | undefined {
  // Letters aren't equally wide, so this is only about where it is. It never ends in the middle of a word.
  const about = Math.round((text.length * (x + OVERLAP - left)) / (right - left))
  const rest = /^[\p{L}\p{N}]*/u.exec(text.slice(about))![0]
  const pieces = (text.slice(0, about) + rest).split(/_{3,}|\.{4,}|…{2,}|\s{4,}/)
  return pieces.filter((piece) => wordsIn(piece).length > 0).at(-1)
}
