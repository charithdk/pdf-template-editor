import { Mark, type Attrs, type Node } from 'prosemirror-model'
import type { Original, OriginalLine } from '../types.js'

/** How much of the height of a line is above its baseline, in text from PDFs. The reader and the engine say the same. */
export const BASELINE = 0.8

/** The paragraph that each `original` belongs to. It says which text its lines are about, also once that has changed. */
const sources = new WeakMap<Original, Node>()

/** Notes what a paragraph is like that has just come from a PDF or a template. */
export function rememberOriginal(paragraph: Node): Node {
  const original = originalOf(paragraph)
  if (original) sources.set(original, paragraph)
  return paragraph
}

const originalOf = ({ attrs }: Node) => attrs.original as Original | null

/** For the second half of a paragraph that is split: it belongs below the first one, and has some of its lines. */
export function secondHalf(original: Original | null): Original | null {
  const source = original && sources.get(original)
  if (!source || !original.lines) return null
  const half = { lines: original.lines }
  sources.set(half, source)
  return half
}

/** Lines that are shorter than this could be found in the wrong place. */
const LEAST = 8

/** What a paragraph still has in common with the one in the PDF. */
export function currentOriginal(paragraph: Node): Original | undefined {
  const original = originalOf(paragraph)
  const source = original && sources.get(original)
  if (!source) return undefined
  if (paragraph === source || paragraph.eq(source)) return original
  const { label, lines: _lines, ...place } = original
  const lines = isPlacedAlike(paragraph.attrs, source.attrs) ? keptLines(original.lines ?? [], source, paragraph) : []
  return { ...place, ...(label !== undefined && { label }), ...(lines.length > 0 && { lines }) }
}

/** Whether the lines of two paragraphs can look the same. */
function isPlacedAlike(a: Attrs, b: Attrs): boolean {
  const others = ({ original: _original, spaceBefore: _before, spaceAfter: _after, when: _when, ...rest }: Attrs) => {
    return JSON.stringify(rest)
  }
  return others(a) === others(b)
}

function keptLines(lines: OriginalLine[], source: Node, paragraph: Node): OriginalLine[] {
  const [old, now] = [textOf(source), textOf(paragraph)]
  const least = Math.min(old.length, now.length)
  let end = 0
  while (end < least && old[old.length - 1 - end] === now[now.length - 1 - end]) end++
  let start = 0
  // If only the first words are gone, the rest can start with the same ones.
  while (end < now.length && start < least && old[start] === now[start]) start++
  end = Math.min(end, least - start)

  const endsLine = (text: string, position: number) => position === text.length || text[position] === '\n'
  const kept: OriginalLine[] = []
  // Where the last line that was kept ends.
  let last = 0
  let isNext = false
  for (const line of lines) {
    const { from, to, pieces, ...place } = line
    const length = to - from
    let position = -1
    if (to <= start) position = from
    else if (from >= old.length - end) position = from + now.length - old.length
    else {
      position = now.indexOf(old.slice(from, to), last)
      if (length < LEAST && !(isNext && position === last)) position = -1
    }
    // Text that was typed at the end of the last line belongs on the same line.
    isNext = position >= last && (!endsLine(old, to) || endsLine(now, position + length))
    if (!isNext) continue
    last = position + length
    const { isSame, isAlike } = compare(source, from, paragraph, position, length)
    if (isSame) kept.push({ from: position, to: last, ...place, ...(isAlike && pieces && { pieces }) })
  }
  return kept
}

/** The text of a paragraph, in which everything else also counts as one letter. */
function textOf(paragraph: Node): string {
  const other = (node: Node) => (node.type.name === 'line_break' ? '\n' : '\uffff')
  return paragraph.textBetween(0, paragraph.content.size, undefined, other)
}

/** Compares what isn't text in two paragraphs with the same text, such as page numbers, and then how everything looks. */
function compare(one: Node, from: number, other: Node, start: number, length: number): { isSame: boolean; isAlike: boolean } {
  let isAlike = true
  let done = 0
  while (done < length) {
    const [a, b] = [one.childAfter(from + done), other.childAfter(start + done)]
    const isSameContent = a.node && b.node && ((a.node.isText && b.node.isText) || a.node.mark([]).eq(b.node.mark([])))
    // A line with text that isn't always there can look like it did or not.
    if (!isSameContent || b.node!.marks.some(({ type }) => type.name === 'when')) return { isSame: false, isAlike: false }
    isAlike &&= Mark.sameSet(a.node!.marks, b.node!.marks)
    done = Math.min(a.offset + a.node!.nodeSize - from, b.offset + b.node!.nodeSize - start)
  }
  return { isSame: true, isAlike }
}
