import { Fragment, type Attrs, type Node, type ResolvedPos } from 'prosemirror-model'
import { NodeSelection, TextSelection, type Command, type EditorState } from 'prosemirror-state'
import type { Original, OriginalLine } from '../types.js'
import { BASELINE, currentOriginal, rememberOriginal } from './originals.js'
import { attrsFor, formatOf, type Styles } from './paragraphs.js'
import { blockDepth, blocksOf, frameAround, hasFields, isSection, pdfPageAround, withSections, type NodeAt } from './places.js'
import { isPartOfPdf, isSame, nodes, schema } from './schema.js'
import { currentPdfPage, cursorAt, selectedPart, settingsOf } from './select.js'
import { nextAttrs } from './typing.js'

// Commands for pages of PDFs, and for the text blocks, lines and pictures there.

const { paragraph, page_break, page_field, pdf_page, pdf_frame, pdf_shape } = nodes

/** What the toolbar shows about a page of a PDF. */
export interface PdfPageInfo {
  /** How many text blocks are at least partly selected. */
  blocks: number
  /** What is selected if it isn't text. */
  part: 'line' | 'area' | 'picture' | undefined
  canJoin: boolean
  canSplit: boolean
  /** Whether what is selected is on every page that this one goes on on. */
  isRepeated: boolean
  /** Whether it could be. What people fill in is only on one page. */
  canRepeat: boolean
  /** Whether it's the first page of something that repeats for a list. */
  isFirst: boolean
  isLast: boolean
}

export function describePdfPage(state: EditorState): PdfPageInfo | undefined {
  const page = currentPdfPage(state)
  if (!page) return undefined
  const parts = currentParts(state)
  const isAtEdge = (direction: Direction) => edgeOf(state.doc, page, direction, true).pos !== edgeOf(state.doc, page, direction).pos
  return {
    blocks: currentBlocks(state).length,
    part: kindOfPart(selectedPart(state)?.node),
    canJoin: joinBlocks(state),
    canSplit: splitBlock(state),
    isRepeated: parts.length > 0 && parts.every(({ node }) => node.attrs.repeat),
    canRepeat: !parts.some(({ node }) => hasFields(node)),
    isFirst: isAtEdge(-1),
    isLast: isAtEdge(1),
  }
}

export function kindOfPart(node: Node | undefined): PdfPageInfo['part'] {
  if (node?.type !== pdf_shape) return undefined
  const { rigid, width, height } = node.attrs
  return rigid ? 'picture' : Math.min(width, height) < 3 ? 'line' : 'area'
}

/** The text blocks of a page that are at least partly selected, from top to bottom. */
function currentBlocks({ selection: { $from, $to } }: EditorState): NodeAt[] {
  const page = pdfPageAround($from)
  const [first, last] = [frameAround($from), frameAround($to)]
  if (!page || !first || !last || pdfPageAround($to)!.pos !== page.pos) return []
  const all = framesOn(page).filter(({ pos }) => pos >= first.pos && pos <= last.pos)
  return all.sort((a, b) => a.node.attrs.y - b.node.attrs.y)
}

function framesOn({ node: page, pos }: NodeAt): NodeAt[] {
  const frames: NodeAt[] = []
  page.forEach((node, offset) => {
    if (node.type === pdf_frame) frames.push({ node, pos: pos + 1 + offset })
  })
  return frames
}

/** What can be on every page: the selected text blocks, or a line, area or picture. */
function currentParts(state: EditorState): NodeAt[] {
  const part = selectedPart(state)
  return part ? (part.node.type === pdf_shape ? [part] : []) : currentBlocks(state)
}

const endOf = ({ attrs }: Node): number => attrs.y + attrs.height
const round = (value: number) => Math.round(value * 100) / 100

type Change = (original: Original) => Original

/** A paragraph with other attributes, which still has the lines from the PDF that it had before. */
function changed(node: Node, attrs: Attrs, change: Change = (original) => original, content = node.content): Node {
  const original = currentOriginal(node)
  return rememberOriginal(paragraph.create({ ...node.attrs, ...attrs, original: original ? change(original) : null }, content))
}

