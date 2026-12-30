import type { Node } from 'prosemirror-model'
import type { Condition } from '../types.js'
import { describeCondition } from './conditions.js'
import { dragColumn, dragHandle, dragObject, dragText, type Drag } from './drags.js'
import type { Editor } from './editor.js'
import type { Handle } from './geometry.js'
import type { Edge } from './hints.js'
import { whenOf } from './inputs.js'
import { isMac } from './keys.js'
import { currentObject, editShape } from './objects.js'
import type { Point } from './pages.js'
import { boxOf } from './placing.js'
import { BODY, footerOn, headerOn, isHeader } from './places.js'
import { isBarcode, isField, marks } from './schema.js'
import { settingsOf } from './select.js'
import { goToSlot, type Slot } from './tabs.js'
import { linkOfPart, targetAt, type Target } from './targets.js'

/** How far the mouse has to move before something is dragged, in pixels. */
const LEAST_DISTANCE = 3
/** The width of a scrollbar, in pixels. */
const SCROLLBAR = 17

const cursors: Record<Target['kind'], string> = {
  text: 'text',
  object: 'move',
  column: 'col-resize',
  story: 'default',
  part: 'default',
}

/** Clicking, dragging and dropping on the pages. Returns a function that stops it. */
export function listenToMouse(editor: Editor): () => void {
  const { scroller, pages } = editor
  const { sheet } = pages
  const window = sheet.ownerDocument.defaultView!
  let drag: { current: Drag; start: MouseEvent; last: MouseEvent; isMoving: boolean; frame: number } | undefined
  /** Whether the first of several clicks was on a free place in a header. */
  let isOnSlot = false

  const begin = (current: Drag | undefined, event: MouseEvent) => {
    if (!current) return
    drag = { current, start: event, last: event, isMoving: false, frame: window.requestAnimationFrame(scroll) }
  }

  /** Scrolls while the mouse is above or below the visible part. */
  const scroll = () => {
    if (!drag) return
    const { top, bottom } = scroller.getBoundingClientRect()
    const beyond = Math.min(0, drag.last.clientY - top) + Math.max(0, drag.last.clientY - bottom)
    if (beyond !== 0 && drag.isMoving) {
      scroller.scrollTop += Math.max(-40, Math.min(40, beyond / 2))
      drag.current.move(drag.last)
    }
    drag.frame = window.requestAnimationFrame(scroll)
  }

  const stop = () => {
    editor.setPressed(false)
    if (!drag) return
    window.cancelAnimationFrame(drag.frame)
    drag = undefined
    editor.setPreview(undefined)
  }

  const press = (event: MouseEvent) => {
    // The browser still shows its menu, but the text keeps the focus.
    if (event.button === 2) event.preventDefault()
    if (event.button !== 0 || (event.target === scroller && mayBeOnScrollbar(scroller, event))) return
    // Keeps the browser from selecting things on the page or taking the focus away.
    event.preventDefault()
    stop()
    if (markAt(event)) return
    const edge = edgeAt(event)
    if (edge) {
      const { page } = editor.pointAt(event)
      const storyOn = edge === 'header' ? headerOn : footerOn
      return editor.enter(storyOn(editor.state.doc, page), page)
    }
    // After the first click, there's no such place any more, and nothing to select there.
    if (event.detail > 1 && isOnSlot) return
    const slot = slotUnder(event)
    isOnSlot = slot !== undefined
    if (slot !== undefined) {
      editor.run(goToSlot(slot))
      return editor.focus()
    }
    editor.setPressed(true)
    const clicks = ((event.detail - 1) % 3) + 1
    const { handle } = (event.target as HTMLElement).dataset
    if (handle) {
      editor.focus()
      return begin(dragHandle(editor, event, handle as Handle), event)
    }
    const link = linkAt(editor, event)
    const point = editor.pointAt(event)
    if (link && (isMac ? event.metaKey : event.ctrlKey)) return editor.follow(link, point.page)
    let target = targetAt(editor, point)
    // As in Word, a double-click opens the header or footer. Any click in the text goes back.
    const isElsewhere = target.kind === 'story' || (editor.story !== BODY && point.page !== editor.cursor.page)
    if (isElsewhere) {
      const story = target.kind === 'story' ? target.story : editor.storyOn(point.page)
      if (editor.story === BODY && clicks !== 2) target = { kind: 'text' }
      else {
        const { scrollTop } = scroller
        editor.enter(story, point.page, point)
        // A page that was only there for its header can be gone now, and then the others may have moved.
        if (scroller.scrollTop !== scrollTop || point.page >= editor.layout.pageCount) return
        target = targetAt(editor, point)
      }
    }
    editor.focus()
    if (target.kind === 'column') return begin(dragColumn(editor, event, target), event)
    if (target.kind === 'part') return editor.selectObject(target.pos, { spot: point })
    if (target.kind !== 'object') {
      return begin(dragText(editor, event, isElsewhere ? 1 : clicks, event.shiftKey && !isElsewhere), event)
    }
    const current = currentObject(editor.state)
    if (!current?.isSelected || current.pos !== target.pos) editor.selectObject(target.pos)
    if (clicks === 2) editor.run(editShape)
    else begin(dragObject(editor, event), event)
  }

  const move = (event: MouseEvent) => {
    if (event.buttons === 0) return stop()
    if (!drag) return
    drag.last = event
    const { start, current } = drag
    const distance = Math.hypot(event.clientX - start.clientX, event.clientY - start.clientY)
    drag.isMoving ||= current.isInstant === true || distance >= LEAST_DISTANCE
    if (drag.isMoving) current.move(event)
  }

  const release = () => {
    const { current, isMoving } = drag ?? {}
    stop()
    if (isMoving) current?.drop?.()
  }

  // Small windows would close at once if they opened before the mouse button is released.

  const click = (event: MouseEvent) => {
    const { mark, about } = markAt(event)?.dataset ?? {}
    if (mark) editor.openMark(mark, about as 'repeat' | 'condition', editor.pointAt(event).page)
  }

  const doubleClick = (event: MouseEvent) => {
    if (markAt(event)) return
    const target = targetAt(editor, editor.pointAt(event))
    const { node, pos } = currentObject(editor.state) ?? {}
    if (target.kind !== 'object' || target.pos !== pos) return
    if (isBarcode(node!.type)) editor.ask('barcode')
    if (isField(node!.type)) editor.ask('field')
  }

  const pressKey = (event: KeyboardEvent) => {
    if (!drag || event.key !== 'Escape') return
    event.preventDefault()
    event.stopPropagation()
    stop()
  }

  /** Shows what a click would do. */
  const hover = (event: MouseEvent) => {
    if (drag || (event.target as HTMLElement).dataset.handle || markAt(event) || edgeAt(event) || slotUnder(event) !== undefined) return
    const point = editor.pointAt(event)
    const target = targetAt(editor, point)
    const { kind } = target
    const link = linkAt(editor, event)
    const { inputs } = settingsOf(editor.state)
    const only = (when: Condition | null) => (when ? `Shown only if ${describeCondition(when, inputs)}` : '')
    sheet.style.cursor = link && (event.ctrlKey || event.metaKey) ? 'pointer' : cursors[kind]
    const isNear = kind === 'story' && editor.story === BODY
    pages.setNear(isNear ? { page: point.page, edge: isHeader(target.story) ? 'header' : 'footer' } : undefined)
    let title = ''
    if (kind === 'object') {
      const node = editor.state.doc.nodeAt(target.pos)
      title = boxOf(editor, target.pos, [point.page])?.drawing?.problem ?? only(node && whenOf(node))
    } else {
      const letter = letterAt(editor, point)
      const lines = [link && `${link}\n${isMac ? '⌘' : 'Ctrl'}+click to open`, only(letter && whenOf(letter))]
      title = lines.filter(Boolean).join('\n')
    }
    if (sheet.title !== title) sheet.title = title
  }

  const leave = () => pages.setNear(undefined)

  const zoom = (event: WheelEvent) => {
    // Pinching on a trackpad arrives as this too.
    if (!event.ctrlKey) return
    event.preventDefault()
    editor.setZoom(pages.zoom * Math.exp(-Math.max(-50, Math.min(50, event.deltaY)) / 150), event)
  }

  const dragOver = (event: DragEvent) => {
    if (![...(event.dataTransfer?.types ?? [])].some((type) => type === 'Files' || type.startsWith('text/'))) return
    event.preventDefault()
    const place = editor.placeAt(editor.pointAt(event))
    editor.setPreview(place && { caret: place.pos })
  }

  const dragLeave = () => editor.setPreview(undefined)

  const drop = (event: DragEvent) => {
    event.preventDefault()
    editor.setPreview(undefined)
    const point = editor.pointAt(event)
    const target = targetAt(editor, point)
    const place = editor.placeAt(point)
    if (place) editor.select(place.pos, place.pos, { trailing: place.trailing })
    else if (target.kind === 'part') editor.selectObject(target.pos, { spot: point })
    editor.focus()
    if (event.dataTransfer) editor.receive(event.dataTransfer, point)
  }

  const listeners = [
    // Beside the page, a click does the same as at its edge.
    [scroller, 'mousedown', press],
    [sheet, 'mousemove', hover],
    [sheet, 'mouseleave', leave],
    [sheet, 'click', click],
    [sheet, 'dblclick', doubleClick],
    [scroller, 'wheel', zoom],
    [scroller, 'dragover', dragOver],
    [scroller, 'dragleave', dragLeave],
    [scroller, 'drop', drop],
    [window, 'mousemove', move],
    [window, 'mouseup', release],
    [window, 'keydown', pressKey],
  ] as unknown as [EventTarget, string, EventListener][]
  for (const [target, type, listener] of listeners) target.addEventListener(type, listener, { passive: false, capture: type === 'keydown' })
  return () => {
    stop()
    for (const [target, type, listener] of listeners) target.removeEventListener(type, listener, { capture: type === 'keydown' })
  }
}

