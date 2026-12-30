import { redoDepth, isHistoryTransaction } from 'prosemirror-history'
import type { Node } from 'prosemirror-model'
import { NodeSelection, type EditorState, type Transaction } from 'prosemirror-state'
import { CellSelection, isInTable, selectedRect } from 'prosemirror-tables'
import type { Align, FieldKind, ListItem } from '../types.js'
import { barcodeKinds } from './barcodes.js'
import { kindOfPart } from './blocks.js'
import { describeCondition } from './conditions.js'
import { nameOfField } from './descriptions.js'
import type { Toggle } from './format.js'
import { fieldNames, partNames, shapeNames, storyName } from './names.js'
import { div } from './pages.js'
import { nameOfColor } from './palette.js'
import type { SharedFormat } from './paragraphs.js'
import { BODY } from './places.js'
import { textOf } from './reading.js'
import { isBarcode, isField, nodes } from './schema.js'
import type { TextSnapshot } from './snapshot.js'
import { TO_CELL } from './tables.js'
import { alignFromTabs } from './tabs.js'
import { lengthUnit, toText } from './units.js'
import { shorten, wordsToText } from './words.js'

/** How long to wait for more to say, in milliseconds. While somebody holds a key down, there's always more. */
const PAUSE = 150
/** How long the last message stays, in milliseconds. */
const KEPT = 7000

/** Longer texts of objects are cut off. */
const LONGEST = 120

/** What a message is about. Only the last one about each of these is said. */
export type Topic =
  | 'undo'
  | 'place'
  | 'slot'
  | 'found'
  | 'object'
  | 'look'
  | 'around'
  | 'table'
  | 'cell'
  | 'input'
  | 'position'
  | 'zoom'
  | 'notice'
  | 'checks'

/** What people see on the pages after a change, and what they saw before it. */
export interface Change {
  before: EditorState
  after: EditorState
  transactions: readonly Transaction[]
  old: TextSnapshot
  next: TextSnapshot
  /** The page with the cursor, and the one where it was. */
  page: number
  oldPage: number
}

/**
 * Tells people who can't see the pages what has happened there, as far as a screen reader doesn't get it from the text
 * field: that a command has worked, what is selected, and where the cursor has gone.
 */
export class Speaker {
  readonly #region: HTMLElement
  readonly #waiting = new Map<Topic, string>()
  #timer: ReturnType<typeof setTimeout> | undefined
  #cleaning: ReturnType<typeof setTimeout> | undefined
  /** What is repeated and what has a condition around the cursor. */
  #around: string[] = []

  constructor(parent: Element) {
    this.#region = div('pte-only-read', parent)
    this.#region.setAttribute('role', 'log')
    this.#region.setAttribute('aria-live', 'polite')
  }