function withFormat(node: Node, format: Parameters<typeof attrsFor>[1], styles: Styles, change?: Change): Node {
  const attrs = attrsFor(node, format, styles)
  return isSame({ ...node.attrs, ...attrs }, node.attrs) ? node : changed(node, attrs, change)
}

// Joining and splitting

/** Lines of text have some room above and below the letters. Text blocks that follow each other can overlap by that. */
const AIR = 3
/** The least height that a text block has in the PDF. */
const LEAST = 1

/** The text blocks that can become one: the selected ones, or the one with the cursor and the next one below it. */
function blocksToJoin(state: EditorState): [NodeAt, ...NodeAt[]] | undefined {
  const [first, ...others] = currentBlocks(state)
  if (!first) return undefined
  const all = [first, ...(others.length > 0 ? others : blockBelow(state, first))]
  const follows = ({ node }: NodeAt, i: number) => {
    const isPlain = node.children.every(({ type }) => type === paragraph)
    const isBelow = i === 0 || node.attrs.y >= endOf(all[i - 1]!.node) - AIR
    return isPlain && isBelow && node.attrs.repeat === first.node.attrs.repeat
  }
  return all.length > 1 && all.every(follows) ? (all as [NodeAt, ...NodeAt[]]) : undefined
}

function blockBelow({ selection }: EditorState, { node: { attrs }, pos }: NodeAt): NodeAt[] {
  const below = framesOn(pdfPageAround(selection.$from)!).filter((other) => {
    const { x, y, width } = other.node.attrs
    return other.pos !== pos && y >= attrs.y + attrs.height - AIR && x < attrs.x + attrs.width && x + width > attrs.x
  })
  return below.sort((a, b) => a.node.attrs.y - b.node.attrs.y).slice(0, 1)
}

/** Makes one text block out of several, so that text runs from one to the next. Everything stays where it is. */
export const joinBlocks: Command = (state, dispatch) => {
  const blocks = blocksToJoin(state)
  if (!blocks || !dispatch) return blocks !== undefined
  const { styles } = settingsOf(state)
  const [first] = blocks
  const left = Math.min(...blocks.map(({ node }) => node.attrs.x))
  const right = Math.max(...blocks.map(({ node }) => node.attrs.x + node.attrs.width))
  /** Where the text of each block starts in the new one. */
  const starts = new Map<NodeAt, number>()
  let size = 0
  /** From the end of the last block to the start of this one. */
  let above = 0
  const content = blocks.flatMap((block, i) => {
    starts.set(block, size)
    size += block.node.content.size
    const { children, attrs } = block.node
    const sides = { start: attrs.x - left, end: right - attrs.x - attrs.width }
    const moved = children.map((child, number) => inWiderBlock(child, sides, number === 0 ? above : 0, styles))
    if (i === blocks.length - 1) return moved
    const { spaceAfter } = formatOf(moved.at(-1)!, styles)
    above = blocks[i + 1]!.node.attrs.y - endOf(block.node) + spaceAfter
    return [...moved.slice(0, -1), withFormat(moved.at(-1)!, { spaceAfter: 0 }, styles)]
  })
  const place = { x: left, width: right - left, height: endOf(blocks.at(-1)!.node) - first.node.attrs.y }
  const { tr, selection } = state
  // From the end on, so that the others are still where they were.
  for (const block of [...blocks].sort((a, b) => b.pos - a.pos)) {
    const end = block.pos + block.node.nodeSize
    if (block === first) tr.replaceWith(block.pos, end, pdf_frame.create({ ...first.node.attrs, ...place }, content))
    else tr.delete(block.pos, end)
  }
  const start = tr.mapping.map(first.pos, -1) + 1
  const newPlace = (pos: number) => {
    const block = blocks.find((block) => pos > block.pos && pos < block.pos + block.node.nodeSize)!
    return start + starts.get(block)! + pos - block.pos - 1
  }
  const { from, anchor, head } = selection
  if (selection instanceof NodeSelection) tr.setSelection(NodeSelection.create(tr.doc, newPlace(from)))
  else tr.setSelection(TextSelection.create(tr.doc, newPlace(anchor), newPlace(head)))
  dispatch(tr)
  return true
}

