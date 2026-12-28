import type { Attrs, Fragment, Node, ResolvedPos } from 'prosemirror-model'
import type { Command, EditorState, Transaction } from 'prosemirror-state'
import {
  CellSelection,
  deleteColumn,
  deleteRow,
  goToNextCell,
  isInTable,
  mergeCells as mergeSelected,
  selectedRect,
  splitCell as splitSelected,
  TableMap,
  type Rect,
  type TableRect,
} from 'prosemirror-tables'
import type { Line, Table, TableCell, VerticalAlign } from '../types.js'
import { listsAround, listsFor } from './inputs.js'
import type { NodeAt } from './places.js'
import { isSame, nodes, type Settings } from './schema.js'
import { cursorAt } from './select.js'
import { emptyLike, removeTable } from './typing.js'

const { table_row, table_cell } = nodes

export interface TableRowInfo {
  node: Node
  pos: number
  /** The number of the row in its table. */
  index: number
  isHeading: boolean
  table: Node
  tablePos: number
}

/** The table row around a position. */
export function tableRow($pos: ResolvedPos): TableRowInfo | undefined {
  for (let depth = $pos.depth; depth > 0; depth--) {
    const node = $pos.node(depth)
    if (node.type === table_row) {
      const table = $pos.node(depth - 1)
      const index = $pos.index(depth - 1)
      const isHeading = index < table.attrs.headerRows
      return { node, pos: $pos.before(depth), index, isHeading, table, tablePos: $pos.before(depth - 1) }
    }
  }
  return undefined
}

/** Whether a table was found on a page of a PDF. Its lines are drawings there, so its columns stay as they are. */
export function isFromPdf(table: Node): boolean {
  return table.attrs.original !== null
}

/** Whether the cursor is in a table whose columns and lines can be changed. */
function isInOwnTable(state: EditorState): boolean {
  return isInTable(state) && !isFromPdf(selectedRect(state).table)
}

/** Marks transactions that lead to another cell. Screen readers don't read it by themselves, as they do with the arrow keys. */
export const TO_CELL = 'to-cell'

const leadsToCell =
  (command: Command): Command =>
  (state, dispatch) =>
    command(state, dispatch && ((tr) => dispatch(tr.setMeta(TO_CELL, true))))

/** Moves to the next cell. From the last one it goes on to a new row. */
export const nextCell: Command = leadsToCell((state, dispatch) => {
  if (!isInTable(state)) return false
  return goToNextCell(1)(state, dispatch) || addRow('after')(state, dispatch)
})

export const previousCell: Command = leadsToCell((state, dispatch) => {
  return isInTable(state) && (goToNextCell(-1)(state, dispatch) || true)
})

// Rows and columns

function emptyCopy({ attrs, firstChild }: Node, changes: Attrs): Node {
  return table_cell.create({ ...attrs, ...changes }, emptyLike(firstChild!, { original: null }))
}

/** The new row looks like its neighbour, but it only repeats if it's between two that repeat together. */
export function addRow(side: 'before' | 'after'): Command {
  return (state, dispatch) => {
    if (!isInTable(state)) return false
    const { table, tableStart, map, top, bottom } = selectedRect(state)
    const { headerRows } = table.attrs
    const index = side === 'before' ? top : bottom
    // The first row below the headings is an ordinary one, so it looks like the next row.
    const isBelowHeadings = side === 'after' && bottom === headerRows
    const model = isBelowHeadings && bottom < map.height ? bottom : side === 'before' ? top : bottom - 1
    const { tr } = state
    const pos = insertRow(tr, tableStart - 1, index, model)
    if (index < headerRows) tr.setNodeAttribute(tableStart - 1, 'headerRows', headerRows + 1)
    dispatch?.(tr.setSelection(cursorAt(tr.doc, pos + 1)).scrollIntoView())
    return true
  }
}

