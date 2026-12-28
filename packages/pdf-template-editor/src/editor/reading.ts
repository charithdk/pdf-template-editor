import type { Node } from 'prosemirror-model'
import { NodeSelection, type Command } from 'prosemirror-state'
import type { Role } from '../types.js'
import { nameOfField } from './descriptions.js'
import type { Layout } from './layout.js'
import { blockNumber, blocksOf, BODY, isFloating, storyNode, storyStart, toPosition, type Block } from './places.js'
import { isBarcode, isField, nodes } from './schema.js'
import { settingsOf } from './select.js'
import { shorten, wordsToText } from './words.js'

const { paragraph, table, table_row, table_cell, figure, image, shape, variable, page_field } = nodes

/** Places are rounded, so heights that should be the same can differ a little. */
const TOLERANCE = 0.02

/** Longer texts are cut off, for example those of large tables. */
const LONGEST = 300

export type ReadingKind = 'heading' | 'text' | 'entry' | 'table' | 'image' | 'barcode' | 'field' | 'shape'

/** Something on a page that a screen reader reads. */
export interface Reading {
  kind: ReadingKind
  /** What it says. If something needs a description and has none, there's nothing. */
  text: string
  /** Whether it's only decoration, so that screen readers skip it. */
  isSkipped: boolean
  /** Where it is in the document. */
  from: number
  to: number
  /** Lets screen readers read it before what they read before it now. On the page, it stays where it is. */
  earlier?: Command
  /** The same with what they read after it. */
  later?: Command
}

/** What screen readers read on a page, in the order in which they do. That is the order in the document. */
export function readingOrder(doc: Node, layout: Pick<Layout, 'starts' | 'page'>, page: number): Reading[] {
  const start = storyStart(doc, BODY)
  const blocks = blocksOf(storyNode(doc, BODY))
  const heights = new Map(layout.starts(BODY, page))
  // A block can go on from the page before.
  const lines = layout.page(page).layers[1].text.filter(({ story }) => story === BODY)
  const first = lines.reduce((first, { paragraph }) => Math.min(first, paragraph), Infinity)
  const numbers = new Set(heights.keys())
  if (first < Infinity) numbers.add(blockNumber(doc.resolve(toPosition(doc, BODY, { paragraph: first, offset: 0 }))))
  return [...numbers]
    .sort((one, other) => one - other)
    .flatMap((number) => {
      const { node, pos } = blocks[number]!
      const found = readingsOf(doc, node, start + pos)
      if (!isFloating(node)) return found
      return found.map((reading) => (reading.isSkipped ? reading : { ...reading, ...movesOf(blocks, number, start, heights) }))
    })
}

function readingsOf(doc: Node, node: Node, pos: number): Reading[] {
  const { type, attrs } = node
  const text = isField(type) ? nameOfField(doc, pos) : textOf(doc, node, pos)
  const reading = (kind: ReadingKind, isSkipped = false): Reading => {
    return { kind, text, isSkipped, from: pos, to: pos + node.nodeSize }
  }
  if (type === paragraph) {
    const role: Role | undefined = settingsOf({ doc }).styles[attrs.style]?.role
    if (text) return [reading(role?.startsWith('heading') ? 'heading' : attrs.list ? 'entry' : 'text')]
    return node.children.some((child) => child.type === image) ? [reading('image', node.children.every(isDecoration))] : []
  }
  if (type === table && attrs.layout) {
    const cells: Reading[] = []
    node.descendants((child, offset) => {
      if (child.type !== table_cell) return
      const from = pos + 1 + offset
      const text = textOf(doc, child, from)
      if (text) cells.push({ kind: 'text', text, isSkipped: false, from, to: from + child.nodeSize })
    })
    return cells
  }
  if (type === table) return [reading('table')]
  if (type === figure) return [reading('image', attrs.decorative)]
  if (type === shape) return [reading('shape', !text)]
  return isBarcode(type) ? [reading('barcode')] : isField(type) ? [reading('field')] : []
}

