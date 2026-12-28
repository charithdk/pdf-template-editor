import { redo, undo } from 'prosemirror-history'
import type { Command, EditorState } from 'prosemirror-state'
import { isInTable } from 'prosemirror-tables'
import { changeSize, clearFormatting, clearLook, linkTyped, toggle, togglePosition } from './format.js'
import { Step } from './layout.js'
import { changeIndent, resetFormat, setFormat, setStyle, tab, toggleList } from './paragraphs.js'
import { selectStory } from './select.js'
import { nextCell, previousCell } from './tables.js'
import { backspace, deleteForward, insertLineBreak, insertPageBreak, insertText, splitParagraph } from './typing.js'
import { alone } from './undo.js'

export const isMac: boolean = typeof navigator !== 'undefined' && /Mac|iP(hone|ad|od)/.test(navigator.platform)

const any =
  (commands: Command[]): Command =>
  (state, dispatch, view) =>
    commands.some((command) => command(state, dispatch, view))

/** Enter also ends a web address that was just typed. */
const enter: Command = (state, dispatch, view) => {
  const { empty, $from } = state.selection
  if (view && empty && $from.parent.isTextblock) linkTyped(state, $from.pos)?.(state, view.dispatch)
  return splitParagraph(view?.state ?? state, dispatch, view)
}

/** A space and a hyphen that keep the words on both sides in one line. */
const [firmSpace, firmHyphen] = ['\u00a0', '\u2011']

const inTable =
  (command: Command, otherwise: Command): Command =>
  (state: EditorState, dispatch, view) =>
    (isInTable(state) ? command : otherwise)(state, dispatch, view)

type Keys = Record<string, Command>

/** What some keys need from the editor. */
export interface Helpers {
  /** Opens the window for this. */
  ask: (about: 'find' | 'replace' | 'link') => Command
  /** Selects the next object, or the one before. */
  selectNext: (direction: 1 | -1) => Command
}

// These also work while the focus isn't in the text.

export const historyKeys: Keys = { 'Mod-z': undo, 'Mod-y': redo, 'Shift-Mod-z': redo }

export function searchKeys({ ask }: Pick<Helpers, 'ask'>): Keys {
  return { 'Mod-f': ask('find'), 'Mod-h': ask('replace'), 'Mod-Alt-f': ask('replace') }
}

/**
 * Everything on the keyboard except moving the cursor. `Mod` is the command key on a Mac and Ctrl elsewhere. The keys
 * are the same as in Word where the browser leaves them to us.
 */
