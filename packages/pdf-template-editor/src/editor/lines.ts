import type { Node } from 'prosemirror-model'
import { Decoration, type DecorationAttrs } from 'prosemirror-view'
import type { Style } from '../types.js'
import type { Lines } from './layout.js'
import { storyName } from './names.js'
import { BODY, storyOf, type Story } from './places.js'
import { headingTags, isUnused, nodes } from './schema.js'
import { settingsOf } from './select.js'

/** Keyboards on phones and tablets with Android would delete these breaks instead of the letters in front of them. */
const canBreakLines = typeof navigator === 'undefined' || !/Android/.test(navigator.userAgent)

function lineBreak(): HTMLElement {
  const element = document.createElement('br')
  // Otherwise ProseMirror makes it a part of the text that can't be edited.
  element.setAttribute('contenteditable', 'inherit')
  return element
}

/** What a style says about its paragraphs. Their tags only go by the names that styles usually have. */
function rolesOf(name: string, style: Style | undefined): DecorationAttrs[] {
  const [, level] = /^heading(\d)$/.exec(style?.role ?? '') ?? []
  if (level) return [{ role: 'heading', 'aria-level': level }]
  // Without the element around it, the text would run together with that of the next paragraph.
  return headingTags.has(name) ? [{ role: 'none' }, { nodeName: 'div', role: 'paragraph' }] : []
}

/**
 * Makes a paragraph in the hidden text field like the one on the page, because screen readers read what is there: it has the
 * same lines, its number or bullet is in front of it, and headings are headings. The cursor is at the start of a line, unless
 * `lineEnd` is the place where it is.
 */
export function showLines(doc: Node, pos: number, { starts, label }: Lines, lineEnd?: number): Decoration[] {
  const paragraph = doc.nodeAt(pos)!
  const { style } = paragraph.attrs
  const look = { class: 'pte-lines', ...(label !== null && { 'data-label': label }) }
  const looks = [look, ...rolesOf(style, settingsOf({ doc }).styles[style])]
  // Behind the last piece of a paragraph, there's only a line if that is an input whose value is longer than one.
  const isInside = (start: number) => canBreakLines && start > 0 && start < paragraph.content.size
  const breaks = starts
    .filter((start) => isInside(start) && paragraph.childBefore(start).node!.type !== nodes.line_break)
    .map((start) => Decoration.widget(pos + 1 + start, lineBreak, { side: pos + 1 + start === lineEnd ? 1 : -1 }))
  return [...looks.map((look) => Decoration.node(pos, pos + paragraph.nodeSize, look)), ...breaks]
}

/**
 * Tells screen readers in which language the text is. All else in the editor is in English. They don't mention headers that
 * nobody has used, apart from the one with the cursor.
 */
export function describeStories(doc: Node, edited: Story): Decoration[] {
  const settings = settingsOf({ doc })
  const described: Decoration[] = []
  doc.forEach((node, pos) => {
    const story = storyOf(node)
    const look = {
      lang: settings.language,
      ...(story !== BODY && { 'aria-label': storyName(doc, story) }),
      ...(story !== edited && isUnused(node, settings) && { hidden: '' }),
    }
    described.push(Decoration.node(pos, pos + node.nodeSize, look))
  })
  return described
}