/** Adds an empty row that looks like another one, and says where. Cells from above that reach below it get higher. */
function insertRow(tr: Transaction, tablePos: number, index: number, model: number): number {
  const table = tr.doc.nodeAt(tablePos)!
  const map = TableMap.get(table)
  const start = tablePos + 1
  const pos = start + table.children.slice(0, index).reduce((sum, row) => sum + row.nodeSize, 0)
  // Below the headings, nothing looks like them.
  const isPlain = model < table.attrs.headerRows && index >= table.attrs.headerRows
  const cells: Node[] = []
  for (let column = 0; column < map.width; ) {
    const pos = map.map[model * map.width + column]!
    const cell = table.nodeAt(pos)!
    const rect = map.findCell(pos)
    if (rect.top < index && rect.bottom > index) tr.setNodeAttribute(start + pos, 'rowspan', cell.attrs.rowspan + 1)
    else cells.push(emptyCopy(cell, { rowspan: 1, ...(isPlain && { background: null }) }))
    column = rect.right
  }
  const { height, original } = table.child(model).attrs
  // Rows that a cell reaches across are always shown together.
  const when = isCrossed(map, index) ? table.child(index).attrs.when : null
  const repeat = repeatBetween(tr.doc, tablePos, index)
  tr.insert(pos, table_row.create({ height, repeat, when, original: isPlain ? null : original }, cells))
  return pos
}

/** The list for which two rows next to each other repeat together, if they do. They can be for other lists inside of it. */
function repeatBetween(doc: Node, tablePos: number, index: number): string | null {
  const { inputs } = doc.attrs.settings as Settings
  const table = doc.nodeAt(tablePos)!
  const around = listsAround(doc.resolve(tablePos), inputs)
  const [above, below] = [index - 1, index].map((row) => {
    const { repeat } = table.maybeChild(row)?.attrs ?? {}
    return repeat ? listsFor(inputs, repeat).filter((list) => !around.includes(list)) : []
  })
  const end = above!.findIndex((list, i) => list !== below![i])
  return above!.slice(0, end < 0 ? above!.length : end).at(-1) ?? null
}

/**
 * Puts pasted cells into a table from a PDF, from the selected one on. Its columns stay as they are, but it gets more rows
 * if there aren't enough.
 */
export function fillCells(state: EditorState, rows: readonly Node[]): Transaction {
  const { tr } = state
  const { tableStart, map, left, top } = selectedRect(state)
  const { width } = map
  for (let height = map.height; height < top + rows.length; height++) insertRow(tr, tableStart - 1, height, height - 1)
  const table = tr.doc.nodeAt(tableStart - 1)!
  const cells = TableMap.get(table).map
  const contents = new Map<number, Fragment>()
  let right = left
  rows.forEach((row, i) => {
    let column = left
    for (const cell of row.children) {
      const pos = column < width ? cells[(top + i) * width + column]! : undefined
      if (pos !== undefined && !contents.has(pos)) contents.set(pos, cell.content)
      column += cell.attrs.colspan
    }
    right = Math.max(right, Math.min(width, column))
  })
  for (const [pos, content] of [...contents].sort(([a], [b]) => b - a)) {
    const start = tableStart + pos + 1
    tr.replaceWith(start, start + table.nodeAt(pos)!.content.size, content)
  }
  const filled = TableMap.get(tr.doc.nodeAt(tableStart - 1)!).map
  const cellAt = (row: number, column: number) => tr.doc.resolve(tableStart + filled[row * width + column]!)
  return tr.setSelection(new CellSelection(cellAt(top, left), cellAt(top + rows.length - 1, right - 1)))
}