/** On some systems, scrollbars lie over the area that scrolls, and nothing tells where they are. */
function mayBeOnScrollbar(scroller: HTMLElement, { clientX, clientY }: MouseEvent): boolean {
  const { left, top } = scroller.getBoundingClientRect()
  const [x, y] = [clientX - left - scroller.clientLeft, clientY - top - scroller.clientTop]
  return x < 0 || x > scroller.clientWidth - SCROLLBAR || y > scroller.clientHeight - SCROLLBAR
}

/** What the mark under the mouse is about, if there's one. */
function markAt({ target }: MouseEvent): HTMLElement | null {
  return (target as Element).closest<HTMLElement>('[data-mark]')
}

/** Whether the mouse is on the words at the edge of a header or footer. They lie over the text. */
function edgeAt({ target }: MouseEvent): Edge['name'] | undefined {
  return (target as Element).closest<HTMLElement>('[data-edge]')?.dataset.edge as Edge['name'] | undefined
}

/** The free place on a line of a header or footer that is under the mouse. */
function slotUnder({ target }: MouseEvent): Slot | undefined {
  const { slot } = (target as HTMLElement).dataset
  return slot === undefined ? undefined : (Number(slot) as Slot)
}

/** The text under the mouse, or whatever stands in its line. */
function letterAt(editor: Editor, point: Point): Node | null {
  const place = editor.placeAt(point)
  if (!place?.onText) return null
  const { nodeBefore, nodeAfter } = editor.state.doc.resolve(place.pos)
  return place.trailing ? nodeBefore : nodeAfter
}

/** The address of the link under the mouse. */
function linkAt(editor: Editor, event: MouseEvent): string | undefined {
  const point = editor.pointAt(event)
  const place = editor.placeAt(point)
  if (!place?.onText) return linkOfPart(editor, point)
  const letter = letterAt(editor, point)
  return letter ? marks.link.isInSet(letter.marks)?.attrs.value : undefined
}