const isDecoration = (node: Node) => (node.isText ? !node.text!.trim() : node.type !== image || node.attrs.decorative)

/** What a screen reader says for a part of a document. Fields are in brackets there, because they repeat what is beside them. */
export function textOf(
  doc: Node,
  node: Node,
  pos: number,
  textOfField: (field: Node, pos: number) => string = ({ attrs }, pos) => `[${nameOfField(doc, pos) || attrs.name}]`,
): string {
  const read = (node: Node, pos: number): string => {
    const { type, attrs } = node
    if (node.isText) return node.text!
    if (type === variable) return `{${attrs.name}}`
    if (type === page_field) return '#'
    if (type === figure || type === image) return attrs.decorative ? '' : ` ${wordsToText(attrs.alt)} `
    if (isBarcode(type)) return ` ${wordsToText(attrs.alt ?? attrs.content)} `
    if (isField(type)) return ` ${textOfField(node, pos)} `
    const parts: string[] = type === shape ? [wordsToText(attrs.alt)] : []
    node.forEach((child, offset) => parts.push(read(child, pos + 1 + offset)))
    if (node.inlineContent) return parts.join('')
    const separator = type === table || type === table_row ? ', ' : ' '
    return parts.map((part) => part.trim()).filter(Boolean).join(separator)
  }
  return shorten(read(node, pos), LONGEST)
}

/** How an object with a place of its own can be read at another time. `start` is where the blocks start in the document. */
function movesOf(
  blocks: readonly Block[],
  number: number,
  start: number,
  heights: ReadonlyMap<number, number>,
): Pick<Reading, 'earlier' | 'later'> {
  const [block, height] = [blocks[number]!, heights.get(number)!]
  const { wrap, origin, y = 0 } = block.node.attrs.placement
  const top = origin === 'page' ? y : height + y
  const endOf = ({ node, pos }: Block) => pos + node.nodeSize
  const areNeighbours = (first: number) => {
    const [one, other] = [blocks[first], blocks[first + 1]]
    return one !== undefined && other !== undefined && endOf(one) === other.pos
  }
  /** Moves it to where it belongs to the same block as this one, or to this one. */
  const moveTo = (pos: number, next: number): Command | undefined => {
    const nextHeight = heights.get(next)
    if (nextHeight === undefined) return undefined
    // Text only flows around what belongs to the same block or to one above it.
    const isTooHigh = wrap !== 'front' && wrap !== 'behind' && top < nextHeight - TOLERANCE
    return isTooHigh ? undefined : moveObject(start + block.pos, start + pos, height - nextHeight)
  }
  const moves: Pick<Reading, 'earlier' | 'later'> = {}
  const [before, after] = [number - 1, number + 1]
  const earlier = areNeighbours(before) && moveTo(blocks[before]!.pos, before)
  if (earlier) moves.earlier = earlier
  if (!areNeighbours(number)) return moves
  // Behind another object, it still belongs to the same block. Behind that block, it belongs to the next one.
  const isSwap = isFloating(blocks[after]!.node)
  const later = (isSwap || areNeighbours(after)) && moveTo(endOf(blocks[after]!), isSwap ? after : after + 1)
  if (later) moves.later = later
  return moves
}

/** Moves an object to another place in the document, but not on the page. `by` is how much higher the text starts there. */
function moveObject(pos: number, target: number, by: number): Command {
  return (state, dispatch) => {
    const node = state.doc.nodeAt(pos)!
    const { placement } = node.attrs
    const y = Math.round(((placement.y ?? 0) + by) * 100) / 100
    const next = placement.origin === 'page' ? node : node.type.create({ ...node.attrs, placement: { ...placement, y } }, node.content)
    const tr = state.tr.delete(pos, pos + node.nodeSize)
    const at = tr.mapping.map(target)
    dispatch?.(tr.insert(at, next).setSelection(NodeSelection.create(tr.doc, at)))
    return true
  }
}
