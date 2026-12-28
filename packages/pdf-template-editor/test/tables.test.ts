import type { Command } from 'prosemirror-state'
import { TableMap } from 'prosemirror-tables'
import { expect, test } from 'vitest'
import { insertList, insertTable, insertVariable } from '../src/editor/insert.js'
import { BODY, storyStart } from '../src/editor/places.js'
import { repeatTargets, setRepeat } from '../src/editor/repeating.js'
import * as tables from '../src/editor/tables.js'
import { blankDocument } from '../src/blank.js'
import { cursorAt } from '../src/editor/select.js'
import type { Block, TableCell } from '../src/types.js'
import { inputs, moveTo, open, openDocument, paragraph, run, show, tableOf, type } from './notation.js'

const { addRow, addColumn, removeRows, removeColumns, mergeCells, splitCell, setBorders, toggleHeadingRow } = tables
const line = { color: '#FF0000', width: 2 }
const cellsOf = (state: ReturnType<typeof open>): TableCell[][] => tableOf(state).rows.map((row) => row.cells)

test('Tab goes through the cells and adds a row at the end', () => {
  const state = run(open([['|a', 'b']], ''), tables.nextCell, tables.nextCell)
  expect(show(state)).toEqual([[['a', 'b'], ['|', '']], ''])
  expect(show(run(state, tables.previousCell, type('x')))).toEqual([[['a', 'x|'], ['', '']], ''])
})

test('inserts a table for a list', () => {
  const state = run(open('ab|cd'), insertList('items'))
  expect(show(state)).toEqual([
    'abcd',
    [
      ['noSpacing: |Unit price', 'noSpacing: Name'],
      ['noSpacing: {items.unit_price}', 'noSpacing: {items.name}'],
    ],
    '',
  ])
  expect(tableOf(state)).toMatchObject({ headerRows: 1, columns: [1, 2], rows: [{}, { repeat: 'items' }] })
  expect(show(run(open('ab', '|', 'cd'), insertTable(1, 2)))).toEqual(['ab', [['noSpacing: |', 'noSpacing: ']], 'cd'])
  expect(show(run(open('<rectangle: |>', ''), insertTable(1, 2)))).toEqual(['<rectangle: |>', ''])
})

test('a row repeats as soon as it shows a field of a list', () => {
  const state = run(open([['a', 'b'], ['|', '']], ''), insertVariable('items.name'))
  expect(show(state)).toEqual([[['a', 'b'], ['{items.name}|', '']], ''])
  expect(tableOf(state).rows.map((row) => row.repeat)).toEqual([undefined, 'items'])
  // It goes on repeating while the field is there.
  expect(tableOf(run(state, setRepeat(0, null))).rows[1]!.repeat).toBe('items')
  const removed = run(state, (state, dispatch) => {
    const { head } = state.selection
    dispatch?.(state.tr.delete(head - 1, head))
    return true
  })
  expect(tableOf(run(removed, setRepeat(0, null))).rows[1]).not.toHaveProperty('repeat')
  const plain = run(open([['|']], ''), insertVariable('customer.name'))
  expect(tableOf(plain).rows[0]).not.toHaveProperty('repeat')
})