export function addColumn(side: 'before' | 'after'): Command {
  return (state, dispatch) => {
    if (!isInOwnTable(state)) return false
    const { table, tableStart, map, left, right } = selectedRect(state)
    const index = side === 'before' ? left : right
    const model = side === 'before' ? left : right - 1
    const { tr } = state
    for (let row = 0; row < map.height; ) {
      const pos = map.map[row * map.width + model]!
      const cell = table.nodeAt(pos)!
      const rect = map.findCell(pos)
      const isWider = rect.left < index && rect.right > index
      const at = tr.mapping.map(tableStart + (isWider ? pos : map.positionAt(row, index, table)))
      if (isWider) tr.setNodeAttribute(at, 'colspan', cell.attrs.colspan + 1)
      else tr.insert(at, emptyCopy(cell, { colspan: 1 }))
      row = rect.bottom
    }
    const { columns, headerColumns } = table.attrs as Required<Table>
    const widths = [...columns.slice(0, index), columns[model], ...columns.slice(index)]
    if (index < headerColumns) tr.setNodeAttribute(tableStart - 1, 'headerColumns', headerColumns + 1)
    dispatch?.(tr.setNodeAttribute(tableStart - 1, 'columns', widths).scrollIntoView())
    return true
  }
}

export const removeRows: Command = (state, dispatch) => {
  if (!isInTable(state)) return false
  const { table, tableStart, top, left, bottom } = selectedRect(state)
  if (top === 0 && bottom === table.childCount) return removeTable(state, dispatch)
  const { headerRows } = table.attrs
  const removedHeadings = Math.min(bottom, headerRows) - Math.min(top, headerRows)
  return deleteRow(state, (tr) => {
    tr.setNodeAttribute(tableStart - 1, 'headerRows', headerRows - removedHeadings)
    dispatch?.(toCell(tr, tableStart - 1, top, left).scrollIntoView())
  })
}

/** Puts the cursor into a cell, or into the last one if there aren't as many rows or columns any more. */
function toCell(tr: Transaction, tablePos: number, row: number, column: number): Transaction {
  const { map, width, height } = TableMap.get(tr.doc.nodeAt(tablePos)!)
  const cell = map[Math.min(row, height - 1) * width + Math.min(column, width - 1)]!
  return tr.setSelection(cursorAt(tr.doc, tablePos + 1 + cell))
}

export const removeColumns: Command = (state, dispatch) => {
  if (!isInTable(state)) return false
  const { table, tableStart, top, left, right, map } = selectedRect(state)
  if (left === 0 && right === map.width) return removeTable(state, dispatch)
  if (isFromPdf(table)) return false
  return deleteColumn(state, (tr) => {
    const { columns, headerColumns } = table.attrs as Required<Table>
    const removedHeadings = Math.min(right, headerColumns) - Math.min(left, headerColumns)
    tr.setNodeAttribute(tableStart - 1, 'columns', columns.filter((_, i) => i < left || i >= right))
    tr.setNodeAttribute(tableStart - 1, 'headerColumns', headerColumns - removedHeadings)
    dispatch?.(toCell(tr, tableStart - 1, top, left).scrollIntoView())
  })
}

/** The least width of a column, in points. */
const LEAST_COLUMN = 18

/** The widths of a table's columns in points, where the text is as wide as `room`. */
export function columnWidths({ columns, width = 1 }: Pick<Table, 'columns' | 'width'>, room: number): number[] {
  const sum = columns.reduce((sum, column) => sum + column, 0)
  return columns.map((column) => (column / sum) * width * room)
}

/** How narrow and how wide a column can get. */
export function columnLimits(widths: readonly number[], column: number, room: number): [least: number, most: number] {
  const [width, next] = [widths[column]!, widths[column + 1]]
  const total = widths.reduce((sum, width) => sum + width, 0)
  return [Math.min(LEAST_COLUMN, width), width + (next === undefined ? room - total : next - Math.min(LEAST_COLUMN, next))]
}

/** Makes a column wider or narrower. The next one gets what is left then. After the last one, the table itself changes. */
export function setColumnWidth(tablePos: number, column: number, width: number, room: number): Command {
  return (state, dispatch) => {
    const table = state.doc.nodeAt(tablePos)!.attrs as Table
    const widths = columnWidths(table, room)
    const [least, most] = columnLimits(widths, column, room)
    const change = Math.max(least, Math.min(most, width)) - widths[column]!
    const isLast = column === widths.length - 1
    widths[column]! += change
    if (!isLast) widths[column + 1]! -= change
    const share = isLast ? Math.min(1, widths.reduce((sum, width) => sum + width, 0) / room) : (table.width ?? 1)
    const columns = widths.map((width) => Math.round(width * 10) / 10)
    const { tr } = state
    tr.setNodeAttribute(tablePos, 'columns', columns).setNodeAttribute(tablePos, 'width', Math.round(share * 10000) / 10000)
    dispatch?.(tr)
    return true
  }
}

