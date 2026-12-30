import type { Node } from 'prosemirror-model'
import {
  BODY,
  EVEN_FOOTER,
  EVEN_HEADER,
  FIRST_FOOTER,
  FIRST_HEADER,
  FOOTER,
  HEADER,
  hasStory,
  storyNode,
  storyStart,
  type Story,
} from './places.js'
import { isPartOfPdf, nodes, piecesOf } from './schema.js'

/** A part of the document, by where it starts and ends. */
export interface Span {
  from: number
  to: number
}

const storyNames = new Map<string, Story>([
  ['body', BODY],
  ['header', HEADER],
  ['footer', FOOTER],
  ['firstPage.header', FIRST_HEADER],
  ['firstPage.footer', FIRST_FOOTER],
  ['evenPages.header', EVEN_HEADER],
  ['evenPages.footer', EVEN_FOOTER],
])

/** Which children the steps of a path count. */
const counted: Record<string, (child: Node) => boolean> = {
  content: () => true,
  rows: () => true,
  cells: () => true,
  frames: ({ type }) => type === nodes.pdf_frame,
  shapes: ({ type }) => type === nodes.pdf_shape,
  objects: (child) => !isPartOfPdf(child),
}

/**
 * Finds what a path of the template leads to, such as `body[2].rows[0].cells[1].content[0].content[3]`. If that has no
 * place of its own, such as a part of a description, it's what it belongs to. Nothing is found for the title, styles and
 * everything else that isn't in the text.
 */
export function spanOf(doc: Node, path: string): Span | undefined {
  const [, name = '', steps = ''] = /^([\w.]+?)(\[.*)$/.exec(path) ?? []
  const story = storyNames.get(name)
  if (story === undefined || !hasStory(doc, story)) return undefined
  return follow(storyNode(doc, story), storyStart(doc, story), `.content${steps}`)
}

function follow(parent: Node, start: number, path: string): Span | undefined {
  const [step = '', name = '', index] = /^\.(\w+)\[(\d+)\]/.exec(path) ?? []
  const found = childrenOf(parent, name)[Number(index)]
  if (!found) return undefined
  const { from, to } = found
  return follow(parent.nodeAt(from)!, start + from + 1, path.slice(step.length)) ?? { from: start + from, to: start + to }
}

function childrenOf(parent: Node, name: string): Span[] {
  if (parent.isTextblock) return name === 'content' ? piecesOf(parent) : []
  const children: Span[] = []
  const isCounted = counted[name]
  parent.forEach((child, from) => void (isCounted?.(child) && children.push({ from, to: from + child.nodeSize })))
  return children
}