/** The same paragraph with more space at its sides and above it, so that it's in the same place as before. */
function inWiderBlock(node: Node, { start, end }: { start: number; end: number }, above: number, styles: Styles): Node {
  const { indent, spaceBefore } = formatOf(node, styles)
  const sides = { ...indent, start: round(indent.start + start), end: round(indent.end + end) }
  return withFormat(node, { indent: sides, spaceBefore: round(spaceBefore + above) }, styles, ({ lines, ...place }) => {
    return { ...place, ...(lines && { lines: lines.map((line) => ({ ...line, x: round(line.x + start) })) }) }
  })
}

/** Makes two text blocks out of one, at the cursor. Each can then become longer or shorter on its own. */
export const splitBlock: Command = (state, dispatch) => {
  const { $from } = state.selection
  const { parent, parentOffset } = $from
  const block = frameAround($from)
  // Tables stay whole.
  const depth = blockDepth($from) + 1
  if (!block || $from.depth !== depth + 1) return false
  const { children, attrs } = block.node
  const isInside = parentOffset > 0 && parentOffset < parent.content.size
  const index = $from.index(depth)
  const at = parentOffset > 0 ? index + 1 : index
  if (at === 0 || (at === children.length && !isInside)) return false
  if (!dispatch) return true
  const { styles } = settingsOf(state)
  const halves = isInside ? halvesOf(parent, parentOffset, styles) : [parent]
  const all = [...children.slice(0, index), ...halves, ...children.slice(index + 1)]
  const [above, below] = [all.slice(0, at), all.slice(at)] as [Blocks, Blocks]
  const gap = isInside ? 0 : spaceBetween(above.at(-1)!, below[0], styles)
  above.push(withSpace(above.pop()!, { spaceAfter: 0 }, styles))
  below[0] = withSpace(below[0], { spaceBefore: 0 }, styles)

  // Where the first one ends and the second one starts in the PDF. New paragraphs weren't there, so they count as a part
  // of the one above them.
  let last = above.length - 1
  while (last >= 0 && !isKnown(above[last]!)) last--
  const { y = attrs.y, height = 0 } = (above[last]?.attrs.original ?? {}) as Original
  const top = topOf(below[0]) ?? attrs.y
  let end = y + height
  if (top > attrs.y) end = end <= top ? Math.max(top - gap, end) : top - gap
  else end -= gap + LEAST
  end = round(Math.max(end, y + LEAST))
  if (last >= 0 && y + height > end) {
    above[last] = changed(above[last]!, {}, (original) => ({ ...original, height: round(end - y) }))
  }
  const start = round(end + gap)
  const upper = pdf_frame.create({ ...attrs, height: round(end - attrs.y) }, above)
  const rest = round(Math.max(endOf(block.node) - start, LEAST))
  const lower = pdf_frame.create({ ...attrs, y: start, height: rest }, below)
  const tr = state.tr.replaceWith(block.pos, block.pos + block.node.nodeSize, [upper, lower])
  const isAtEnd = parentOffset > 0 && !isInside
  tr.setSelection(TextSelection.create(tr.doc, isAtEnd ? $from.pos : block.pos + upper.nodeSize + 2))
  dispatch(tr.scrollIntoView())
  return true
}

type Blocks = [Node, ...Node[]]

/** A paragraph or table with other space around it. */
function withSpace(node: Node, space: { spaceBefore?: number; spaceAfter?: number }, styles: Styles): Node {
  if (node.type === paragraph) return withFormat(node, space, styles)
  return 'spaceAfter' in space ? node.type.create({ ...node.attrs, ...space }, node.content) : node
}

/** Whether it's a paragraph whose place in the PDF is known. */
const isKnown = ({ type, attrs }: Node): boolean => type === paragraph && attrs.original?.height > 0