/** Makes the selected columns equally wide, or all if only one is selected. */
export const evenColumns: Command = (state, dispatch) => {
  if (!isInOwnTable(state)) return false
  const { table, tableStart, map, ...rect } = selectedRect(state)
  const [left, right] = rect.right - rect.left > 1 ? [rect.left, rect.right] : [0, map.width]
  const columns: number[] = table.attrs.columns
  const average = columns.slice(left, right).reduce((sum, width) => sum + width, 0) / (right - left)
  const widths = columns.map((width, i) => (i >= left && i < right ? average : width))
  dispatch?.(state.tr.setNodeAttribute(tableStart - 1, 'columns', widths))
  return true
}

// Merged cells

/** Cells can't be merged across the end of the headings, or across rows that aren't always shown together. */
function canSpan({ table, top, bottom }: TableRect): boolean {
  const { headerRows } = table.attrs
  const { repeat, when } = table.child(top).attrs
  const isTogether = ({ attrs }: Node) => attrs.repeat === repeat && isSame(attrs.when, when)
  return (top >= headerRows || bottom <= headerRows) && table.children.slice(top, bottom).every(isTogether)
}

export function canMergeCells(state: EditorState): boolean {
  const { selection } = state
  return selection instanceof CellSelection && isInOwnTable(state) && canSpan(selectedRect(state)) && mergeSelected(state)
}

export const mergeCells: Command = (state, dispatch) => {
  if (!canMergeCells(state)) return false
  const { table, tableStart, map, ...selected } = selectedRect(state)
  const { top, left, bottom, right } = selected
  const cellAt = (row: number, column: number) => map.map[row * map.width + column]!
  const pos = tableStart + cellAt(top, left)
  // The lines around all of them stay.
  const borders = {
    top: bordersOf(table, cellAt(top, left)).top,
    right: bordersOf(table, cellAt(top, right - 1)).right,
    bottom: bordersOf(table, cellAt(bottom - 1, left)).bottom,
    left: bordersOf(table, cellAt(top, left)).left,
  }
  return mergeSelected(state, (tr) => {
    dispatch?.(tr.setNodeAttribute(pos, 'borders', onlyLines(borders)).setSelection(cursorAt(tr.doc, pos + 1)))
  })
}

export function canSplitCell(state: EditorState): boolean {
  return isInOwnTable(state) && splitSelected(state)
}

/** Undoes the merging of a cell. The new cells look like it. */
export const splitCell: Command = (state, dispatch) => {
  if (!canSplitCell(state)) return false
  const { tableStart, map, left, top } = selectedRect(state)
  return splitSelected(state, (tr) => {
    dressNewCells(state, tr)
    dispatch?.(tr.setSelection(cursorAt(tr.doc, tableStart + map.map[top * map.width + left]! + 1)).scrollIntoView())
  })
}

/** Makes the paragraphs in cells that were added look like the one in the first of the selected cells. */
export function dressNewCells(state: EditorState, tr: Transaction): Transaction {
  const { table, tableStart, map, left, top } = selectedRect(state)
  const { attrs } = table.nodeAt(map.map[top * map.width + left]!)!.firstChild!
  const known = new Set(table.children.flatMap((row) => row.children))
  tr.doc.nodeAt(tableStart - 1)!.descendants((node, pos) => {
    if (node.type === table_row) return true
    // An empty paragraph has a size of 2.
    const isNew = !known.has(node) && node.content.size === 2
    if (isNew) tr.setNodeMarkup(tableStart + pos + 1, null, { ...attrs, list: null, original: null })
    return false
  })
  return tr
}

