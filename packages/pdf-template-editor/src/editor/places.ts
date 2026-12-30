import type { Attrs, Node, ResolvedPos } from 'prosemirror-model'

/** The parts of a page, with the numbers that the engine uses. */
export const BODY = 0
export const HEADER = 1
export const FOOTER = 2
/** The first page can have a header and footer of its own. */
export const FIRST_HEADER = 3
export const FIRST_FOOTER = 4
/** And so can the pages with an even number. */
export const EVEN_HEADER = 5
export const EVEN_FOOTER = 6
export type Story = 0 | 1 | 2 | 3 | 4 | 5 | 6

/** A place in the text as the engine counts: the number of a paragraph in its story and the distance from its start. */
export interface Place {
  paragraph: number
  offset: number
  /**
   * Whether the cursor stands at the end of the letter before it, not at the start of the one after it. That makes a
   * difference where a line wraps, and between Arabic and English.
   */
  trailing: boolean
}

/** What the stories are called in the document, by their numbers. */
export const storyTypes = ['body', 'header', 'footer', 'first_header', 'first_footer', 'even_header', 'even_footer'] as const

/** The story that a part of the document holds. */
export function storyOf({ type }: Node): Story {
  return (storyTypes as readonly string[]).indexOf(type.name) as Story
}

/** The stories that a document has, in its order. */
export function storiesOf(doc: Node): Story[] {
  return doc.children.map(storyOf)
}

const indexOf = (doc: Node, story: Story): number => doc.children.findIndex((node) => storyOf(node) === story)

export function hasStory(doc: Node, story: Story): boolean {
  return indexOf(doc, story) >= 0
}

/** Whether the first page has a header and footer of its own. */
export function hasFirstPage(doc: Node): boolean {
  return hasStory(doc, FIRST_HEADER)
}

/** Whether the pages with an even number have a header and footer of their own. */
export function hasEvenPages(doc: Node): boolean {
  return hasStory(doc, EVEN_HEADER)
}

/** The header that a page shows. Whether its number is even depends on that of the first page. */
export function headerOn(doc: Node, page: number): Story {
  if (page === 0 && hasFirstPage(doc)) return FIRST_HEADER
  return hasEvenPages(doc) && (doc.attrs.settings.pageNumbers.start + page) % 2 === 0 ? EVEN_HEADER : HEADER
}

export function footerOn(doc: Node, page: number): Story {
  const header = headerOn(doc, page)
  return header === FIRST_HEADER ? FIRST_FOOTER : header === EVEN_HEADER ? EVEN_FOOTER : FOOTER
}

/** Tells headers from footers. */
export function isHeader(story: Story): boolean {
  return story === HEADER || story === FIRST_HEADER || story === EVEN_HEADER
}

/** Whether a header or footer is the one that a page shows. */
export function isOnPage(doc: Node, story: Story, page: number): boolean {
  return story === (isHeader(story) ? headerOn(doc, page) : footerOn(doc, page))
}

export function storyNode(doc: Node, story: Story): Node {
  return doc.child(indexOf(doc, story))
}

/** Whether there's nothing in a story but empty lines. Tabs alone are nothing either. */
export function isEmpty(doc: Node, story: Story): boolean {
  return storyNode(doc, story).children.every((node) => {
    return node.isTextblock && node.children.every(({ text }) => text !== undefined && /^\t*$/.test(text))
  })
}

/** Whether there are pages that can have a header and footer. Those of existing PDFs only have what is on them. */
export function hasOwnPages(doc: Node): boolean {
  return blocksOf(storyNode(doc, BODY)).some(({ node }) => node.type.name !== 'pdf_page')
}

/** Where the content of a story starts in the document. */
export function storyStart(doc: Node, story: Story): number {
  const index = indexOf(doc, story)
  let start = 1
  for (let i = 0; i < index; i++) start += doc.child(i).nodeSize
  return start
}

/** The part around a position. Between two parts, it's the one that comes next, if there's one. */
export function storyAt($pos: ResolvedPos): Story {
  const { doc } = $pos
  return storyOf(doc.child(Math.min($pos.index(0), doc.childCount - 1)))
}

