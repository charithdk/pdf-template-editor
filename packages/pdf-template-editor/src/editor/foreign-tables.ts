import type { Line, Table, TableCell } from '../types.js'
import { hexColor, points, round, type Css } from './css.js'
import { isSame } from './schema.js'

/** A cell of an HTML table, and which rows and columns it covers. */
interface Placed {
  element: HTMLTableCellElement
  row: number
  column: number
  rowspan: number
  colspan: number
}

/** Works out where the cells of a table are. Rows and columns in which no cell starts don't count. */
export function placeCells(rows: HTMLTableRowElement[]): { cells: Placed[]; columns: number } {
  const taken: boolean[][] = rows.map(() => [])
  const cells: Placed[] = []
  rows.forEach((tableRow, row) => {
    let column = 0
    for (const element of tableRow.cells) {
      while (taken[row]![column]) column++
      const { colSpan: colspan, rowSpan } = element
      const rowspan = Math.min(rowSpan || rows.length, rows.length - row)
      cells.push({ element, row, column, rowspan, colspan })
      for (let i = row; i < row + rowspan; i++) {
        for (let j = column; j < column + colspan; j++) taken[i]![j] = true
      }
      column += colspan
    }
  })
  const rowAt = counter(cells.map((cell) => cell.row))
  const columnAt = counter(cells.map((cell) => cell.column))
  return {
    columns: columnAt(Infinity),
    cells: cells.map(({ element, row, column, rowspan, colspan }) => {
      const [top, left] = [rowAt(row), columnAt(column)]
      return { element, row: top, column: left, rowspan: rowAt(row + rowspan) - top, colspan: columnAt(column + colspan) - left }
    }),
  }
}

/** Says how many different numbers there are below another one. */
function counter(numbers: number[]): (end: number) => number {
  const known = new Set(numbers)
  const counts = [0]
  for (let i = 0; counts.at(-1)! < known.size; i++) counts.push(counts[i]! + Number(known.has(i)))
  return (end) => counts[end] ?? known.size
}

/** The widths of the columns, as far as the cells say. */
export function columnWidths(cells: Placed[], columns: number, widthOf: (cell: Element) => number | undefined): (number | undefined)[] {
  return Array.from({ length: columns }, (_, column) => {
    const widths = cells.flatMap((cell) => (cell.column === column && cell.colspan === 1 ? (widthOf(cell.element) ?? []) : []))
    return widths.length > 0 ? Math.max(...widths) : undefined
  })
}

type Side = keyof NonNullable<TableCell['borders']>
const sides: [Side, opposite: Side, rows: number, columns: number][] = [
  ['top', 'bottom', -1, 0],
  ['right', 'left', 0, 1],
  ['bottom', 'top', 1, 0],
  ['left', 'right', 0, -1],
]
const keywords: Record<string, number> = { thin: 0.75, medium: 1.5, thick: 3 }

function lineOf(css: Css, side: Side): Line | undefined {
  const style = css[`border-${side}-style`]
  const given = css[`border-${side}-width`] ?? ''
  const width = keywords[given] ?? points(given) ?? 0
  if (!style || style === 'none' || style === 'hidden' || width === 0) return undefined
  return { color: hexColor(css[`border-${side}-color`]) ?? '#000000', width: Math.max(0.25, round(width, 0.25)) }
}

type Borders = NonNullable<TableCell['borders']>

/**
 * The borders of a table, and what is different for single cells. In HTML, often only one of two neighbours has the
 * line between them.
 */
export function readBorders(cells: Placed[], cssOf: (cell: Element) => Css): { table: Partial<Table>; cells: Borders[] } {
  const styles = cells.map((cell) => cssOf(cell.element))
  /** The style of the cell in each place. */
  const grid: Css[][] = []
  cells.forEach(({ row, column, rowspan, colspan }, i) => {
    for (let y = row; y < row + rowspan; y++) {
      for (let x = column; x < column + colspan; x++) (grid[y] ??= [])[x] = styles[i]!
    }
  })
  const lines = cells.map((cell, i) =>
    sides.map(([side, opposite, down, across]): Line | undefined => {
      const row = down > 0 ? cell.row + cell.rowspan : cell.row + down
      const column = across > 0 ? cell.column + cell.colspan : cell.column + across
      const neighbour = grid[row]?.[column]
      return lineOf(styles[i]!, side) ?? (neighbour && lineOf(neighbour, opposite))
    }),
  )
  const visible = lines.flat().filter((line) => line !== undefined)
  const isGrid = visible.length > cells.length * 2
  const common = visible[0] ?? { width: 0.5 }
  const usual = isGrid ? common : { width: 0 }
  return {
    table: { borders: isGrid ? 'grid' : 'none', borderColor: common.color ?? '#000000', borderWidth: common.width },
    cells: lines.map((lines) =>
      Object.fromEntries(
        sides.flatMap(([side], i) => {
          const line = lines[i] ?? { width: 0 }
          return isSame(line, usual) ? [] : [[side, line]]
        }),
      ),
    ),
  }
}