// How tables and cells look

type TableLook = 'align' | 'headerColumns' | 'layout' | 'borders' | 'borderColor' | 'borderWidth' | 'width' | 'cellPadding' | 'spaceAfter'

export function setTable(change: Partial<Pick<Table, TableLook>>): Command {
  return (state, dispatch) => {
    const row = tableRow(state.selection.$head)
    if (!row || isFromPdf(row.table)) return false
    dispatch?.(state.tr.setNodeMarkup(row.tablePos, null, { ...row.table.attrs, ...change }))
    return true
  }
}

/** The selected cells, or the one with the cursor. */
function eachCell(state: EditorState, visit: (cell: Node, pos: number, rect: Rect) => void): void {
  const { table, tableStart, map, ...rect } = selectedRect(state)
  for (const pos of map.cellsInRect(rect)) visit(table.nodeAt(pos)!, tableStart + pos, map.findCell(pos))
}

export function setCells(change: { background?: string | null; verticalAlign?: VerticalAlign }): Command {
  return (state, dispatch) => {
    if (!isInTable(state)) return false
    const { tr } = state
    eachCell(state, (cell, pos) => tr.setNodeMarkup(pos, null, { ...cell.attrs, ...change }))
    dispatch?.(tr)
    return true
  }
}

type Side = keyof NonNullable<TableCell['borders']>
type Lines = Partial<Record<Side, Line | null>>

const bordersOf = (table: Node, pos: number): Lines => table.nodeAt(pos)!.attrs.borders ?? {}
const onlyLines = (lines: Lines) => Object.fromEntries(Object.entries(lines).filter(([, line]) => line))

const opposite: Record<Side, Side> = { top: 'bottom', right: 'left', bottom: 'top', left: 'right' }

/** Which borders of the selected cells to change. `outside` are those around all of them, `inside` those between. */
export type BorderChoice = Side | 'all' | 'outside' | 'inside'

/**
 * Sets borders of the selected cells. Without a line, they look again like the table says. Only these cells know of the
 * line: a neighbour may be in a row that repeats, where the line would appear again and again.
 */
export function setBorders(choice: BorderChoice, line: Line | null): Command {
  return (state, dispatch) => {
    if (!isInOwnTable(state)) return false
    const { table, tableStart, map, ...selected } = selectedRect(state)
    const cells = map.cellsInRect(selected)
    const changes = new Map<number, Lines>()
    const set = (pos: number, side: Side, line: Line | null) => changes.set(pos, { ...changes.get(pos), [side]: line })
    for (const pos of cells) {
      const cell = map.findCell(pos)
      for (const side of ['top', 'right', 'bottom', 'left'] as const) {
        const isOutside = cell[side] === selected[side]
        if (!(choice === 'all' || choice === (isOutside ? 'outside' : 'inside') || (choice === side && isOutside))) continue
        set(pos, side, line)
        // What the cell on the other side of the line says about it could otherwise go first.
        for (const other of neighbours(map, cell, side)) if (!cells.includes(other)) set(other, opposite[side], null)
      }
    }
    const { tr } = state
    for (const [pos, change] of changes) {
      tr.setNodeAttribute(tableStart + pos, 'borders', onlyLines({ ...bordersOf(table, pos), ...change }))
    }
    dispatch?.(tr)
    return true
  }
}

/** The cells that touch one side of a cell. */
function neighbours(map: TableMap, { left, top, right, bottom }: Rect, side: Side): number[] {
  const beside: Record<Side, Rect> = {
    top: { left, right, top: top - 1, bottom: top },
    bottom: { left, right, top: bottom, bottom: bottom + 1 },
    left: { left: left - 1, right: left, top, bottom },
    right: { left: right, right: right + 1, top, bottom },
  }
  const rect = beside[side]
  const found = new Set<number>()
  for (let row = Math.max(0, rect.top); row < Math.min(map.height, rect.bottom); row++) {
    for (let column = Math.max(0, rect.left); column < Math.min(map.width, rect.right); column++) {
      found.add(map.map[row * map.width + column]!)
    }
  }
  return [...found]
}