/** The text box around a position, by where it starts in the document. */
export function boxAround($pos: ResolvedPos): number | undefined {
  for (let depth = $pos.depth; depth > 0; depth--) {
    if ($pos.node(depth).type.name === 'shape') return $pos.before(depth)
  }
  return undefined
}

/** A part of the document and where it starts. */
export interface NodeAt {
  node: Node
  pos: number
}

/** Whether something repeats what is in it for a list. */
export function isSection(node: Node | null | undefined): boolean {
  return node?.type.name === 'section'
}

/** The depth of the block around a position that is directly in its story or in a section. Between blocks, there's none. */
export function blockDepth($pos: ResolvedPos): number {
  let depth = 2
  while (depth <= $pos.depth && isSection($pos.node(depth))) depth++
  return depth
}

/** The page of an existing PDF around a position. */
export function pdfPageAround($pos: ResolvedPos): NodeAt | undefined {
  return ancestor($pos, blockDepth($pos), 'pdf_page')
}

/** The text block of such a page around a position. */
export function frameAround($pos: ResolvedPos): NodeAt | undefined {
  return ancestor($pos, blockDepth($pos) + 1, 'pdf_frame')
}

/** The sections around a position, from the outside in. */
export function sectionsAround($pos: ResolvedPos): NodeAt[] {
  const sections: NodeAt[] = []
  for (let depth = 2; depth < Math.min(blockDepth($pos), $pos.depth + 1); depth++) {
    sections.push({ node: $pos.node(depth), pos: $pos.before(depth) })
  }
  return sections
}

function ancestor($pos: ResolvedPos, depth: number, type: string): NodeAt | undefined {
  const node = $pos.depth < depth ? undefined : $pos.node(depth)
  return node?.type.name === type ? { node, pos: $pos.before(depth) } : undefined
}

/** Widens a range of whole blocks to the sections that have nothing else in them. */
export function withSections(doc: Node, start: number, end: number): [start: number, end: number] {
  const $start = doc.resolve(start)
  const isAll = isSection($start.parent) && start === $start.start() && end === $start.end()
  return isAll ? withSections(doc, $start.before(), $start.after()) : [start, end]
}

/** A block of a story, which may be in sections. The engine only counts these. */
export interface Block extends NodeAt {
  /** The attributes of the sections around it, from the outside in. */
  sections: readonly Attrs[]
}

const blocks = new WeakMap<Node, readonly Block[]>()

/** The blocks of a story or section with their positions, which count from the start of its content. */
export function blocksOf(parent: Node): readonly Block[] {
  let found = blocks.get(parent)
  if (!found) {
    const none: readonly Attrs[] = []
    const all: Block[] = []
    parent.forEach((node, pos) => {
      if (!isSection(node)) return void all.push({ node, pos, sections: none })
      for (const block of blocksOf(node)) {
        all.push({ node: block.node, pos: pos + 1 + block.pos, sections: [node.attrs, ...block.sections] })
      }
    })
    found = all
    blocks.set(parent, found)
  }
  return found
}

/** The number of the block around a position, or of the next one after it. */
export function blockNumber($pos: ResolvedPos): number {
  const story = storyAt($pos)
  const pos = $pos.pos - storyStart($pos.doc, story)
  return countWhile(blocksOf(storyNode($pos.doc, story)), (block) => block.pos + block.node.nodeSize <= pos)
}

/** A field that people can fill in in the finished PDF. */
export interface FieldAt extends NodeAt {
  /** Whether it's in what is on every page that a page of a PDF goes on on. No field works there. */
  isOnAllPages: boolean
  /** The lists for which something around it repeats, from the outside in. */
  repeats: readonly string[]
}

/** What the engine counts in a story or a part of it. Positions and numbers count from its start. */
interface Contents {
  /** Where the text of each paragraph starts. */
  paragraphs: number[]
  /** Images, barcodes, fields and shapes with a place of their own. */
  objects: number[]
  parts: Part[]
  fields: FieldAt[]
}

/** Some of the paragraphs or objects of a story, by their numbers. The last one is the first after them. */
export type Range = readonly [first: number, end: number]

