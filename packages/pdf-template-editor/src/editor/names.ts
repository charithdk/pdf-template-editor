import type { Node } from 'prosemirror-model'
import type { FieldKind, ShapeKind } from '../types.js'
import {
  EVEN_FOOTER,
  EVEN_HEADER,
  FIRST_FOOTER,
  FIRST_HEADER,
  hasEvenPages,
  hasFirstPage,
  isHeader,
  type Story,
} from './places.js'

// What the parts of a page and the kinds of things on it are called, in the tools and by screen readers

/** Which pages have a header or footer, unless all have the same one. */
export function pagesName(doc: Node, story: Story): string | undefined {
  if (story === FIRST_HEADER || story === FIRST_FOOTER) return 'first page'
  if (story === EVEN_HEADER || story === EVEN_FOOTER) return 'even pages'
  return hasEvenPages(doc) ? 'odd pages' : hasFirstPage(doc) ? 'other pages' : undefined
}

/** The name of a header or footer. If there are several ones, it also says which one this is. */
export function storyName(doc: Node, story: Story): string {
  const [name, pages] = [isHeader(story) ? 'Header' : 'Footer', pagesName(doc, story)]
  return pages ? `${name} of the ${pages}` : name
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