  stop(): void {
    clearTimeout(this.#timer)
    clearTimeout(this.#cleaning)
    this.#region.remove()
  }

  /** Says something as soon as nothing new has happened for a moment. */
  say(about: Topic, ...words: string[]): void {
    if (words.length === 0) return
    this.#waiting.delete(about)
    this.#waiting.set(about, words.join(', '))
    clearTimeout(this.#timer)
    this.#timer = setTimeout(() => {
      // A new element each time, so that the same words can be said twice.
      const message = div('', this.#region)
      message.textContent = [...this.#waiting.values()].map((text) => (/[.!?…]$/.test(text) ? text : `${text}.`)).join(' ')
      this.#waiting.clear()
      // All at once: if one goes at the moment when another one comes, browsers tell screen readers that all of them are new.
      clearTimeout(this.#cleaning)
      this.#cleaning = setTimeout(() => this.#region.replaceChildren(), KEPT)
    }, PAUSE)
  }

  /** Says what there is to say about a change. */
  follow(change: Change): void {
    const { before, after, transactions, old, next, page, oldPage } = change
    const history = transactions.find(isHistoryTransaction)
    if (history) this.say('undo', redoDepth(after) > redoDepth(before) ? 'Undone' : 'Redone')
    const place = next.story === BODY ? `Text of page ${page + 1}` : storyName(after.doc, next.story)
    if (next.story !== old.story) this.say('place', place)
    else if (page !== oldPage) this.say('place', `Page ${page + 1}`)
    this.say('slot', ...slotInWords(change))
    this.say('object', ...objectsInWords(change))
    this.say('look', ...looksInWords(change))
    this.say('table', ...tablesInWords(change))
    this.say('cell', ...cellsInWords(change))
    this.say('input', ...inputInWords(change))
    this.#followParts(old, next, after)
  }

  /** Says where something is on its page. `x` and `y` are in points. */
  sayPosition(x: number, y: number, { page }: TextSnapshot['settings']): void {
    const unit = lengthUnit(page)
    const [left, top] = [x, y].map((value) => `${toText(value, unit)} ${unit.name}`)
    this.say('position', `${left} from the left, ${top} from the top`)
  }

  /** Says when the cursor comes to a part that repeats or is only there sometimes, and when it leaves it. */
  #followParts(old: TextSnapshot, next: TextSnapshot, { selection }: EditorState): void {
    const isSame = old.repeats === next.repeats && old.conditions === next.conditions && old.settings === next.settings
    // If several paragraphs are selected, only what is around all of them counts.
    const isInOne = selection instanceof NodeSelection || selection.$anchor.sameParent(selection.$head)
    if (isSame || !isInOne) return
    const [known, around] = [this.#around, partsInWords(next)]
    this.#around = around
    const isNew = around.filter((part) => !known.includes(part))
    const isLeft = next.story === old.story ? known.filter((part) => !around.includes(part)) : []
    const sentences = [...isLeft.reverse().map((part) => `End of what ${part}`), ...isNew.map((part) => `This ${part}`)]
    if (sentences.length > 0) this.say('around', sentences.join('. '))
  }
}

/** From the outside in. */
function partsInWords({ repeats, conditions, settings }: TextSnapshot): string[] {
  const lists = repeats.targets.flatMap(({ repeat }) => (repeat ? [`repeats for each of ${repeat}`] : []))
  const conditional = conditions.targets.flatMap(({ when, list }) => {
    return when ? [`is only there if ${describeCondition(when, settings.inputs, list)}`] : []
  })
  return [...lists.reverse(), ...conditional.reverse()]
}

// Objects

function objectsInWords({ before, after, transactions }: Change): string[] {
  const { selection: old } = before
  const { selection } = after
  let [pos, isGone] = [old.from, false]
  for (const { mapping } of transactions) {
    const result = mapping.mapResult(pos)
    isGone ||= result.deletedAfter
    pos = result.pos
  }
  if (selection instanceof NodeSelection) {
    const isKnown = old instanceof NodeSelection && selection.from === pos
    return isKnown ? [] : [`${nameOf(selection.node)} selected`, ...contentOf(after, selection)]
  }
  const isDeleted = old instanceof NodeSelection && isGone && !transactions.some(isHistoryTransaction)
  return isDeleted ? [`${nameOf(old.node)} deleted`] : []
}

function nameOf(node: Node): string {
  const { type, attrs } = node
  if (isBarcode(type)) return barcodeKinds[attrs.kind as keyof typeof barcodeKinds].name
  if (isField(type)) return fieldNames[attrs.kind as keyof typeof fieldNames]
  if (type === nodes.shape) return shapeNames[attrs.shape as keyof typeof shapeNames]
  if (type === nodes.pdf_page) return 'Page'
  const part = kindOfPart(node)
  return part ? partNames[part] : 'Image'
}

/** What there is to say about an object besides its name. */
function contentOf({ doc }: EditorState, { node, from }: NodeSelection): string[] {
  const { type, attrs } = node
  if (type === nodes.pdf_page || type === nodes.pdf_shape) return []
  if (isField(type)) return [nameOfField(doc, from), attrs.required ? 'required' : ''].filter(Boolean)
  if (isBarcode(type)) return [wordsToText(attrs.content)].filter(Boolean)
  if (attrs.decorative) return ['only decoration']
  const text = read(doc, node, from)
  return text ? [text] : type === nodes.figure || type === nodes.image ? ['it has no description'] : []
}

function read(doc: Node, node: Node, pos: number): string {
  return shorten(textOf(doc, node, pos, ({ attrs }) => fieldNames[attrs.kind as FieldKind]), LONGEST)
}

/** What a paragraph says between two places in it. */
export function readPart(paragraph: Node, from: number, to: number): string {
  return read(paragraph, paragraph.cut(from, to), 0)
}

/**
 * The input that starts at the cursor. When people go from letter to letter or from word to word, screen readers only read
 * the bracket in front of its name.
 */
function inputInWords({ before: { selection: old }, after: { selection }, transactions }: Change): string[] {
  const { $head, empty } = selection
  const next = $head.nodeAfter
  if (!empty || next?.type !== nodes.variable || transactions.some(({ docChanged }) => docChanged)) return []
  return old.$head.sameParent($head) && !old.eq(selection) ? [`Input ${next.attrs.name}`] : []
}

// Tables

function tablesInWords({ before, after, transactions }: Change): string[] {
  if (!isInTable(before) || !transactions.some(({ docChanged }) => docChanged)) return []
  const old = selectedRect(before)
  const pos = transactions.reduce((pos, { mapping }) => mapping.map(pos), old.tableStart)
  const rect = isInTable(after) ? selectedRect(after) : undefined
  if (rect?.tableStart !== pos) return []
  const [{ width, height }, { width: oldWidth, height: oldHeight }] = [rect.map, old.map]
  const count = (count: number, name: string) => `${count} ${name}${count === 1 ? '' : 's'}`
  return width === oldWidth && height === oldHeight ? [] : [`The table has ${count(height, 'row')} and ${count(width, 'column')}`]
}

function cellsInWords({ before, after, transactions }: Change): string[] {
  const { doc, selection } = after
  if (selection instanceof CellSelection) {
    const isSame = transactions.reduce((old, tr) => old.map(tr.doc, tr.mapping), before.selection).eq(selection)
    const { length } = selection.ranges
    return isSame ? [] : [length === 1 ? '1 cell selected' : `${length} cells selected`]
  }
  if (!isInTable(after) || !transactions.some((tr) => tr.getMeta(TO_CELL))) return []
  const [old, { map, table, tableStart, top, left }] = [selectedRect(before), selectedRect(after)]
  const pos = map.map[top * map.width + left]!
  const place = old.tableStart === tableStart && old.top === top ? `Column ${left + 1}` : `Row ${top + 1}, column ${left + 1}`
  return [`${place}: ${read(doc, table.nodeAt(pos)!, tableStart + pos) || 'empty'}`]
}

// Looks

const toggles: Record<Toggle, string> = { bold: 'Bold', italic: 'Italic', underline: 'Underline', strike: 'Strikethrough' }

const alignments: Record<Align, string> = {
  start: 'Aligned at the start',
  center: 'Centered',
  end: 'Aligned at the end',
  justify: 'Justified',
}

const listNames: Record<ListItem['type'], string> = {
  bullet: 'Bulleted list',
  number: 'Numbered list',
  plain: 'Text of the entry above',
}

const mapThrough = (transactions: readonly Transaction[], pos: number) =>
  transactions.reduce((pos, { mapping }) => mapping.map(pos), pos)

/** Whether the cursor is still in the same paragraph, or the same object is selected. */
function staysInBlock({ before, after, transactions }: Change): boolean {
  const blockOf = ({ selection: { $head, from } }: EditorState) => ($head.parent.isTextblock ? $head.before() : from)
  const isObject = ({ selection }: EditorState) => selection instanceof NodeSelection
  return isObject(before) === isObject(after) && mapThrough(transactions, blockOf(before)) === blockOf(after)
}

const slotNames = { start: 'Start of the line', center: 'Middle of the line', end: 'End of the line' }

/** Whether tabs say where the text is on its line, or did so before they were deleted. */
function hasTabs({ before, after }: Change): boolean {
  const states = before.doc === after.doc ? [after] : [before, after]
  return states.some((state) => alignFromTabs(state) !== undefined)
}

/** Where the cursor is on a line of a header or footer, if that's somewhere else than before. */
function slotInWords(change: Change): string[] {
  const { align } = change.next.format
  const isNew = align !== change.old.format.align && hasTabs(change) && staysInBlock(change)
  return isNew && align && align in slotNames ? [slotNames[align as keyof typeof slotNames]] : []
}

/** What looks different about the same text now. When people go on to other text, that isn't said. */
function looksInWords(change: Change): string[] {
  const { before, after, transactions, old, next } = change
  const isChange = transactions.some(({ docChanged, storedMarksSet }) => docChanged || storedMarksSet)
  if (!isChange || (old.look === next.look && old.format === next.format) || !staysInBlock(change)) return []
  const { style } = next.format
  // Everything else comes with the style.
  if (style !== undefined && style !== old.format.style) return [next.settings.styles[style]?.name ?? style]
  const isSameSize = before.doc.content.size === after.doc.content.size
  const isSameText = isSameSize && mapThrough(transactions, before.selection.head) === after.selection.head
  const letters = isSameText ? lettersInWords(old.look, next.look) : []
  return [...letters, ...formatInWords(old, next, hasTabs(change))]
}

function lettersInWords(old: TextSnapshot['look'], next: TextSnapshot['look']): string[] {
  const words: string[] = []
  const add = <T extends keyof typeof next>(name: T, say: (value: NonNullable<(typeof next)[T]>) => string, none = '') => {
    const value = next[name]
    if (value !== undefined && value !== old[name]) words.push(value === null ? none : say(value!))
  }
  add('font', (font) => font)
  add('size', (size) => `${size} points`)
  for (const [name, label] of Object.entries(toggles)) add(name as Toggle, (isOn) => `${label} ${isOn ? 'on' : 'off'}`)
  const position = { subscript: 'Subscript', superscript: 'Superscript' }
  add('position', (value) => `${position[value]} on`, `${position[old.position ?? 'superscript']} off`)
  add('color', (color) => `Text colour ${nameOfColor(color)}`)
  add('highlight', (color) => `Highlight ${nameOfColor(color)}`, 'No highlight')
  add('link', (link) => `Link to ${link}`, 'No link')
  return words
}

function formatInWords({ format: old }: TextSnapshot, { format: next, settings }: TextSnapshot, isBetweenTabs: boolean): string[] {
  const words: string[] = []
  const has = (name: 'align' | 'lineSpacing' | 'spaceBefore' | 'spaceAfter') => {
    return next[name] !== undefined && next[name] !== old[name]
  }
  if (has('align') && !isBetweenTabs) words.push(alignments[next.align!])
  if (has('lineSpacing')) words.push(`Line spacing ${next.lineSpacing}`)
  if (has('spaceBefore')) words.push(`${next.spaceBefore} points above`)
  if (has('spaceAfter')) words.push(`${next.spaceAfter} points below`)
  // Lists have indents of their own.
  const list = listInWords(old.list, next.list)
  if (list.length > 0) return [...words, ...list]
  const unit = lengthUnit(settings.page)
  const indents = { start: 'Indent', end: 'Indent at the end', firstLine: 'Indent of the first line' } as const
  for (const [name, label] of Object.entries(indents) as [keyof typeof indents, string][]) {
    const [value, before] = [next.indent?.[name], old.indent?.[name]]
    if (value !== undefined && value !== before) words.push(`${label} ${toText(value, unit)} ${unit.name}`)
  }
  return words
}

function listInWords(old: SharedFormat['list'], next: SharedFormat['list']): string[] {
  if (next === null && old) return ['No list']
  if (!next) return []
  const { type, level = 0, label, start } = next
  const isOtherLevel = level !== (old?.level ?? 0)
  const words = isOtherLevel ? [`Level ${level + 1}`] : []
  if (type !== undefined && type !== old?.type) return [listNames[type], ...words]
  const hasOtherLabel = label !== undefined && label !== old?.label && !isOtherLevel
  if (hasOtherLabel) words.push(`${type === 'bullet' ? 'Bullet' : 'Numbers like'} ${label}`)
  if (start !== old?.start) words.push(typeof start === 'number' ? `Starts at ${start}` : 'Goes on from the list above')
  return words
}
