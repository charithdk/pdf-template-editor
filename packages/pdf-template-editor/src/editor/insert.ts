import type { Node } from 'prosemirror-model'
import { EditorState, NodeSelection, type Command, type Transaction } from 'prosemirror-state'
import type { EntryField, Format, Input, PageField } from '../types.js'
import { endOfField } from './descriptions.js'
import { currentField, fillFrom, introduce, takesInput } from './fields.js'
import { usualDate } from './formats.js'
import { findInput, fullName, inputsIn, label, listsAround } from './inputs.js'
import { addToBarcode, currentObject, imageFor, type Size } from './objects.js'
import { canHaveFields } from './places.js'
import { setRepeat } from './repeating.js'
import { isBarcode, marks, newTable, nodes, schema, type Settings } from './schema.js'
import { cursorAt, settingsOf } from './select.js'
import { canRepeat, selectedRows } from './tables.js'
import { canHaveTable, makeRoom, makeRoomForText } from './typing.js'

const { paragraph, table, table_row, table_cell, variable, page_field } = nodes

/** Puts something into the text at the cursor. */
export function insertInline(node: Node): Command {
  return (state, dispatch) => {
    const tr = makeRoomForText(state)
    if (!tr) return false
    const marks = tr.storedMarks ?? state.storedMarks ?? tr.selection.$from.marks()
    dispatch?.(tr.replaceSelectionWith(node.mark(marks), false).ensureMarks(marks).scrollIntoView())
    return true
  }
}

export const insertField = (field: PageField | EntryField): Command => insertInline(page_field.create({ field }))

/** Inserts a field to fill in at the cursor, or behind the selected one. What is around it says what it's about. */
export function insertFormField(field: Node): Command {
  return (state, dispatch) => {
    if (!canHaveFields(state.selection.$from)) return false
    const tr = behindField(state) ?? makeRoomForText(state)
    if (!tr) return false
    const marks = tr.storedMarks ?? state.storedMarks ?? tr.selection.$from.marks()
    tr.replaceSelectionWith(field.mark(marks), false)
    const pos = tr.selection.from - 1
    introduce(tr, pos)
    dispatch?.(tr.setSelection(NodeSelection.create(tr.doc, pos)).scrollIntoView())
    return true
  }
}

/** If a field in the text is selected, the cursor goes behind it, with a gap. */
function behindField(state: EditorState): Transaction | undefined {
  const { node, pos } = currentField(state) ?? {}
  if (!node?.isInline) return undefined
  const { tr } = state
  const end = endOfField(state.doc.resolve(pos!))
  const { parent, parentOffset } = state.doc.resolve(end)
  const [spaces] = /^\s*/.exec(parent.textBetween(parentOffset, parent.content.size, '', '-'))!
  const gap = ' '.repeat(Math.max(0, 3 - spaces.length))
  if (gap) tr.insert(end, schema.text(gap, node.marks))
  return tr.setSelection(cursorAt(tr.doc, end + gap.length + spaces.length))
}

/** What is selected stays, because that's usually what repeats. */
export const insertEntryNumber: Command = (state, dispatch) => {
  const start = state.tr.setSelection(cursorAt(state.doc, state.selection.from))
  return insertField('entry-number')(state.apply(start), dispatch)
}

/** Entries only have a number in what repeats for a list. */
export function canNumberEntries(state: EditorState): boolean {
  return listsAround(state.selection.$from, settingsOf(state).inputs).length > 0
}

/** Fields of a list only work in what repeats for it, or in a table row that could. */
export function canInsertVariable(state: EditorState, name: string): boolean {
  const { inputs } = settingsOf(state)
  const { input, lists = [] } = findInput(inputs, name) ?? {}
  if (input && !fitsField(state, name, input)) return false
  if (lists.length === 0) return true
  const place = currentField(state) || isForBarcode(state, input) ? state : withRoom(state)
  const around = listsAround(place.selection.$from, inputs)
  return lists.every((list) => around.includes(list)) || canStartRepeating(place)
}

/** What the template is like when something comes into the text: what was selected has gone, maybe with what was around it. */
function withRoom(state: EditorState): EditorState {
  const tr = state.selection.empty ? undefined : makeRoomForText(state)
  return tr ? EditorState.create({ doc: tr.doc, selection: tr.selection }) : state
}

/** Whether the selected field can start with what an input has, if there's one. */
export function fitsField(state: EditorState, name: string, { type }: Input): boolean {
  const field = currentField(state)
  return !field || takesInput(state, field, name, type)
}

/** Whether an input goes into the selected barcode instead of the text. */
function isForBarcode(state: EditorState, input: Input | undefined): boolean {
  const { node } = currentObject(state) ?? {}
  return node !== undefined && isBarcode(node.type) && input?.type !== 'image'
}

/** Whether the cursor is in a table row that doesn't repeat yet, but could. */
function canStartRepeating(state: EditorState): boolean {
  return canRepeat(state) && selectedRows(state).every(({ node }) => node.attrs.repeat === null)
}