/** How far down on the page a paragraph starts in the PDF, if that's known. */
function topOf(node: Node): number | undefined {
  if (node.type !== paragraph) return node.attrs.original?.y
  const { y, lines } = currentOriginal(node) ?? {}
  const first = lines?.find((line) => line.from === 0)
  return y ?? (first && node.attrs.lineHeight && first.y - BASELINE * node.attrs.lineHeight)
}

/** The space between two blocks, as the engine works it out. */
function spaceBetween(above: Node, below: Node, styles: Styles): number {
  const after = above.type === paragraph ? formatOf(above, styles).spaceAfter : above.attrs.spaceAfter
  const before = below.type === paragraph ? formatOf(below, styles).spaceBefore : 0
  return before < 0 ? after + before : Math.max(after, before)
}

/** Both halves of a paragraph keep the lines that they still have. */
function halvesOf(node: Node, offset: number, styles: Styles): [Node, Node] {
  const linesFrom = (start: number, lines: OriginalLine[]) => {
    return lines.map((line) => ({ ...line, from: line.from - start, to: line.to - start }))
  }
  const upper = ({ lines = [], ...place }: Original) => ({ ...place, lines: lines.filter(({ to }) => to <= offset) })
  const lower = ({ lines = [] }: Original) => ({ lines: linesFrom(offset, lines.filter(({ from }) => from >= offset)) })
  return [
    changed(node, {}, upper, node.content.cut(0, offset)),
    changed(node, nextAttrs(node, offset, styles), lower, node.content.cut(offset)),
  ]
}

/** Deletes the text blocks that are at least partly selected. Everything else stays where it is. */
export const removeBlocks: Command = (state, dispatch) => {
  const blocks = currentBlocks(state).sort((a, b) => b.pos - a.pos)
  if (blocks.length === 0) return false
  const { tr } = state
  for (const { node, pos } of blocks) tr.delete(pos, pos + node.nodeSize)
  dispatch?.(tr.setSelection(cursorAt(tr.doc, blocks.at(-1)!.pos)).scrollIntoView())
  return true
}

// What is on every page

/**
 * Says whether what is selected is on every page that this one goes on on. Only there, page numbers count on. Everywhere
 * else, they become text, and `shown` says which numbers there are now.
 */
export function setRepeated(isRepeated: boolean, shown: [page: number, count: number]): Command {
  return (state, dispatch) => {
    const parts = currentParts(state)
    if (isRepeated && parts.some(({ node }) => hasFields(node))) return false
    const { tr } = state
    for (const { node, pos } of parts) {
      tr.setNodeAttribute(pos, 'repeat', isRepeated)
      if (isRepeated) continue
      node.descendants((child, offset) => {
        if (child.type !== paragraph) return true
        if (child.children.some(({ type }) => type === page_field)) {
          const at = tr.mapping.map(pos + 1 + offset)
          tr.replaceWith(at, at + child.nodeSize, withoutFields(child, shown))
        }
        return false
      })
    }
    dispatch?.(tr)
    return parts.length > 0
  }
}

/** The same paragraph with its page numbers as text. It still has the letters from the PDF if they show the same. */
function withoutFields(node: Node, shown: [page: number, count: number]): Node {
  const fields: { offset: number; text: string }[] = []
  const content: Node[] = []
  node.forEach((run, offset) => {
    const text = String(shown[run.attrs.field === 'page-number' ? 0 : 1])
    if (run.type === page_field) fields.push({ offset, text })
    content.push(run.type === page_field ? schema.text(text, run.marks) : run)
  })
  const newPlace = (place: number) => {
    return fields.reduce((sum, { offset, text }) => (offset < place ? sum + text.length - 1 : sum), place)
  }
  const lineOf = ({ numbers, pieces, ...line }: OriginalLine) => {
    const isAlike = !numbers || isSame(numbers, shown)
    return { ...line, from: newPlace(line.from), to: newPlace(line.to), ...(isAlike && pieces && { pieces }) }
  }
  return changed(node, {}, ({ lines = [], ...place }) => ({ ...place, lines: lines.map(lineOf) }), Fragment.from(content))
}

