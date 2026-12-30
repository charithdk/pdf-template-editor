import { Mark, type Node } from 'prosemirror-model'
import { TextSelection, type Command, type EditorState } from 'prosemirror-state'
import { isInTable, selectedRect, TableMap } from 'prosemirror-tables'
import type { Format, Input, InputType, OriginalRow } from '../types.js'
import { firstMarks, inRhythm, partsIn, placeIn, replaceRows, rhythmOf, spacingOf, textsIn, type Rows } from './entries.js'
import type { Print } from './formats.js'
import { changeFirst, changeInputs } from './input-commands.js'
import { freeName, fullName, inputsIn, inputsOf, listsAround, nameProblem, tidyName, withValue } from './inputs.js'
import { guessName, headingOf, kindOf, nameFrom, positionOf } from './labels.js'
import { currentObject } from './objects.js'
import type { NodeAt } from './places.js'
import { readTexts } from './readings.js'
import { countEntries } from './repeating.js'
import { marks, nodes } from './schema.js'
import { cursorAt, settingsOf } from './select.js'
import { isCrossed, tableRow } from './tables.js'

const { paragraph, table_row, table_cell, variable, line_break } = nodes

// Turning what is in the document into inputs

/** The selected text without spaces around it. It can be on several lines, but with nothing else in it, and no tabs. */
function selectedText({ doc, selection }: EditorState): { from: number; to: number; text: string } | undefined {
  const { $from, $to } = selection
  if (!(selection instanceof TextSelection) || selection.empty || $from.node(-1) !== $to.node(-1)) return undefined
  let [from, to] = [Infinity, 0]
  let isPlain = true
  doc.nodesBetween($from.pos, $to.pos, (node, pos) => {
    if (node.isText) {
      const start = Math.max($from.pos, pos)
      const text = node.text!.slice(start - pos, $to.pos - pos)
      if (!text.trim()) return
      from = Math.min(from, start + text.search(/\S/))
      to = start + text.trimEnd().length
    } else if (node.isInline && node.type !== line_break) {
      isPlain = false
    }
  })
  if (!isPlain || from >= to) return undefined
  const text = doc.textBetween(from, to, '\n', '\n')
  // In values, tabs are only spaces.
  return text.includes('\t') ? undefined : { from, to, text }
}

/** The selected image, if it's one that is the same in every PDF. */
function selectedImage(state: EditorState): NodeAt | undefined {
  const { node, pos, isSelected } = currentObject(state) ?? {}
  return isSelected && node!.attrs.source ? { node: node!, pos: pos! } : undefined
}

/** What the selection can become an input from. */
export function canMakeInput(state: EditorState): 'text' | 'image' | undefined {
  return selectedImage(state) ? 'image' : selectedText(state) ? 'text' : undefined
}

/** An input that a text or an image would become, and what it needs to look the same again. */
export interface NewInput {
  /** The list that it's a field of. */
  list: string | undefined
  name: string
  type: InputType
  value: unknown
  format: Format | null
}

/** The input that the selected text or image would become. In what repeats for a list, that's one of its fields. */
export function inputFromSelection(state: EditorState, print: Print): NewInput | undefined {
  const image = selectedImage(state)
  if (image) return inputFromImage(state, image)
  const { from, text } = selectedText(state) ?? {}
  if (from === undefined || text === undefined) return undefined
  const { inputs, language } = settingsOf(state)
  const $from = state.doc.resolve(from)
  const list = listsAround($from, inputs).at(-1)
  const name = freeName(guessName($from, text), inputsIn(inputs, list).map((input) => input.name))
  const { type = 'text', values: [value] = [text], format = null } = readTexts([text], language, print) ?? {}
  return { list, name, type, value, format }
}

/** It's called like its file, unless that was named after its content. */
function inputFromImage(state: EditorState, { node, pos }: NodeAt): NewInput {
  const { inputs } = settingsOf(state)
  const { source } = node.attrs as { source: string }
  const list = listsAround(state.doc.resolve(pos), inputs).at(-1)
  const [, file = ''] = /([^/]+)\.\w+$/.exec(source) ?? []
  const own = tidyName(file.replaceAll('.', '_'))
  const base = /^[\da-f]{8,}$/.test(own) || nameProblem(own, []) ? 'image' : own
  const name = freeName(base, inputsIn(inputs, list).map((input) => input.name))
  return { list, name, type: 'image', value: source, format: null }
}

