import type { EditorState } from 'prosemirror-state'
import { blankDocument, PDF_STYLE, pdfStyle } from '../src/blank.js'
import { fromNode } from '../src/editor/schema.js'
import type { Paragraph, PdfFrame, PdfPage, PdfShape, Table, TableCell, TableRow, TemplateDocument } from '../src/types.js'

// Pages of PDFs like the reader writes them. Every letter is 5 points wide, and every line 12 points high.

const LETTER = 5
const LINE = 12
/** How much of a line is above the baseline. */
const ABOVE = 0.8 * LINE

/** Gives every line of text another number. */
let pieces = 100

/** A paragraph whose first line starts at `y`. Each text is one line. */
export function text(lines: string | string[], y: number, given: Partial<Paragraph> = {}): Paragraph {
  const all = [lines].flat().map((line, i, all) => (i < all.length - 1 ? `${line} ` : line))
  let from = 0
  const original = all.map((line, i) => {
    const to = from + line.length
    const place = { from, to, x: 0, y: round(y + i * LINE + ABOVE), width: line.trimEnd().length * LETTER, pieces: [pieces++] }
    from = to
    return place
  })
  return {
    type: 'paragraph',
    style: PDF_STYLE,
    lineHeight: LINE,
    ...given,
    content: [{ text: all.join('') }],
    original: { y: round(y), height: all.length * LINE, lines: original },
  }
}

const round = (value: number) => Math.round(value * 100) / 100

/** Paragraphs below each other. Without a height, it ends with the last of them. */
export function frame(content: PdfFrame['content'], place: Partial<PdfFrame> = {}): PdfFrame {
  const [first, last] = [content[0]!, content.at(-1)!] as (Paragraph | Table)[]
  const { y = 0 } = first!.original!
  const end = last!.original!
  return { x: 50, y, width: 200, height: end.y! + end.height! - y, ...place, content }
}

/** A table with these heights and texts. A cell can have several lines, which are paragraphs of their own. */
export function table(y: number, rows: { height: number; cells: { lines: string[]; above: number }[]; shapes?: number[] }[]): Table {
  let top = y
  const written = rows.map(({ height, cells, shapes }): TableRow => {
    const start = top
    top += height
    return {
      height,
      original: { y: start, height, ...(shapes && { shapes }) },
      cells: cells.map(({ lines, above }): TableCell => {
        const content = lines.map((line, i) => {
          return text(line, start + above + i * LINE, i === 0 && above > 0 ? { spaceBefore: above } : {})
        })
        return { content: content.length > 0 ? content : [{ type: 'paragraph', style: PDF_STYLE, lineHeight: LINE }] }
      }),
    }
  })
  const columns = rows[0]!.cells.map(() => 100)
  return { type: 'table', columns, borders: 'none', cellPadding: { x: 0, y: 0 }, rows: written, original: { y, height: top - y } }
}

export function pdfPage(frames: PdfFrame[], shapes: PdfShape[] = [], page = 0): PdfPage {
  return { type: 'pdf-page', source: 'pdf/a.pdf', page, width: 600, height: 800, top: 40, bottom: 760, shapes, frames }
}

/** A template with these pages. */
export function pdfDocument(...body: TemplateDocument['body']): TemplateDocument {
  const blank = blankDocument()
  return { ...blank, styles: { ...blank.styles, [PDF_STYLE]: pdfStyle }, body }
}

/** The first page of a PDF, as a template would have it. */
export function pageIn(state: EditorState): PdfPage {
  return fromNode(state.doc).body.find((block) => block.type === 'pdf-page')!
}