/** Parts of a page that are higher than this are behind everything else, such as a border around the page. */
const BEHIND = 0.7

/**
 * Where text starts and ends on the pages that a page goes on on: below what is repeated at the top, and above what is
 * repeated at the bottom. For pages that nobody has changed, the reader decides that in a similar way.
 */
export function roomOn(page: Node): { top: number; bottom: number } {
  const { height } = page.attrs
  const parts = page.children.filter((node) => isPartOfPdf(node) && node.attrs.height < BEHIND * height)
  const repeated = parts.filter(({ attrs }) => attrs.repeat)
  const others = parts.filter(({ attrs }) => !attrs.repeat)
  const yOf = ({ attrs }: Node): number => attrs.y
  const clamp = (value: number, least: number, most: number) => Math.max(least, Math.min(most, value))
  const most = 0.15 * height
  let top = Math.min(clamp(Math.min(height, ...parts.map(yOf)), 20, 80), most)
  const margin = Math.max(top, Math.min(36, most))
  const header = Math.max(0, ...repeated.map(endOf).filter((end) => end <= height / 2))
  if (header > 0) {
    const next = Math.min(height, ...others.map(yOf).filter((y) => y >= header - 2))
    top = Math.max(top, clamp(next, header + 2, header + 30))
  }
  const footer = Math.min(height, ...repeated.map(yOf).filter((y) => y >= height / 2))
  const lowest = Math.max(0, ...others.map(endOf))
  const bottom = footer < height ? footer : Math.min(height, Math.max(lowest, height - margin))
  return { top: round(top), bottom: round(Math.max(bottom, top + 1)) }
}

// Whole pages

/** To what is before something, or to what is after it. */
type Direction = -1 | 1

/** Where a page of a PDF starts or ends. Outside, that's where everything does that repeats and starts or ends with it. */
function edgeOf(doc: Node, { node, pos }: NodeAt, direction: Direction, isOutside = false): ResolvedPos {
  let $edge = doc.resolve(direction < 0 ? pos : pos + node.nodeSize)
  while (isOutside && isSection($edge.parent) && $edge.pos === (direction < 0 ? $edge.start() : $edge.end())) {
    $edge = doc.resolve(direction < 0 ? $edge.before() : $edge.after())
  }
  return $edge
}

/**
 * Adds an empty page before or after a page of a PDF. If that one repeats for a list, the new page does so, too, unless it
 * goes outside, before or after all entries.
 */
export function addPage(direction: Direction, isOutside = false): Command {
  return (state, dispatch) => {
    const page = currentPdfPage(state)
    if (!page) return false
    const { tr } = state
    const { pos, nodeBefore, nodeAfter } = edgeOf(tr.doc, page, direction, isOutside)
    const beside = direction < 0 ? nodeBefore : nodeAfter
    const neighbour = isSection(beside) ? blocksOf(beside!).at(direction < 0 ? -1 : 0)!.node : beside
    const [line, end] = [paragraph.create(), page_break.create()]
    // Text that is already there stays on its own page.
    const blocks = !neighbour || neighbour.type === pdf_page ? [line] : direction < 0 ? [end, line] : [line, end]
    tr.insert(pos, blocks)
    const at = pos + (blocks[0] === end ? end.nodeSize : 0) + 1
    dispatch?.(tr.setSelection(TextSelection.create(tr.doc, at)).scrollIntoView())
    return true
  }
}

/** Deletes a page of a PDF. */
export const removePage: Command = (state, dispatch) => {
  const page = currentPdfPage(state)
  if (!page) return false
  const { tr } = state
  const [start, end] = withSections(tr.doc, page.pos, page.pos + page.node.nodeSize)
  const isAll = tr.doc.resolve(start).parent.childCount === 1
  if (isAll) tr.replaceWith(start, end, paragraph.create())
  else tr.delete(start, end)
  dispatch?.(tr.setSelection(cursorAt(tr.doc, start)).scrollIntoView())
  return true
}
