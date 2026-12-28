import type { Table } from '../types.js'
import type { Editor } from './editor.js'
import { moveLineEnd, resize, type Handle } from './geometry.js'
import type { Box } from './layout.js'
import { anchorOf } from './moves.js'
import { changeObject, currentObject, keepsProportions, moveInText } from './objects.js'
import { boxOf, frameOf, putObject } from './placing.js'
import { isFloating } from './places.js'
import { selectWord } from './select.js'
import { columnLimits, columnWidths, setColumnWidth } from './tables.js'
import type { ColumnTarget } from './targets.js'
import { hasInside } from './typing.js'

/** What goes on while the mouse button is held down. Everything but text only changes when it's released. */
export interface Drag {
  /** Whether it starts at once, or only when the mouse has moved a little. */
  isInstant?: boolean
  move: (event: MouseEvent) => void
  drop?: () => void
}

/** How close a line has to be to horizontal or vertical to become exactly that, in pixels. */
const SNAP = 4

/** The place under the mouse. With a double-click that is a word, with a triple-click a paragraph. */
function unitAt(editor: Editor, event: MouseEvent, clicks: number, beside?: number) {
  const place = editor.placeAt(editor.pointAt(event), beside)
  if (!place) return undefined
  const { pos, trailing } = place
  if (clicks === 1) return { from: pos, to: pos, trailing }
  if (clicks === 2) {
    const { from, to } = selectWord(editor.state, pos, trailing)
    return { from, to, trailing: false }
  }
  const $pos = editor.state.doc.resolve(pos)
  return { from: $pos.start(), to: $pos.end(), trailing: false }
}

/** Selects text, by words after a double-click and by paragraphs after a triple-click. */
export function dragText(editor: Editor, event: MouseEvent, clicks: number, extend: boolean): Drag | undefined {
  const unit = unitAt(editor, event, clicks)
  if (!unit) return undefined
  const anchor = anchorOf(editor)
  const start = extend ? { from: anchor, to: anchor } : unit
  if (extend) editor.select(anchor, unit.to, { trailing: unit.trailing })
  else editor.select(unit.from, unit.to, { trailing: unit.trailing })
  // From here on, text boxes that are in the way don't matter.
  const beside = editor.paragraphAt(start.from)
  return {
    isInstant: true,
    move: (event) => {
      const next = unitAt(editor, event, clicks, beside)
      if (!next) return
      const { trailing } = next
      if (next.from < start.from) editor.select(start.to, next.from, { trailing })
      else editor.select(start.from, Math.max(next.to, start.to), { trailing })
    },
  }
}

/** Moves the selected object. One that is part of the text goes to another place there. */
export function dragObject(editor: Editor, event: MouseEvent): Drag | undefined {
  const object = currentObject(editor.state)
  const place = object && boxOf(editor, object.pos, editor.pages.drawn)
  if (!place) return undefined
  const { node } = object
  const start = editor.pointAt(event, place.page)
  const [left, top, width, height] = place.box
  let drop: (() => void) | undefined
  return {
    move: (event) => {
      const point = editor.pointAt(event)
      const { page } = point
      // On pages of PDFs, only images and barcodes in a line of text are part of it.
      const isInText = !isFloating(node) && (node.isInline || !editor.layout.page(page).pdf)
      if (isInText) {
        const target = editor.placeAt(point)?.pos
        editor.setPreview(target === undefined ? undefined : { caret: target })
        drop = target === undefined ? undefined : () => editor.run(moveInText(target))
      } else {
        const box: Box = [left + point.x - start.x, top + point.y - start.y, width, height]
        editor.setPreview({ frame: { ...frameOf(node, page, box), handles: [] } })
        drop = () => putObject(editor, page, box, node.attrs.placement ?? { wrap: 'front' })
      }
    },
    drop: () => drop?.(),
  }
}

/** Resizes the selected object. */
export function dragHandle(editor: Editor, event: MouseEvent, handle: Handle): Drag | undefined {
  const object = currentObject(editor.state)
  const place = object && boxOf(editor, object.pos, editor.pages.drawn)
  if (!place) return undefined
  const { page, box } = place
  const { node } = object
  const { shape, from, placement } = node.attrs
  const isLine = shape !== undefined && !hasInside(shape)
  const start = editor.pointAt(event, page)
  let next: { box: Box; from: typeof from } = { box, from }
  return {
    move: (event) => {
      const { x, y } = editor.pointAt(event, page)
      const distance: [number, number] = [x - start.x, y - start.y]
      // Images keep their proportions, and most others only do with Shift.
      if (isLine) next = moveLineEnd(box, from, handle, distance, SNAP / editor.pages.scale)
      else next = { box: resize(box, handle, distance, keepsProportions(node.attrs) !== event.shiftKey), from }
      editor.setPreview({ frame: frameOf(node.type.create({ ...node.attrs, from: next.from }), page, next.box) })
    },
    drop: () => {
      const [x, y, width, height] = next.box.map((value) => Math.round(value * 100) / 100) as Box
      const isTaller = next.box[3] !== box[3]
      editor.run(
        changeObject({
          width,
          // A shape can be higher than it was set, because of its text.
          ...(isTaller && { height }),
          ...(isLine && { from: next.from }),
          ...(placement && {
            placement: { ...placement, x: (placement.x ?? 0) + x - box[0], y: (placement.y ?? 0) + y - box[1] },
          }),
        }),
      )
    },
  }
}

/** Moves the border between two columns, or the one at the end of the table. */
export function dragColumn(editor: Editor, event: MouseEvent, target: ColumnTarget): Drag {
  const { tablePos, index, page, x, table: box } = target
  const [, top, width, height] = box
  const table = editor.state.doc.nodeAt(tablePos)!.attrs as Table
  const room = width / (table.width ?? 1)
  const [widths, column] = [columnWidths(table, room), index - 1]
  const [least, most] = columnLimits(widths, column, room)
  // Both sides of a centred table move at once.
  const factor = index === widths.length && table.align === 'center' ? 2 : 1
  const start = editor.pointAt(event, page)
  let change = 0
  return {
    move: (event) => {
      const wanted = widths[column]! + (editor.pointAt(event, page).x - start.x) * factor
      change = Math.max(least, Math.min(most, wanted)) - widths[column]!
      editor.setPreview({ guide: { page, x: x + change / factor, top, bottom: top + height } })
    },
    drop: () => editor.run(setColumnWidth(tablePos, column, widths[column]! + change, room)),
  }
}
