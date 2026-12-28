import type { FieldKind, ShapeKind } from '../types.js'

// What the kinds of things on a page are called, in the tools and by screen readers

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