/** Puts a new input in the place of the selected text or image, which becomes its sample value. */
export function makeInput({ list, name, type, value, format }: NewInput): Command {
  return (state, dispatch) => {
    const [image, text] = [selectedImage(state), selectedText(state)]
    if (type === 'image' ? !image : !text) return false
    const { tr, doc } = state
    const input = fullName(list, name)
    if (image) {
      tr.setNodeAttribute(image.pos, 'variable', input).setNodeAttribute(image.pos, 'source', null)
    } else {
      const { from, to } = text!
      const look = lookOf(doc.resolve(from).nodeAfter!)
      const pos = tr.delete(from, to).mapping.map(from)
      tr.insert(pos, variable.create({ name: input, format }, null, look))
      tr.setSelection(TextSelection.create(tr.doc, pos + 1))
    }
    const settings = changeInputs(settingsOf(state), list, (inputs) => [...inputs, { name, type }])
    // Of a list, the pages show the first entry.
    const withSample = changeFirst(settings, list, (data) => withValue(data, name, value))
    dispatch?.(tr.setDocAttribute('settings', withSample).scrollIntoView())
    return true
  }
}

/** What a variable looks like in the place of a text. Its value can't be linked to where the text led. */
const lookOf = ({ marks: look }: Node): readonly Mark[] => marks.link.removeFromSet(look)

/** The selected rows, or those around the cursor that look alike. */
function rowsForList(state: EditorState): Rows | undefined {
  const row = isInTable(state) ? tableRow(state.selection.$head) : undefined
  if (!row) return undefined
  const { table, tablePos, index } = row
  const map = TableMap.get(table)
  const canGo = (index: number) => {
    if (index < table.attrs.headerRows || index >= table.childCount) return false
    const node = table.child(index)
    let isUsed = false
    node.descendants((child) => void (isUsed ||= inputsOf(child).length > 0))
    return !isUsed && !node.attrs.repeat && !node.attrs.when && !isCrossed(map, index) && !isCrossed(map, index + 1)
  }
  let { top: first, bottom: end } = selectedRect(state)
  if (end - first === 1) {
    const isLike = (other: number) => canGo(other) && isAlike(table.child(other), table.child(index))
    while (isLike(first - 1)) first--
    while (isLike(end)) end++
  }
  const rows = Array.from({ length: end - first }, (_, i) => first + i)
  const hasText = rows.some((index) => table.child(index).children.some((cell) => textsIn(cell).length > 0))
  return hasText && rows.every(canGo) ? { table, tablePos, first, end } : undefined
}

export function canMakeList(state: EditorState): boolean {
  return rowsForList(state) !== undefined
}

/** Whether two rows show the same kind of things. That of a sum has fewer cells with text, or another look. */
function isAlike(one: Node, other: Node): boolean {
  if (one.childCount !== other.childCount) return false
  const pairs = one.children.map((cell, i) => [cell, other.child(i)] as const)
  if (pairs.some(([a, b]) => a.attrs.colspan !== b.attrs.colspan)) return false
  const filled = pairs.map((pair) => pair.map((cell) => textsIn(cell).length > 0))
  const count = (isCounted: (one: boolean, other: boolean) => boolean) => filled.filter(([a, b]) => isCounted(a!, b!)).length
  const first = pairs[filled.findIndex(([a, b]) => a! || b!)]
  if (!first || count((a, b) => a && b) * 2 <= count((a, b) => a || b)) return false
  const [a, b] = first.map((cell) => {
    const [text = ''] = textsIn(cell)
    return { isText: text !== '', isNumbered: /^\d{1,3}[.)]?$/.test(text), look: marks.link.removeFromSet(firstMarks(cell)) }
  })
  return a!.isText && b!.isText && a!.isNumbered === b!.isNumbered && Mark.sameSet(a!.look, b!.look)
}

/**
 * Makes a list from rows of a table. The first of them stays and repeats, and the texts of all become the sample data. Its
 * fields are called like the headings of the columns.
 */
