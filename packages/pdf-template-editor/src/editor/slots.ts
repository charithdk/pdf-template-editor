import { TextSelection } from 'prosemirror-state'
import type { Editor } from './editor.js'
import type { Box } from './layout.js'
import { formatOf } from './paragraphs.js'
import { toPlace } from './places.js'
import { settingsOf } from './select.js'
import { slotAt, slotLine, type Slot } from './tabs.js'

/** A place on a line of a header or footer that has no text yet. */
export interface FreeSlot {
  slot: Slot
  page: number
  box: Box
}

/** How wide the box is, and how far it is from what is on the page at least, in pixels. */
const [WIDTH, DISTANCE] = [72, 6]

/** The places without text on the line with the cursor. The cursor can already be in one of them, which isn't one of these. */
export function freeSlots({ state, story, layout, cursor, caret, pages }: Editor): FreeSlot[] {
  const { doc, selection } = state
  const { $head, $anchor } = selection
  const line = selection instanceof TextSelection && $head.sameParent($anchor) ? slotLine($head) : undefined
  if (!line || !caret) return []
  const { page } = cursor
  const { page: paper, styles } = settingsOf(state)
  const { indent } = formatOf($head.parent, styles)
  const [left, right] = [paper.margins.left, pages.sizeOf(page).width - paper.margins.right]
  const isFirst = line.from === $head.start()
  const [start, end] = [indent.start + (isFirst ? indent.firstLine : 0), indent.end]
  const edges = caret.rtl ? [right - start, left + end] : [left + start, right - end]
  const at = [edges[0]!, (left + right) / 2, edges[1]!]
  const caretAt = (pos: number) => layout.caret(story, page, toPlace(doc.resolve(pos), pos === line.to))

  const texts = line.slots.flatMap((slot) => {
    return slot && slot.from < slot.to ? layout.selection(story, page, toPlace(doc.resolve(slot.from)), toPlace(doc.resolve(slot.to))) : []
  })
  const objects = layout.page(page).layers[0].objects.filter((object) => object.story === story && !object.behind)
  const taken: Box[] = [...texts, ...objects.map(({ x, y, width, height }): Box => [x, y, width, height])]
  const [width, distance] = [WIDTH / pages.scale, DISTANCE / pages.scale]
  const isFree = ([x, y, , height]: Box) =>
    taken.every(([left, top, wide, high]) => {
      const isBeside = x >= left + wide + distance || x + width + distance <= left
      return isBeside || y >= top + high || y + height <= top
    })

  return ([0, 1, 2] as const).flatMap((slot) => {
    const known = line.slots[slot]
    if (known ? known.from < known.to || slot === slotAt(line, $head.pos) : false) return []
    // New tabs go in front of a line that is in the middle or at the end, and otherwise to where it ends.
    const place = caretAt(known?.from ?? (slot < line.home && !line.hasTabs ? line.from : line.to))
    if (!place) return []
    const x = known ? place.x : at[slot]!
    // A box at the edge doesn't go beyond it.
    const isRight = slot === 1 ? 0.5 : (slot === 2) !== caret.rtl ? 1 : 0
    const box: Box = [x - width * isRight, place.y, width, place.height]
    return isFree(box) ? [{ slot, page, box }] : []
  })
}
