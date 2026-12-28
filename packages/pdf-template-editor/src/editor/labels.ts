import type { Node, ResolvedPos } from 'prosemirror-model'
import { TableMap } from 'prosemirror-tables'
import { currentOriginal } from './originals.js'
import { pdfPageAround } from './places.js'
import { nodes } from './schema.js'
import { plainText } from './select.js'
import { tableRow } from './tables.js'

const { paragraph, table_cell, pdf_frame } = nodes

/** A name for the input that takes the place of a text: what stands next to the text, or what the text looks like. */
export function guessName($from: ResolvedPos, text: string): string {
  const kind = kindOf(text)
  if (kind === 'email' || kind === 'website') return kind
  const label = labelBefore($from) ?? labelInTable($from) ?? labelOnPdf($from) ?? labelAbove($from)
  return nameFrom(label) ?? kind ?? 'input'
}

/** `Invoice no.:` becomes `invoice_no`, and `Price (EUR)` becomes `price`. */
export function nameFrom(label: string | undefined): string | undefined {
  // Some of these signs can't be seen, but they make an emoji out of a letter or digit.
  const plain = label?.toLowerCase().replace(/['’\p{Me}\u{FE00}-\u{FE0F}]/gu, '')
  const text = plain?.replace(/\be-mail\b/g, 'email').replace(/(?<!\p{L})(\p{L})\.(?=\p{L}\b)/gu, '$1')
  // What is in brackets or behind a comma only says more about it.
  for (const part of [text?.replace(/\(.*?\)/gs, ' ').split(/[,;]/)[0], text]) {
    const words = part?.match(/[\p{L}\p{N}\p{M}]+/gu)
    if (words && /\p{L}/u.test(words.join(''))) return words.slice(0, 4).join('_')
  }
  return undefined
}

const month = String.raw`\p{L}{3,}\.?`
const kinds: [name: string, looks: RegExp][] = [
  ['email', /^\S+@\S+\.\w+$/],
  ['website', /^(https?:\/\/|www\.)\S+$/i],
  ['date', /^\d{1,4}([./-])\d{1,2}\1\d{1,4}$/],
  ['date', new RegExp(String.raw`^(\d{1,2}\.?[ -]${month}|${month} \d{1,2}),?[ -]\d{2,4}$`, 'u')],
  ['percentage', /^[-\u2212]?[\d.,]+\s?%$/],
  ['amount', /^(\p{Sc}\s?-?[\d.,'\u2019\s]+|-?[\d.,'\u2019\s]+\s?\p{Sc}|-?\d+([.,'\u2019\s]\d{3})*[.,]\d{2}|[A-Z]{3}\s-?[\d.,'\u2019\s]+|-?[\d.,'\u2019\s]+\s[A-Z]{3})$/u],
  ['phone', /^\+?[\d\s()./-]{8,}$/],
  ['number', /^#?\d+$/],
]

/** What a text seems to be, if that can be seen. */
export function kindOf(text: string): string | undefined {
  return kinds.find(([, looks]) => looks.test(text))?.[0]
}

/** How many words a label has at most, with and without a colon after it. */
const [MOST_MARKED, MOST_WORDS] = [5, 3]

const greeting = /^(dear|hello|hi)$/i
const linking = /(\s+(of|on|the|is|for|to|from|at|by|in|and|a|an))+$/i

/** The last words of a text if they say what comes next. In ordinary sentences, they don't. */
function asLabel(text: string): string | undefined {
  const trimmed = text.trim()
  const isMarked = /[:#=]$/.test(trimmed)
  const last = trimmed.replace(/[\s.:#=]+$/, '').split(/[:;,|]\s*|[.?!]\s+|\s{3,}/).at(-1)!
  const count = last.split(/\s+/).length
  if (!/\p{L}{2}/u.test(last) || count > (isMarked ? MOST_MARKED : MOST_WORDS)) return undefined
  if (greeting.test(last)) return 'name'
  return isMarked ? last : last.replace(linking, '')
}

/** What stands before the text in the same line. */
function labelBefore($from: ResolvedPos): string | undefined {
  const before = plainText($from.parent).slice(0, $from.parentOffset)
  return asLabel(before.split('\ufffc').at(-1)!)
}

/** The text above a cell in a heading, or else the one to its left. */
function labelInTable($from: ResolvedPos): string | undefined {
  const row = tableRow($from)
  if (!row) return undefined
  const { table, tablePos, node, index, isHeading } = row
  const map = TableMap.get(table)
  const column = map.findCell($from.before(-1) - tablePos - 1).left
  const cells = node.children.filter((_, i) => map.findCell(positionOf(table, index, i)).left < column)
  const beside = cells.map(spaced).filter(Boolean).at(-1)
  return (isHeading ? undefined : headingOf(table, column)) ?? (beside && asLabel(beside))
}

/** The text of a cell, with spaces between the paragraphs. */
const spaced = (cell: Node): string => cell.textBetween(0, cell.content.size, ' ', ' ').trim()

/** Where a cell starts, counted from the start of the table's content. */
export function positionOf(table: Node, row: number, cell: number): number {
  const sizeOf = (nodes: readonly Node[]) => nodes.reduce((sum, { nodeSize }) => sum + nodeSize, 0)
  return sizeOf(table.children.slice(0, row)) + 1 + sizeOf(table.child(row).children.slice(0, cell))
}

/** The heading of a column that is closest to the rows below. */
export function headingOf(table: Node, column: number): string | undefined {
  const { map, width } = TableMap.get(table)
  for (let row = table.attrs.headerRows - 1; row >= 0; row--) {
    const text = spaced(table.nodeAt(map[row * width + column]!)!)
    if (text) return text
  }
  return undefined
}

/** A line as it was in the PDF, in points from the top left corner of the page. */
export interface PdfLine {
  paragraph: Node
  from: number
  to: number
  left: number
  right: number
  y: number
  text: string
}

/** What stands to the left of the text on the page of a PDF, or directly above it. */
function labelOnPdf($from: ResolvedPos): string | undefined {
  const page = pdfPageAround($from)
  if (!page) return undefined
  const { parent, parentOffset } = $from
  const lines = linesOn(page.node)
  const own = lines.find((line) => line.paragraph === parent && line.from <= parentOffset && line.to > parentOffset)
  if (!own || plainText(parent).slice(own.from, parentOffset).trim()) return undefined
  const height: number = parent.attrs.lineHeight ?? 12
  const beside = lines.filter(({ y, right }) => Math.abs(y - own.y) < height / 3 && right < own.left + 1)
  const label = beside.sort((a, b) => b.right - a.right)[0]
  if (label) return asLabel(label.text)
  const isLinedUp = ({ left, right }: PdfLine) => Math.abs(left - own.left) < 4 || Math.abs(right - own.right) < 4
  const above = lines.filter((line) => line.y < own.y - 1 && line.y > own.y - 2.5 * height && isLinedUp(line))
  const next = above.sort((a, b) => b.y - a.y)[0]
  return next && !/\d/.test(next.text) ? asLabel(next.text) : undefined
}

/** The lines of text on a page of a PDF that are still as they were. */
export function linesOn(page: Node): PdfLine[] {
  const lines: PdfLine[] = []
  const add = (paragraph: Node, left: number) => {
    const text = plainText(paragraph)
    for (const { from, to, x, width, y } of currentOriginal(paragraph)?.lines ?? []) {
      lines.push({ paragraph, from, to, left: left + x, right: left + x + width, y, text: text.slice(from, to) })
    }
  }
  for (const frame of page.children.filter(({ type }) => type === pdf_frame)) {
    const start: number = frame.attrs.x
    for (const block of frame.children) {
      if (block.type === paragraph) {
        add(block, start)
        continue
      }
      const widths: number[] = block.attrs.columns
      const map = TableMap.get(block)
      block.descendants((cell, pos) => {
        if (cell.type !== table_cell) return true
        const before = widths.slice(0, map.findCell(pos).left).reduce((sum, width) => sum + width, 0)
        for (const paragraph of cell.children) add(paragraph, start + before)
        return false
      })
    }
  }
  return lines
}

/** A line above the text that ends with a colon, such as `Bill to:`. */
function labelAbove($from: ResolvedPos): string | undefined {
  const text = $from.node(-1).maybeChild($from.index(-1) - 1)?.textContent.trim()
  return text?.endsWith(':') ? asLabel(text) : undefined
}