test('fields of a list only replace what is selected if something still repeats there', () => {
  const insert = insertVariable('items.name')
  /** A table with a heading row and one that repeats, and a paragraph below. */
  const list = (...[heading, entry, below]: [string, string, string]) => {
    const cells = (text: string) => [{ content: [paragraph(text)] }]
    const rows = [{ cells: cells(heading) }, { repeat: 'items', cells: cells(entry) }]
    const body: Block[] = [{ type: 'table', columns: [1], headerRows: 1, rows }, paragraph(below)]
    return openDocument({ ...blankDocument(), inputs, body })
  }
  // It goes to the cell where the selection starts. Heading rows can't repeat.
  expect(insert(list('a[b', 'c]d', ''))).toBe(false)
  expect(show(run(list('a]b', 'c[d', ''), insert))).toEqual([[[''], ['{items.name}|']], ''])
  // Together with text next to it, the whole table goes.
  expect(insert(list('a', 'c[d', 'e]f'))).toBe(false)
  expect(show(run(list('a', 'c[d', 'e]f'), insertVariable('customer.name')))).toEqual(['{customer.name}|f'])

  expect(show(run(open({ items: ['a', 'b[c'] }, 'd]e'), insert))).toEqual([{ items: ['a', 'b{items.name}|'] }, 'e'])
  expect(insert(open({ items: ['[a', 'bc'] }, 'd]e'))).toBe(false)
  const rows = run(open([['a[b'], ['c]d'], ['e']], ''), insert)
  expect(show(rows)).toEqual([[['{items.name}|'], [''], ['e']], ''])
  expect(tableOf(rows).rows.map((row) => row.repeat)).toEqual(['items', undefined, undefined])
})

test('puts right what was only tried out before', () => {
  const state = run(open([['a|'], ['b']], ''))
  const pos = state.selection.$from.before(2)
  const { schema, tr } = state
  tr.insert(state.selection.from, schema.nodes.variable!.create({ name: 'items.name' })).setNodeAttribute(pos, 'headerRows', 5)
  const tried = state.apply(tr)
  expect(show(tried)).toEqual([[['aitems.name|'], ['b']], ''])
  expect(tableOf(tried).headerRows).toBe(2)
  expect(state.apply(tr).doc.eq(tried.doc)).toBe(true)
})

test('adds and removes rows and columns', () => {
  const state = run(open('|'), insertList('items'))
  const above = tableOf(run(state, addRow('before')))
  expect(above).toMatchObject({ headerRows: 2, rows: [{ cells: [{ background: '#EDF1F5' }, {}] }, {}, { repeat: 'items' }] })
  const below = tableOf(run(state, addRow('after')))
  expect(below.headerRows).toBe(1)
  expect(below.rows).toHaveLength(3)
  expect(below.rows[1]).not.toHaveProperty('repeat')
  expect(below.rows[1]!.cells[0]).toEqual({ content: [{ type: 'paragraph', style: 'noSpacing', align: 'end' }] })

  const wider = tableOf(run(state, addColumn('after')))
  expect(wider.columns).toEqual([1, 1, 2])
  expect(wider.rows.map((row) => row.cells.length)).toEqual([3, 3])
  expect(tableOf(run(state, removeColumns)).columns).toEqual([2])
  const onlyValues = tableOf(run(state, removeRows))
  expect(onlyValues).toMatchObject({ rows: [{ repeat: 'items' }] })
  expect(onlyValues).not.toHaveProperty('headerRows')
  expect(show(run(state, removeRows, removeRows))).toEqual(['|'])
  // The cursor stays in the table, also at its end.
  const large = open([['a', 'b'], ['c', 'd|']], '')
  expect(show(run(large, removeRows))).toEqual([[['a', '|b']], ''])
  expect(show(run(large, removeColumns))).toEqual([[['a'], ['|c']], ''])
  expect(show(run(state, removeColumns, removeColumns))).toEqual(['|'])
})

test('a heading row never repeats', () => {
  const state = run(open([['|'], ['']], ''), setRepeat(0, 'items'), toggleHeadingRow)
  expect(tableOf(state)).not.toHaveProperty('headerRows')
  expect(tableOf(state).rows[0]!.repeat).toBe('items')
  const heading = run(state, setRepeat(0, null), toggleHeadingRow)
  expect(tableOf(heading).headerRows).toBe(1)
  // Only the whole table can.
  expect(repeatTargets(heading).targets.map(({ kind }) => kind)).toEqual(['table'])
  // Several rows at once.
  const both = run(open([['a['], ['b]'], ['c']], ''), toggleHeadingRow)
  expect(tableOf(both).headerRows).toBe(2)
  expect(tableOf(run(both, toggleHeadingRow))).not.toHaveProperty('headerRows')
  // Only the first one if the cursor or the selected rows are further down.
  expect(tableOf(run(open([['a'], ['b'], ['c|']], ''), toggleHeadingRow)).headerRows).toBe(1)
  expect(tableOf(run(open([['a'], ['b['], ['c]']], ''), toggleHeadingRow)).headerRows).toBe(1)
})

