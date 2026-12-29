import type { Node } from 'prosemirror-model'
import { describeCondition } from './conditions.js'
import { listsAround, whenOf } from './inputs.js'
import type { Box, Layout } from './layout.js'
import { storyName } from './names.js'
import { pdfPages } from './pdf-pages.js'
import {
  BODY,
  footerOn,
  headerOn,
  isEmpty,
  isFloating,
  isHeader,
  isSection,
  objectPosition,
  partsOf,
  stories,
  storyStart,
  toPlace,
  type Part,
  type Range,
  type Story,
} from './places.js'
import { isSame, type Settings } from './schema.js'

/** A line beside something that repeats or has a condition, or below such a piece of text. */
export interface Mark {
  /** Neighbours that repeat together or have the same condition share one, from the first to the last of them. */
  story: Story
  first: number
  last: number
  isRepeat: boolean
  isText: boolean
  /** The line itself, or where the text is. */
  boxes: Box[]
  title: string
  /** The same in a few words, if there's room for them beside the text: in one line or two. */
  name?: { repeat?: string; condition?: string; box: Box; lines: 1 | 2; isAfter: boolean }
}

/** Things on a page that help with editing but aren't printed. */
export interface Hints {
  marks: Mark[]
  /** Text boxes that nobody would see otherwise. */
  outlines: Box[]
  /** Images and shapes that have a condition and a place of their own. */
  conditional: Box[]
  edges: Edge[]
  /** Why there's an empty page. */
  note: string | undefined
}

/** Where the header ends or the footer starts. */
export interface Edge {
  name: 'header' | 'footer'
  label: string
  /** How to get there. */
  help: string
  y: number
}

const EXTRA_PAGE =
  'This page is only here to show the header and footer of the other pages. With the sample data, there aren’t any yet.'

// All in pixels: how far lines are from the text and from each other, how high names are, and their least width.
const DISTANCE = 6
const NAME_HEIGHT = 15
const LEAST_NAME = 28

/** `scale` says how many pixels a point has. */
export function hintsFor(page: number, layout: Layout, doc: Node, height: number, scale: number): Hints {
  const view = layout.page(page)
  const objects = view.layers.flatMap((layer) => layer.objects)
  const nodeOf = ({ story, object }: { story: Story; object: number }) => doc.nodeAt(objectPosition(doc, story, object)!)!
  const isInvisible = objects.filter((object) => {
    const { source, input, problem, paths } = object.drawing
    const isEmpty = source === null && input === undefined && problem === null
    return isEmpty && !paths.some(({ fill, stroke }) => fill !== null || stroke !== null)
  })
  const isConditional = objects.filter((object) => {
    const node = nodeOf(object)
    return isFloating(node) && node.attrs.when !== null
  })
  const boxOf = ({ x, y, width, height }: { x: number; y: number; width: number; height: number }): Box => [x, y, width, height]
  const edgeOf = (story: Story, y: number): Edge => ({
    name: isHeader(story) ? 'header' : 'footer',
    label: storyName(doc, story),
    help: `double-click to ${isEmpty(doc, story) ? 'write here' : 'edit'}`,
    y,
  })
  return {
    marks: stories.slice(0, doc.childCount).flatMap((story) => marksFor(page, story, layout, doc, height, scale)),
    outlines: isInvisible.map(boxOf),
    conditional: isConditional.map(boxOf),
    // Pages of existing PDFs have no header or footer.
    edges: view.pdf ? [] : [edgeOf(headerOn(doc, page), view.top), edgeOf(footerOn(doc, page), view.bottom)],
    note: layout.isExtra(page) ? EXTRA_PAGE : undefined,
  }
}

/** A paragraph, table cell or object on a page. */
interface Item {
  number: number
  x: number
  top: number
  bottom: number
  /** Whether it's somewhere on the page, and not in line with the text around it. */
  floats: boolean
}

interface Group {
  first: number
  last: number
  parts: Part[]
}

/** Puts neighbours together that look like one: with the same condition, or rows that repeat for the same list. */
function groupsOf(parts: readonly Part[]): Group[] {
  const groups: Group[] = []
  const byEnd = new Map<number, Group>()
  parts.forEach((part, i) => {
    const { node, pos } = part
    const group = byEnd.get(pos)
    const before = group?.parts.at(-1)!.node
    const isSameRepeat = before?.attrs.repeat === node.attrs.repeat && !isSection(before) && !isSection(node)
    const isLike = before?.isInline === node.isInline && isSameRepeat && isSame(whenOf(before!), whenOf(node))
    const joined = group && isLike ? group : { first: i, last: i, parts: [] }
    if (joined !== group) groups.push(joined)
    joined.last = i
    joined.parts.push(part)
    byEnd.set(pos + node.nodeSize, joined)
  })
  return groups
}