/** A part of a story that repeats or has a condition: something with a place of its own, or some text in a paragraph. */
export interface Part extends NodeAt {
  /** The numbers of the paragraphs and objects in it. */
  paragraphs: Range
  objects: Range
  /** Whether it's in a table cell or text box. */
  isInBox: boolean
}

// Nodes never change, so this is worked out only once, and after an edit only for what is around it.
const contents = new WeakMap<Node, Contents>()

function contentsOf(node: Node): Contents {
  const known = contents.get(node)
  if (known) return known
  const found: Contents = { paragraphs: [], objects: [], parts: [], fields: [] }
  const { paragraphs, objects, parts, fields } = found
  const isBox = node.type.name === 'table_cell' || node.type.name === 'shape'
  node.forEach((child, pos) => {
    if ('kind' in child.attrs && 'name' in child.attrs) fields.push({ node: child, pos, isOnAllPages: false, repeats: [] })
    if (child.isInline) {
      const hasWhen = child.marks.some(({ type }) => type.name === 'when')
      if (hasWhen) parts.push({ node: child, pos, paragraphs: [0, 1], objects: [0, 0], isInBox: false })
      return
    }
    const [firstParagraph, firstObject] = [paragraphs.length, objects.length]
    if (child.isTextblock) paragraphs.push(pos + 1)
    if (isObject(child)) objects.push(pos)
    const objectsBefore = objects.length
    const inside = contentsOf(child)
    for (const start of inside.paragraphs) paragraphs.push(pos + 1 + start)
    for (const start of inside.objects) objects.push(pos + 1 + start)
    const isFrame = child.type.name === 'pdf_frame'
    for (const field of inside.fields) {
      const repeats = typeof child.attrs.repeat === 'string' ? [child.attrs.repeat, ...field.repeats] : field.repeats
      const isOnAllPages = field.isOnAllPages || (isFrame && child.attrs.repeat)
      fields.push({ node: field.node, pos: pos + 1 + field.pos, isOnAllPages, repeats })
    }
    // On pages of PDFs, `repeat` can also say that something is on every page.
    if (typeof child.attrs.repeat === 'string' || child.attrs.when) {
      const ranges = { paragraphs: [firstParagraph, paragraphs.length], objects: [firstObject, objects.length] } as const
      parts.push({ node: child, pos, ...ranges, isInBox: isBox })
    }
    const shift = ([first, end]: Range, by: number): Range => [first + by, end + by]
    for (const part of inside.parts) {
      const ranges = { paragraphs: shift(part.paragraphs, firstParagraph), objects: shift(part.objects, objectsBefore) }
      parts.push({ node: part.node, pos: pos + 1 + part.pos, ...ranges, isInBox: part.isInBox || isBox })
    }
  })
  contents.set(node, found)
  return found
}

/** Everything in a story that repeats or has a condition, each before what is in it. Positions count from its start. */
export function partsOf(doc: Node, story: Story): readonly Part[] {
  return contentsOf(storyNode(doc, story)).parts
}

/** All fields that people can fill in in the finished PDF, as they come in the document, with the story of each. */
export function fieldsOf(doc: Node): (FieldAt & { story: Story })[] {
  return storiesOf(doc).flatMap((story) => {
    const { fields } = contentsOf(storyNode(doc, story))
    if (fields.length === 0) return []
    const start = storyStart(doc, story)
    return fields.map((field) => ({ ...field, pos: start + field.pos, story }))
  })
}

/** Whether there can be fields at a place. In headers, footers and what is on several pages, there can't. */
export function canHaveFields($pos: ResolvedPos): boolean {
  return storyAt($pos) === BODY && frameAround($pos)?.node.attrs.repeat !== true
}

/** Whether people can fill in something in a part of the document. */
export function hasFields(node: Node): boolean {
  return contentsOf(node).fields.length > 0
}

/** Whether something in the document repeats or has a condition. */
export function hasParts(doc: Node): boolean {
  return doc.children.some((story) => contentsOf(story).parts.length > 0)
}