test('heading columns stay the same ones', () => {
  const state = run(open([['a|', 'b', 'c']], ''), tables.setTable({ headerColumns: 2 }))
  const headings = (...commands: Command[]) => tableOf(run(state, ...commands)).headerColumns
  expect(headings(addColumn('before'))).toBe(3)
  expect(headings(addColumn('after'))).toBe(3)
  expect(headings(tables.nextCell, addColumn('after'))).toBe(2)
  expect(headings(removeColumns)).toBe(1)
  expect(headings(tables.nextCell, tables.nextCell, removeColumns)).toBe(2)
  expect(headings(removeColumns, removeColumns)).toBeUndefined()
})

test('merges and splits cells', () => {
  const merged = run(open([['a', 'b[', 'c'], ['d', 'e', 'f]'], ['g', 'h', 'i']], ''), mergeCells)
  expect(show(merged)).toEqual([[['a', '|b\nc\ne\nf'], ['d'], ['g', 'h', 'i']], ''])
  expect(cellsOf(merged)[0]![1]).toMatchObject({ colspan: 2, rowspan: 2 })
  const split = run(merged, setBorders('all', line), splitCell)
  expect(show(split)).toEqual([[['a', '|b\nc\ne\nf', ''], ['d', '', ''], ['g', 'h', 'i']], ''])
  // The new cells look like the one that was split.
  expect(cellsOf(split)[1]![2]!.borders).toEqual({ top: line, right: line, bottom: line, left: line })
  expect(tables.canSplitCell(split)).toBe(false)
  expect(tables.canMergeCells(open([['a|']], ''))).toBe(false)
})

test('cells of the headings are not merged with others', () => {
  const heading = run(open([['a[', 'b]'], ['c', 'd']], ''), toggleHeadingRow)
  expect(tables.canMergeCells(heading)).toBe(true)
  const down = open([['a[', 'b'], ['c]', 'd']], '')
  expect(tables.canMergeCells(down)).toBe(true)
  expect(tables.canMergeCells(run(down, (state, dispatch) => {
    dispatch?.(state.tr.setNodeAttribute(state.doc.child(0).nodeSize + 1, 'headerRows', 1))
    return true
  }))).toBe(false)
})

test('rows and columns next to merged cells', () => {
  const merged = run(open([['a[', 'b]', 'c'], ['d', 'e', 'f']], ''), mergeCells)
  // The merged cell is above both columns, so a column between them makes it wider.
  const down = run(merged, (state, dispatch) => {
    const { map } = TableMap.get(state.doc.child(1).firstChild!)
    const start = state.doc.child(0).nodeSize + 2
    dispatch?.(state.tr.setSelection(cursorAt(state.doc, start + map[3]! + 1)))
    return true
  })
  const wider = run(down, addColumn('after'))
  expect(show(wider)).toEqual([[['ab'.split('').join('\n'), 'c'], ['|d', '', 'e', 'f']], ''])
  expect(cellsOf(wider)[0]![0]!.colspan).toBe(3)
  expect(tableOf(wider).columns).toEqual([1, 1, 1, 1])
  expect(cellsOf(run(wider, removeColumns))[0]![0]!.colspan).toBe(2)

  const tall = run(open([['a[', 'b'], ['c]', 'd']], ''), mergeCells)
  const longer = run(tall, tables.nextCell, addRow('after'))
  expect(cellsOf(longer).map((cells) => cells.length)).toEqual([2, 1, 1])
  expect(cellsOf(longer)[0]![0]!.rowspan).toBe(3)
  // The row below the merged cell isn't part of it.
  expect(cellsOf(run(tall, addRow('after'))).map((cells) => cells.length)).toEqual([2, 1, 2])
})