function marksFor(page: number, story: Story, layout: Layout, doc: Node, height: number, scale: number): Mark[] {
  const parts = partsOf(doc, story)
  const view = layout.page(page)
  const layer = view.layers[story === BODY ? 1 : 0]
  const { inputs } = doc.attrs.settings as Settings
  if (parts.length === 0) return []
  const start = storyStart(doc, story)
  const [distance, nameHeight] = [DISTANCE / scale, NAME_HEIGHT / scale]

  const isHere = (item: { story: Story }) => item.story === story
  const floats = layer.objects.map((object) => {
    return isHere(object) && isFloating(doc.nodeAt(objectPosition(doc, story, object.object)!)!)
  })
  const cells = layer.cells.filter(isHere).map(({ paragraph, x, y, height }): Item => {
    return { number: paragraph, x, top: y, bottom: y + height, floats: false }
  })
  const paragraphs = (layer.paragraphs ?? []).filter(isHere).map(({ paragraph, x, top, bottom, box }): Item => {
    return { number: paragraph, x, top, bottom, floats: box !== undefined && floats[box]! }
  })
  const objects = layer.objects.flatMap((object, i): Item[] => {
    const { x, y, height } = object
    return isHere(object) ? [{ number: object.object, x, top: y, bottom: y + height, floats: floats[i]! }] : []
  })
  if (paragraphs.length + objects.length === 0 && !view.pdf) return []

  const marks: Mark[] = []
  const markFor = ({ first, last, parts }: Group, boxes: Box[]): Mark => {
    const [{ node, pos }] = parts as [Part]
    const [when, repeat] = [whenOf(node), node.attrs.repeat as string | null | undefined]
    const lists = repeat ? [repeat] : listsAround(doc.resolve(start + pos), inputs)
    const condition = when && describeCondition(when, inputs)
    const title = repeat ? `Repeats for each entry of ${repeat}` : 'Shown'
    return {
      story,
      first,
      last,
      isRepeat: Boolean(repeat),
      isText: node.isInline,
      boxes,
      title: `${title}${condition ? `${repeat ? ',' : ''} only if ${condition}` : ''}`,
      name: {
        ...(repeat && { repeat }),
        ...(when && { condition: `if ${describeCondition(when, inputs, lists.at(-1))}` }),
        box: [0, 0, 0, 0],
        lines: 1,
        isAfter: false,
      },
    }
  }

  // Pages of PDFs are marked as a whole, at their left edge.
  const pdf = view.pdf && story === BODY ? pdfPages(doc).get(view.pdf.block) : undefined
  const isAroundPage = ({ node, pos }: Part) => {
    return pdf !== undefined && start + pos <= pdf.pos && start + pos + node.nodeSize >= pdf.pos + pdf.node.nodeSize
  }
  const groups = groupsOf(parts)
  const around = groups.filter(({ parts }) => parts.some(isAroundPage))
  around.forEach((group, i) => {
    const mark = markFor(group, [[distance * (i + 1), distance, 0, height - 2 * distance]])
    mark.name!.box = [distance * (around.length + 2), distance + i * nameHeight, 0, nameHeight]
    mark.name!.isAfter = true
    marks.push(mark)
  })

  /** The lines beside the text. What is inside of something else comes first, so that its line is closer to the text. */
  const lines: { mark: Mark; x: number; top: number; bottom: number; isInBox: boolean }[] = []
  for (const group of groups.filter((group) => !around.includes(group)).reverse()) {
    const [first, last] = [group.parts[0]!, group.parts.at(-1)!]
    if (first.node.isInline) {
      const place = toPlace(doc.resolve(start + first.pos))
      if (!paragraphs.some(({ number }) => number === place.paragraph)) continue
      const end = { ...place, offset: place.offset + last.pos + last.node.nodeSize - first.pos }
      const { name: _name, ...mark } = markFor(group, layout.selection(story, page, place, end))
      if (mark.boxes.length > 0) marks.push(mark)
      continue
    }
    // Those have an outline.
    if (group.parts.every(({ node }) => isFloating(node))) continue
    const isIn = (range: (part: Part) => Range) => {
      const [from, end] = [range(first)[0], range(last)[1]]
      return ({ number }: Item) => number >= from && number < end
    }
    const [isInText, isInObjects] = [isIn((part) => part.paragraphs), isIn((part) => part.objects)]
    const all = [...paragraphs.filter(isInText), ...cells.filter(isInText), ...objects.filter(isInObjects)]
    const inLine = all.filter((item) => !item.floats)
    const items = inLine.length > 0 ? inLine : all
    if (items.length === 0) continue
    const [top, bottom] = [Math.min(...items.map((item) => item.top)), Math.max(...items.map((item) => item.bottom))]
    // Cells and text boxes have room for it at their edge.
    let x = Math.min(...items.map((item) => item.x)) + (first.isInBox ? distance / 2 : -distance)
    while (lines.some((line) => line.top < bottom && line.bottom > top && Math.abs(line.x - x) < distance * 0.9)) x -= distance
    lines.push({ mark: markFor(group, [[x, top, 0, bottom - top]]), x, top, bottom, isInBox: first.isInBox })
  }

  // Their names stand in the margin, left of all lines, and below each other if there are several at the same height.
  const names: { top: number; bottom: number }[] = []
  for (const { mark, x, top, bottom, isInBox } of lines.sort((a, b) => a.top - b.top || a.x - b.x)) {
    marks.push(mark)
    const { repeat, condition } = mark.name!
    const count = repeat && condition && bottom - top > 1.8 * nameHeight ? 2 : 1
    const height = count * nameHeight
    let y = bottom - top < height + nameHeight ? (top + bottom - height) / 2 : top
    const isAt = (other: { top: number; bottom: number }) => other.top < y + height - nameHeight * 0.1 && other.bottom > y + nameHeight * 0.1
    const isCovered = [...paragraphs, ...cells, ...objects].some((item) => item.x < x && isAt(item))
    for (let other; (other = names.find(isAt)); ) y = other.bottom
    const right = Math.min(...lines.filter(isAt).map((line) => line.x), x) - distance / 2
    const left = distance / 2
    if (isInBox || isCovered || right - left < LEAST_NAME / scale) delete mark.name
    else {
      Object.assign(mark.name!, { box: [left, y, right - left, height], lines: count })
      names.push({ top: y, bottom: y + height })
    }
  }
  return marks
}
