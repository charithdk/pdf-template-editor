import { expect, test } from 'vitest'
import { distanceFromLine, lineEnds, lineHandles, moveLineEnd, resize } from '../src/editor/geometry.js'
import type { Box } from '../src/editor/layout.js'
import { stretchPath } from '../src/editor/pdf-drawing.js'

const box: Box = [100, 50, 80, 40]

test('resizing an object', () => {
  expect(resize(box, 'se', [10, 20], false)).toEqual([100, 50, 90, 60])
  expect(resize(box, 'nw', [10, 20], false)).toEqual([110, 70, 70, 20])
  expect(resize(box, 'n', [10, 20], false)).toEqual([100, 70, 80, 20])
  expect(resize(box, 'e', [10, 20], true)).toEqual([100, 50, 90, 40])
  // Corners of images keep the proportions, and the opposite corner stays where it is.
  expect(resize(box, 'se', [80, 0], true)).toEqual([100, 50, 160, 80])
  expect(resize(box, 'nw', [40, 20], true)).toEqual([140, 70, 40, 20])
  expect(resize(box, 'nw', [500, 500], true)).toEqual([172, 86, 8, 4])
  expect(resize(box, 'e', [-500, 0], false)).toEqual([100, 50, 4, 40])
})

test('lines go between two corners', () => {
  expect(lineEnds(box, 'top-left')).toEqual([[100, 50], [180, 90]])
  expect(lineEnds(box, 'bottom-right')).toEqual([[180, 90], [100, 50]])
  expect(lineEnds(box, 'top-right')).toEqual([[180, 50], [100, 90]])
  expect(lineHandles('bottom-left')).toEqual(['sw', 'ne'])
  expect(distanceFromLine([5, 3], [0, 0], [10, 0])).toBe(3)
  expect(distanceFromLine([-3, 4], [0, 0], [10, 0])).toBe(5)
})

test('boxes on pages of PDFs become longer', () => {
  const box = 'M10 20L30.5 20L30.5 60L10 60Z'
  expect(stretchPath(box, 40, 15)).toBe('M10 20L30.5 20L30.5 75L10 75Z')
  expect(stretchPath(box, 40, -15)).toBe('M10 20L30.5 20L30.5 45L10 45Z')
  expect(stretchPath('M0 39.999Q5 40 5 45.25L-5 90', 40, 0.1)).toBe('M0 39.999Q5 40.1 5 45.35L-5 90.1')
})

test('moving an end of a line', () => {
  expect(moveLineEnd(box, 'top-left', 'se', [10, 10], 3)).toEqual({ box: [100, 50, 90, 50], from: 'top-left' })
  expect(moveLineEnd(box, 'top-left', 'nw', [10, 10], 3)).toEqual({ box: [110, 60, 70, 30], from: 'top-left' })
  // Beyond the other end, the line points the other way.
  expect(moveLineEnd(box, 'top-left', 'se', [-120, 0], 3)).toEqual({ box: [60, 50, 40, 40], from: 'top-right' })
  expect(moveLineEnd(box, 'top-left', 'se', [0, -60], 3)).toEqual({ box: [100, 30, 80, 20], from: 'bottom-left' })
  // Almost horizontal lines snap.
  expect(moveLineEnd(box, 'top-left', 'se', [0, -38], 3)).toEqual({ box: [100, 50, 80, 0], from: 'top-left' })
  expect(moveLineEnd(box, 'top-left', 'se', [-79, 0], 3)).toEqual({ box: [100, 50, 0, 40], from: 'top-left' })
  expect(moveLineEnd(box, 'top-left', 'se', [-80, -40], 3)).toEqual({ box, from: 'top-left' })
})