test('the selected cells decide about their borders', () => {
  const borders = (state: ReturnType<typeof open>) =>
    cellsOf(state).map((row) => row.map((cell) => Object.keys(cell.borders ?? {}).sort().join(' ')))
  const state = run(open([['a[', 'b', 'c'], ['d', 'e', 'f'], ['g', 'h', 'i]']], ''), setBorders('all', line))
  const middle = run(state, moveTo(4, 0), setBorders('all', { color: '#0000FF', width: 1 }))
  expect(borders(middle)).toEqual([
    ['bottom left right top', 'left right top', 'bottom left right top'],
    ['bottom left top', 'bottom left right top', 'bottom right top'],
    ['bottom left right top', 'bottom left right', 'bottom left right top'],
  ])
  expect(borders(run(middle, setBorders('left', null)))[1]).toEqual(['bottom left top', 'bottom right top', 'bottom right top'])
  const block = open([['a[', 'b'], ['c', 'd]']], '')
  expect(borders(run(block, setBorders('outside', line)))).toEqual([
    ['left top', 'right top'],
    ['bottom left', 'bottom right'],
  ])
  expect(borders(run(block, setBorders('inside', line)))).toEqual([
    ['bottom right', 'bottom left'],
    ['right top', 'left top'],
  ])
  // The lines around the cells are still there when they become one.
  expect(borders(run(block, setBorders('outside', line), mergeCells))).toEqual([['bottom left right top'], []])
  expect(borders(run(block, setBorders('inside', line), mergeCells))).toEqual([[''], []])
})

test('looks of tables and cells', () => {
  const state = run(
    open([['a[', 'b]', 'c']], ''),
    tables.setCells({ background: '#FFEECC', verticalAlign: 'middle' }),
    tables.setTable({ borders: 'rows', width: 0.5, align: 'center' }),
  )
  expect(tableOf(state)).toMatchObject({ borders: 'rows', width: 0.5, align: 'center' })
  expect(cellsOf(state)[0]!.map((cell) => cell.background)).toEqual(['#FFEECC', '#FFEECC', undefined])
})

test('widths of columns', () => {
  const state = open([['a[', 'b]', 'c']], '')
  // The text is 300 points wide.
  const setWidth = (column: number, width: number) => tables.setColumnWidth(storyStart(state.doc, BODY), column, width, 300)
  const widths = (...commands: Command[]) => {
    const { columns, width = 1 } = tableOf(run(state, ...commands))
    return [...columns, width]
  }
  // The next column gets what is left, and always keeps a little.
  expect(widths(setWidth(0, 130))).toEqual([130, 70, 100, 1])
  expect(widths(setWidth(0, 500))).toEqual([182, 18, 100, 1])
  expect(widths(setWidth(1, 0))).toEqual([100, 18, 182, 1])
  // After the last one is the end of the table, which can't be wider than the text.
  expect(widths(setWidth(2, 40))).toEqual([100, 100, 40, 0.8])
  expect(widths(setWidth(2, 40), setWidth(2, 500))).toEqual([100, 100, 100, 1])
  expect(widths(setWidth(0, 130), tables.evenColumns)).toEqual([100, 100, 100, 1])
  expect(widths(setWidth(1, 130), tables.evenColumns)).toEqual([115, 115, 70, 1])
})

test('repairs tables that do not work', () => {
  const cell = { content: [] }
  const broken = openDocument({
    ...blankDocument(),
    body: [
      {
        type: 'table',
        columns: [1],
        headerRows: 1,
        rows: [{ repeat: 'items', cells: [{ rowspan: 2, content: [] }, cell] }, { repeat: 'items', cells: [cell, cell, cell] }],
      },
    ],
  })
  const { doc } = run(broken, type('x'))
  expect(tableOf({ ...broken, doc } as typeof broken)).toMatchObject({ columns: [1, 1, 1, 1] })
  expect(tableOf({ ...broken, doc } as typeof broken)).not.toHaveProperty('headerRows')
  expect(JSON.stringify(tableOf({ ...broken, doc } as typeof broken))).not.toContain('repeat')
})