// Rows for data

/** How many rows a heading has that at least goes over this many. If one of them repeats, it can't be a heading. */
export function smallestHeading(table: Node, rows: number = 1): number {
  const map = TableMap.get(table)
  while (isCrossed(map, rows)) rows++
  return table.children.slice(0, rows).some((row) => row.attrs.repeat) ? 0 : rows
}

/** The selected rows if they are at the top, or else the first one. */
function newHeading(state: EditorState): number {
  const { table, top, bottom } = selectedRect(state)
  return smallestHeading(table, top === 0 ? bottom : 1)
}

/** Makes the rows at the top headings, which are repeated on every page, or ordinary rows again. */
export const toggleHeadingRow: Command = (state, dispatch) => {
  if (!canToggleHeadingRow(state)) return false
  const { table, tableStart } = selectedRect(state)
  const headerRows = table.attrs.headerRows > 0 ? 0 : newHeading(state)
  dispatch?.(state.tr.setNodeAttribute(tableStart - 1, 'headerRows', headerRows))
  return true
}

export function canToggleHeadingRow(state: EditorState): boolean {
  return isInTable(state) && (selectedRect(state).table.attrs.headerRows > 0 || newHeading(state) > 0)
}

/** Whether a cell reaches from the row above this line into the one below. */
export function isCrossed(map: TableMap, row: number): boolean {
  if (row <= 0 || row >= map.height) return false
  const above = map.map.slice((row - 1) * map.width, row * map.width)
  return above.some((pos, column) => map.map[row * map.width + column] === pos)
}

/** The selected rows, or the one with the cursor, with those that a cell reaches into from there. */
export function selectedRows(state: EditorState): NodeAt[] {
  if (!isInTable(state)) return []
  const { table, tableStart, map, ...rect } = selectedRect(state)
  let { top, bottom } = rect
  while (isCrossed(map, top)) top--
  while (isCrossed(map, bottom)) bottom++
  const rows: NodeAt[] = []
  table.forEach((node, offset, i) => void (i >= top && i < bottom && rows.push({ node, pos: tableStart + offset })))
  return rows
}

/** Heading rows can't repeat. */
export function canRepeat(state: EditorState): boolean {
  return isInTable(state) && selectedRect(state).top >= selectedRect(state).table.attrs.headerRows
}

/** Puts right what doesn't work in a table, such as after pasting. Positions of other nodes stay the same. */
export function repairTable(tr: Transaction, table: Node, pos: number): void {
  const { columns, headerRows, headerColumns } = table.attrs as Required<Table>
  const map = TableMap.get(table)
  if (columns.length !== map.width) {
    const average = columns.reduce((sum, column) => sum + column, 0) / columns.length || 1
    tr.setNodeAttribute(pos, 'columns', Array.from({ length: map.width }, (_, i) => columns[i] ?? average))
  }
  let headings = Math.min(headerRows, table.childCount)
  while (isCrossed(map, headings)) headings--
  if (headings !== headerRows) tr.setNodeAttribute(pos, 'headerRows', headings)
  if (headerColumns > map.width) tr.setNodeAttribute(pos, 'headerColumns', map.width)
  // Rows that a cell reaches across are always shown together.
  let shown: Attrs = {}
  table.forEach(({ attrs }, offset, i) => {
    if (!isCrossed(map, i)) {
      let end = i + 1
      while (isCrossed(map, end)) end++
      const rows = table.children.slice(i, end)
      shown = (rows.find(({ attrs }) => attrs.repeat || attrs.when) ?? rows[0]!).attrs
    }
    const repeat = i < headings ? null : shown.repeat
    if (attrs.repeat !== repeat) tr.setNodeAttribute(pos + 1 + offset, 'repeat', repeat)
    if (!isSame(attrs.when, shown.when)) tr.setNodeAttribute(pos + 1 + offset, 'when', shown.when)
  })
}