export const makeList = (print: Print): Command => (state, dispatch) => {
  const found = rowsForList(state)
  if (!found) return false
  const { table, first, end } = found
  const settings = settingsOf(state)
  const given = table.children.slice(first, end)
  const rhythm = rhythmOf(given, table.maybeChild(first - 1) ?? undefined)
  const rows = rhythm ? given.map((row) => inRhythm(row, rhythm)) : given
  // In what repeats for a list already, it's a list inside of that one.
  const around = listsAround(state.doc.resolve(found.tablePos), settings.inputs).at(-1)
  const own = freeName('items', inputsIn(settings.inputs, around).map((input) => input.name))
  const name = fullName(around, own)
  const fields: Input[] = []
  const entries: Record<string, unknown>[] = rows.map(() => ({}))
  const map = TableMap.get(table)
  const cells = rows[0]!.children.map((cell, i) => {
    const parts = rows.map((row) => partsIn(row.child(i), settings.styles))
    const texts = parts.map((parts) => parts.map(({ text }) => text).join())
    // A sign that every row has, such as that of a currency, isn't data.
    if (rows.length > 1 && texts.every((text) => text === texts[0]) && !/[\p{L}\p{N}]/u.test(texts[0]!)) return cell
    // The cell with the most in it shows how all of them look.
    const sizes = parts.map((parts) => parts.length * 1000 + parts.reduce((sum, { nodes }) => sum + nodes.length, 0))
    const fullest = sizes.indexOf(Math.max(...sizes))
    const model = rows[fullest]!.child(i)
    const heading = headingOf(table, map.findCell(positionOf(table, first, i)).left)
    const content = model.children.flatMap((node) => {
      const attrs = fullest === 0 ? node.attrs : { ...node.attrs, original: null }
      const index = parts[fullest]!.findIndex(({ nodes }) => nodes.includes(node))
      const part = parts[fullest]![index]
      if (!part) return [paragraph.create(attrs, node.content)]
      if (part.nodes[0] !== node) return []
      const values = parts.map((parts) => parts[index]?.text)
      const base = nameFrom(heading) ?? kindOf(values.find(Boolean)!) ?? 'text'
      const field = freeName(base, fields.map((field) => field.name))
      const reading = readTexts(values.map((value) => value || undefined), settings.language, print)
      const { type = 'text', format = null } = reading ?? {}
      fields.push({ name: field, type })
      const samples = reading?.values ?? values
      samples.forEach((value, row) => value !== undefined && value !== '' && (entries[row]![field] = value))
      const value = variable.create({ name: `${name}.${field}`, format }, null, lookOf(node.firstChild!))
      return [paragraph.create({ ...attrs, ...spacingOf(part, settings.styles) }, value)]
    })
    return placeIn(table_cell.create(cell.attrs, content), rows, i, rhythm && { y: rhythm.edges[0]!, height: rhythm.height })
  })
  const [original, alternate] = rows.map(({ attrs }, i): OriginalRow | null => {
    const { edges } = rhythm ?? {}
    return edges ? { ...attrs.original, y: edges[i], height: edges[i + 1]! - edges[i]! } : attrs.original
  })
  const attrs = { ...rows[0]!.attrs, ...(rhythm && { height: rhythm.least }), original, repeat: name }
  const hasPieces = [original, alternate].some((place) => place && (place.shapes?.length || place.pictures?.length))
  // In many tables of PDFs, the rows have two colours that take turns.
  const row = table_row.create({ ...attrs, alternate: hasPieces && alternate ? alternate : null }, cells)
  const { tr } = state
  const start = replaceRows(tr, found, row, rhythm?.edges, settings.styles)
  const withList = changeInputs(settings, around, (inputs) => [...inputs, { name: own, type: 'list', fields }])
  const withSample = changeFirst(withList, around, (data) => withValue(data, own, entries))
  dispatch?.(tr.setDocAttribute('settings', withSample).setSelection(cursorAt(tr.doc, start + 1)).scrollIntoView())
  return true
}

/** The list that the row with the cursor repeats for, and how many entries it has in the sample data. */
export function currentList(state: EditorState): { name: string; count: number } | undefined {
  const name = tableRow(state.selection.$head)?.node.attrs.repeat as string | null | undefined
  return name ? { name, count: countEntries(state, name) } : undefined
}
