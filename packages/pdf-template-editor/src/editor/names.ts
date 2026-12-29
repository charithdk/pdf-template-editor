import type { Node } from 'prosemirror-model'
import type { FieldKind, ShapeKind } from '../types.js'
import { FIRST_HEADER, hasFirstPage, isHeader, type Story } from './places.js'

// What the parts of a page and the kinds of things on it are called, in the tools and by screen readers

/** The name of a header or footer. If the first page has its own, it also says which one this is. */
export function storyName(doc: Node, story: Story): string {
  const name = isHeader(story) ? 'Header' : 'Footer'
  if (!hasFirstPage(doc)) return name
  return `${name} of the ${story >= FIRST_HEADER ? 'first page' : 'other pages'}`
}

export const shapeNames: Record<ShapeKind, string> = {
  rectangle: 'Rectangle',
  'rounded-rectangle': 'Rounded rectangle',
  ellipse: 'Ellipse',
  triangle: 'Triangle',
  diamond: 'Diamond',
  line: 'Line',
  arrow: 'Arrow',
}

/** What there can be on a page of a PDF besides text. */
export const partNames: Record<'line' | 'area' | 'picture', string> = { line: 'Line', area: 'Area', picture: 'Picture' }

export const fieldNames: Record<FieldKind, string> = {
  text: 'Text field',
  checkbox: 'Check box',
  radio: 'Radio button',
  dropdown: 'Dropdown',
  signature: 'Signature box',
}