export function commandKeys(helpers: Helpers): Keys {
  const { ask, selectNext } = helpers
  const typing: Keys = {
    Enter: enter,
    'Shift-Enter': insertLineBreak,
    'Shift-Mod-Space': insertText(firmSpace),
    'Shift-Mod--': insertText(firmHyphen),
    'Shift-Mod-_': insertText(firmHyphen),
  }
  // Inside of a paragraph the browser does the deleting, since it knows about words and joined letters.
  for (const key of ['Backspace', 'Shift-Backspace', 'Mod-Backspace', 'Alt-Backspace']) typing[key] = any(backspace)
  for (const key of ['Delete', 'Mod-Delete', 'Alt-Delete']) typing[key] = any(deleteForward)
  if (isMac) Object.assign(typing, { 'Ctrl-h': any(backspace), 'Ctrl-d': any(deleteForward) })
  const commands: Keys = {
    ...historyKeys,
    ...searchKeys(helpers),
    'Mod-Enter': insertPageBreak,
    Tab: inTable(nextCell, tab(1)),
    'Shift-Tab': inTable(previousCell, tab(-1)),
    'Mod-a': selectStory,
    'Mod-b': toggle('bold'),
    'Mod-i': toggle('italic'),
    'Mod-u': toggle('underline'),
    'Shift-Mod-x': toggle('strike'),
    'Mod-=': togglePosition('subscript'),
    'Shift-Mod-=': togglePosition('superscript'),
    'Shift-Mod-+': togglePosition('superscript'),
    'Mod-,': togglePosition('subscript'),
    'Mod-.': togglePosition('superscript'),
    'Shift-Mod-,': changeSize(-1),
    'Shift-Mod-<': changeSize(-1),
    'Shift-Mod-.': changeSize(1),
    'Shift-Mod->': changeSize(1),
    'Mod-k': ask('link'),
    'Mod-Space': clearLook,
    'Mod-\\': clearFormatting,
    'Mod-q': resetFormat,
    'Mod-l': setFormat({ align: 'start' }),
    'Mod-e': setFormat({ align: 'center' }),
    'Mod-r': setFormat({ align: 'end' }),
    'Mod-j': setFormat({ align: 'justify' }),
    'Mod-m': changeIndent(1),
    'Shift-Mod-m': changeIndent(-1),
    'Mod-]': changeIndent(1),
    'Mod-[': changeIndent(-1),
    'Shift-Mod-7': toggleList('number'),
    'Shift-Mod-8': toggleList('bullet'),
    'Shift-Mod-l': toggleList('bullet'),
    'Mod-1': setFormat({ lineSpacing: 1 }),
    'Mod-2': setFormat({ lineSpacing: 2 }),
    'Mod-5': setFormat({ lineSpacing: 1.5 }),
    'Shift-Mod-n': setStyle('normal'),
    'Mod-Alt-0': setStyle('normal'),
    'Mod-Alt-1': setStyle('heading1'),
    'Mod-Alt-2': setStyle('heading2'),
    'Mod-Alt-3': setStyle('heading3'),
    'Mod-Alt-5': selectNext(1),
    'Shift-Mod-Alt-5': selectNext(-1),
    'Shift-Mod-Alt-%': selectNext(-1),
    ...(isMac && { 'Ctrl-Space': clearLook }),
  }
  return { ...typing, ...Object.fromEntries(Object.entries(commands).map(([key, command]) => [key, alone(command)])) }
}

/** Whether a key deletes the letter or word in front of the cursor. On a Mac, ⌘ deletes the line in front of it. */
export function deletesBack({ key, ctrlKey, metaKey }: KeyboardEvent): boolean {
  return isMac ? (key === 'Backspace' && !metaKey) || (key === 'h' && ctrlKey) : key === 'Backspace'
}

/** Where a key takes the cursor. */
export type Move = Step | 'start' | 'end' | 'page up' | 'page down' | 'paragraph up' | 'paragraph down'

const emacsKeys: Record<string, Step> = {
  a: Step.LineStart,
  e: Step.LineEnd,
  b: Step.Left,
  f: Step.Right,
  p: Step.Up,
  n: Step.Down,
}

export function moveFor({ key, ctrlKey, metaKey, altKey }: KeyboardEvent): Move | undefined {
  if (isMac && ctrlKey) return metaKey || altKey ? undefined : emacsKeys[key.toLowerCase()]
  if (!isMac && (metaKey || altKey)) return undefined
  const isFar = ctrlKey || altKey
  switch (key) {
    case 'ArrowLeft':
      return metaKey ? Step.LineStart : isFar ? Step.WordLeft : Step.Left
    case 'ArrowRight':
      return metaKey ? Step.LineEnd : isFar ? Step.WordRight : Step.Right
    case 'ArrowUp':
      return metaKey ? 'start' : isFar ? 'paragraph up' : Step.Up
    case 'ArrowDown':
      return metaKey ? 'end' : isFar ? 'paragraph down' : Step.Down
    case 'Home':
      return ctrlKey || metaKey ? 'start' : Step.LineStart
    case 'End':
      return ctrlKey || metaKey ? 'end' : Step.LineEnd
    case 'PageUp':
      return 'page up'
    case 'PageDown':
      return 'page down'
    default:
      return undefined
  }
}