/** Whether something is an image, barcode or shape with a place of its own. */
export function isObject(node: Node): boolean {
  return 'placement' in node.attrs
}

/** Whether text flows around, over or under an object. Otherwise it's in line with the paragraphs. */
export function isFloating(node: Node): boolean {
  return isObject(node) && node.attrs.placement !== null
}

/** The number of entries that are smaller than the wanted one, in a sorted list. */
function countBelow(sorted: number[], wanted: number): number {
  return countWhile(sorted, (entry) => entry < wanted)
}

/** The number of entries at the start of a list for which something is true. For all after them, it isn't. */
function countWhile<T>(list: readonly T[], isTrue: (entry: T) => boolean): number {
  let low = 0
  let high = list.length
  while (low < high) {
    const middle = (low + high) >> 1
    if (isTrue(list[middle]!)) low = middle + 1
    else high = middle
  }
  return low
}

/** The number of the first paragraph that starts at or after a position. */
export function paragraphAt(doc: Node, story: Story, pos: number): number {
  return countBelow(contentsOf(storyNode(doc, story)).paragraphs, pos - storyStart(doc, story))
}

/** Where the next paragraph starts, or the one before, in the same text box or outside of all of them. */
export function paragraphBeside($pos: ResolvedPos, direction: 1 | -1): number | undefined {
  const { doc } = $pos
  const [story, box] = [storyAt($pos), boxAround($pos)]
  const [start, { paragraphs }] = [storyStart(doc, story), contentsOf(storyNode(doc, story))]
  for (let i = paragraphAt(doc, story, $pos.start()) + direction; i in paragraphs; i += direction) {
    const pos = start + paragraphs[i]!
    if (boxAround(doc.resolve(pos)) === box) return pos
  }
  return undefined
}

export function toPlace($pos: ResolvedPos, trailing = false): Place {
  return { paragraph: paragraphAt($pos.doc, storyAt($pos), $pos.start()), offset: $pos.parentOffset, trailing }
}

export function toPosition(doc: Node, story: Story, place: Omit<Place, 'trailing'>): number {
  const { paragraphs } = contentsOf(storyNode(doc, story))
  const paragraph = Math.min(place.paragraph, paragraphs.length - 1)
  const start = storyStart(doc, story) + (paragraphs[paragraph] ?? 0)
  return start + Math.min(place.offset, doc.resolve(start).parent.content.size)
}

/** Where an object is, by its number in the story. */
export function objectPosition(doc: Node, story: Story, object: number): number | undefined {
  const pos = contentsOf(storyNode(doc, story)).objects[object]
  return pos === undefined ? undefined : storyStart(doc, story) + pos
}

export function objectNumber(doc: Node, pos: number): number {
  const story = storyAt(doc.resolve(pos))
  return countBelow(contentsOf(storyNode(doc, story)).objects, pos - storyStart(doc, story))
}

/**
 * The closest place for the cursor, first in the given direction. It's in the same text box, or outside of all, and on
 * the same page of a PDF. Without any text there, it's the position itself.
 */
export function cursorNear(doc: Node, pos: number, direction: 1 | -1 = 1): ResolvedPos {
  const $pos = doc.resolve(pos)
  if ($pos.parent.isTextblock) return $pos
  const story = storyAt($pos)
  const box = boxAround($pos)
  const { paragraphs } = contentsOf(storyNode(doc, story))
  const next = paragraphAt(doc, story, pos)
  const page = pdfPageAround($pos)
  const first = page ? paragraphAt(doc, story, page.pos) : 0
  const end = page ? paragraphAt(doc, story, page.pos + page.node.nodeSize) : paragraphs.length
  const start = storyStart(doc, story)
  const resolve = (paragraph: number) => doc.resolve(start + paragraphs[paragraph]!)
  const find = (direction: 1 | -1): ResolvedPos | undefined => {
    for (let i = direction > 0 ? next : next - 1; i >= first && i < end; i += direction) {
      const $start = resolve(i)
      if (boxAround($start) === box) return direction > 0 ? $start : doc.resolve($start.end())
    }
    return undefined
  }
  return find(direction) ?? find(direction > 0 ? -1 : 1) ?? $pos
}
