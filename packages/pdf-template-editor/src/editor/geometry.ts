import type { Shape } from '../types.js'
import type { Box } from './layout.js'

/** A corner or side at which an object can be resized. */
export type Handle = 'nw' | 'n' | 'ne' | 'e' | 'se' | 's' | 'sw' | 'w'

type Corner = NonNullable<Shape['from']>
type Position = [x: number, y: number]

/** The smallest size of an object, in points. */
const LEAST_SIZE = 4

/** Whether a point is in a box and this far away from its edges. Below zero, it may also be outside. */
export function isInside([left, top, width, height]: Box, [x, y]: Position, inset: number): boolean {
  const [right, bottom] = [left + width, top + height]
  return x >= left + inset && x <= right - inset && y >= top + inset && y <= bottom - inset
}

/** How far a point is from the line between two others. */
export function distanceFromLine([x, y]: Position, [x1, y1]: Position, [x2, y2]: Position): number {
  const [dx, dy] = [x2 - x1, y2 - y1]
  const length = dx * dx + dy * dy
  const along = length === 0 ? 0 : Math.max(0, Math.min(1, ((x - x1) * dx + (y - y1) * dy) / length))
  return Math.hypot(x - x1 - along * dx, y - y1 - along * dy)
}

/** Where a line starts and ends that goes from one corner of a box to the opposite one. */
export function lineEnds([x, y, width, height]: Box, from: Corner): [start: Position, end: Position] {
  const [atTop, atLeft] = [from.startsWith('top'), from.endsWith('left')]
  return [
    [atLeft ? x : x + width, atTop ? y : y + height],
    [atLeft ? x + width : x, atTop ? y + height : y],
  ]
}

const handles: Record<Corner, Handle> = {
  'top-left': 'nw',
  'top-right': 'ne',
  'bottom-left': 'sw',
  'bottom-right': 'se',
}

/** The handles at the start and the end of a line. */
export function lineHandles(from: Corner): [start: Handle, end: Handle] {
  const opposite = `${from.startsWith('top') ? 'bottom' : 'top'}-${from.endsWith('left') ? 'right' : 'left'}` as const
  return [handles[from], handles[opposite]]
}

/** The box of an object after one of its handles was moved. */
export function resize([x, y, width, height]: Box, handle: Handle, [dx, dy]: Position, keepsShape: boolean): Box {
  const [atLeft, atTop] = [handle.includes('w'), handle.includes('n')]
  const growth = (sides: string, distance: number) => (handle.includes(sides[0]!) ? -distance : handle.includes(sides[1]!) ? distance : 0)
  let nextWidth = Math.max(LEAST_SIZE, width + growth('we', dx))
  let nextHeight = Math.max(LEAST_SIZE, height + growth('ns', dy))
  if (keepsShape && handle.length === 2 && width > 0 && height > 0) {
    const scale = Math.max(nextWidth / width, nextHeight / height, LEAST_SIZE / width, LEAST_SIZE / height)
    nextWidth = width * scale
    nextHeight = height * scale
  }
  return [atLeft ? x + width - nextWidth : x, atTop ? y + height - nextHeight : y, nextWidth, nextHeight]
}

/**
 * A line after the end at one of its handles was moved. Closer than `snap`, it becomes exactly horizontal or vertical.
 */
export function moveLineEnd(
  box: Box,
  from: Corner,
  handle: Handle,
  [dx, dy]: Position,
  snap: number,
): { box: Box; from: Corner } {
  const [start, end] = lineEnds(box, from)
  const isStart = handle === lineHandles(from)[0]
  const [moved, fixed] = isStart ? [start, end] : [end, start]
  const [x, y] = [moved[0] + dx, moved[1] + dy]
  const isHorizontal = Math.abs(y - fixed[1]) <= snap
  const isVertical = !isHorizontal && Math.abs(x - fixed[0]) <= snap
  const next: Position = [isVertical ? fixed[0] : x, isHorizontal ? fixed[1] : y]
  if (Math.hypot(next[0] - fixed[0], next[1] - fixed[1]) < LEAST_SIZE) return { box, from }
  const [first, last] = isStart ? [next, fixed] : [fixed, next]
  return {
    box: [Math.min(first[0], last[0]), Math.min(first[1], last[1]), Math.abs(first[0] - last[0]), Math.abs(first[1] - last[1])],
    from: `${first[1] <= last[1] ? 'top' : 'bottom'}-${first[0] <= last[0] ? 'left' : 'right'}`,
  }
}