/**
 * Inserts a variable, or puts it into the selected barcode or field. For the field of a list, the row around it then
 * repeats. `room` is for images.
 */
export function insertVariable(name: string, room?: Size): Command {
  return (state, dispatch) => {
    if (!canInsertVariable(state, name)) return false
    const { inputs } = settingsOf(state)
    const { input, lists = [] } = findInput(inputs, name) ?? {}
    const format = usualFormat(state, name)
    const insert = (): Command => {
      if (input?.type === 'image') return insertInline(imageFor(name, room))
      if (currentField(state)) return fillFrom(name, input?.type ?? 'text', format)
      return isForBarcode(state, input) ? addToBarcode(name) : insertInline(variable.create({ name, format }))
    }
    return insert()(state, (tr) => {
      const list = lists.at(-1)
      const isMissing = list !== undefined && !listsAround(tr.selection.$from, inputs).includes(list)
      // The row with the cursor comes first of all that could repeat.
      if (isMissing) setRepeat(0, list)(state.apply(tr), (repeating) => repeating.steps.forEach((step) => tr.step(step)))
      dispatch?.(tr)
    })
  }
}

/** How an input is printed elsewhere in the document. Without that, dates get the usual format of its language. */
export function usualFormat(state: EditorState, name: string): Format | null {
  const { inputs, language } = settingsOf(state)
  let format: Format | null | undefined
  state.doc.descendants(({ type, attrs }) => {
    if (type === variable && attrs.name === name) format ??= attrs.format
    return format === undefined
  })
  const isDate = findInput(inputs, name)?.input.type === 'date'
  return format === undefined ? (isDate ? usualDate(language) : null) : format
}

/** Inserts a block below the current one, or in its place if that is an empty line, and moves the cursor into it. */
function insertBlock(state: EditorState, node: Node): Transaction | undefined {
  const tr = makeRoom(state)
  if (!tr) return undefined
  const { $from } = tr.selection
  const isEmptyLine = $from.parent.content.size === 0
  const pos = isEmptyLine ? $from.before() : $from.after()
  const { when } = $from.parent.attrs
  if (isEmptyLine) tr.replaceWith(pos, $from.after(), node).setNodeAttribute(pos, 'when', when)
  else tr.insert(pos, node)
  return tr.setSelection(cursorAt(tr.doc, pos + 1)).scrollIntoView()
}

function cellStyle(settings: Settings): string {
  return 'noSpacing' in settings.styles ? 'noSpacing' : 'normal'
}

export function insertTable(rows: number, columns: number): Command {
  return (state, dispatch) => {
    if (!canHaveTable(state)) return false
    const cell = table_cell.create(null, paragraph.create({ style: cellStyle(settingsOf(state)) }))
    const row = table_row.create(null, Array.from({ length: columns }, () => cell))
    const attrs = { ...newTable, columns: Array.from({ length: columns }, () => 1) }
    const tr = insertBlock(state, table.create(attrs, Array.from({ length: rows }, () => row)))
    if (tr) dispatch?.(tr)
    return tr !== undefined
  }
}

/** The fields of a list that a table can show. */
function columnsOf(state: EditorState, list: string): Input[] {
  return inputsIn(settingsOf(state).inputs, list).filter((field) => field.type !== 'list')
}

export function canInsertList(state: EditorState, list: string): boolean {
  // Nothing repeats for a list twice.
  const isRepeated = listsAround(state.selection.$from, settingsOf(state).inputs).includes(list)
  return canHaveTable(state) && columnsOf(state, list).length > 0 && !isRepeated
}

/** Inserts a table with a heading row and a row that repeats for each entry of a list. */
export function insertList(list: string): Command {
  return (state, dispatch) => {
    if (!canInsertList(state, list)) return false
    const fields = columnsOf(state, list)
    const style = cellStyle(settingsOf(state))
    const cell = (field: Input, content: Node, background: string | null = null) => {
      const align = field.type === 'number' ? 'end' : null
      return table_cell.create({ background }, paragraph.create({ style, align }, content))
    }
    const value = ({ name, type }: Input) => {
      const input = fullName(list, name)
      return type === 'image' ? imageFor(input) : variable.create({ name: input, format: usualFormat(state, input) })
    }
    const bold = [marks.bold.create()]
    const headings = fields.map((field) => cell(field, schema.text(label(field.name), bold), '#EDF1F5'))
    const values = fields.map((field) => cell(field, value(field)))
    const attrs = { ...newTable, headerRows: 1, columns: fields.map((field) => (field.type === 'text' ? 2 : 1)) }
    const rows = [table_row.create(null, headings), table_row.create({ repeat: list }, values)]
    const tr = insertBlock(state, table.create(attrs, rows))
    if (tr) dispatch?.(tr)
    return tr !== undefined
  }
}
