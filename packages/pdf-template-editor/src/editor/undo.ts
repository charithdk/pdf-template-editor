import { closeHistory, history, isHistoryTransaction, redoDepth, undoDepth } from 'prosemirror-history'
import { Plugin, PluginKey, Selection, type Command, type EditorState, type Transaction } from 'prosemirror-state'
import { cursorAt } from './select.js'

// "Undo" takes back everything at once that happened at one place within half a second. That's right for letters, but not
// for a command that somebody uses right after typing, or for two of them.

const APART = 'apart'

/** What the history looks at to find out which changes belong together. */
const [APPENDED, IN_HISTORY] = ['appendedTransaction', 'addToHistory']

interface Last {
  /** The last change that people know of: what they typed, a command, or "Undo". */
  change?: Transaction
  /** Whether nothing can be added to it: it's a command, or one came after it, such as choosing a font for the next letters. */
  isComplete: boolean
}

const last = new PluginKey<Last>('lastChange')

const isKnown = (tr: Transaction): boolean => tr.docChanged && !tr.getMeta(APPENDED) && tr.getMeta(IN_HISTORY) !== false

/** What "Undo" and "Redo" need. */
export const undoPlugins = (): Plugin[] => [
  history(),
  new Plugin<Last>({
    key: last,
    state: {
      init: () => ({ isComplete: false }),
      apply(tr, old) {
        const isApart = Boolean(tr.getMeta(APART))
        if (isKnown(tr)) return { change: tr, isComplete: isApart }
        return isApart ? { ...old, isComplete: true } : old
      },
    },
  }),
]

/** Marks a change that people take back on its own. */
export const apart = (tr: Transaction): Transaction => tr.setMeta(APART, true)

/**
 * Whether something can change that people don't know of, such as tabs that lead to nothing. It needs a last change to go
 * with. And as long as there's something to redo, the history would lose track of where everything is.
 */
export function canGoUnnoticed(state: EditorState): boolean {
  return undoDepth(state) > 0 && redoDepth(state) === 0
}

/** Marks such a change. People take it back together with the last one that they do know of. */
export function unnoticed(tr: Transaction, state: EditorState): Transaction {
  return tr.setMeta(APPENDED, last.getState(state)!.change)
}

/** Makes a command whose changes people take back on their own. */
export function alone(command: Command): Command {
  return (state, dispatch, view) => command(state, dispatch && ((tr) => dispatch(apart(tr))), view)
}

/**
 * "Undo" and "Redo" show what they change. If the cursor was somewhere else in between, the history looks for a place behind the
 * change. After a new format for a paragraph, that's in the next one, or even in the footer. So this prefers one in the change.
 */
function showChange(tr: Transaction, state: EditorState): void {
  let [from, to] = [-1, -1]
  for (const map of [...tr.mapping.maps].reverse()) {
    map.forEach((_from, _to, start, end) => ([from, to] = [from < 0 ? start : from, end]))
    if (to >= 0) break
  }
  if (to < 0) return
  const $to = tr.doc.resolve(to)
  if ($to.parent.isTextblock || !tr.selection.eq(Selection.near($to))) return
  // Whole headers and footers that come or go leave the cursor where it is.
  const inside = $to.depth === 0 ? state.selection.map(tr.doc, tr.mapping) : cursorAt(tr.doc, to, -1)
  if ($to.depth === 0 || inside.from > from) tr.setSelection(inside)
}

/** Applies a change. */
export function applyChange(state: EditorState, tr: Transaction): ReturnType<EditorState['applyTransaction']> {
  if (isHistoryTransaction(tr)) showChange(tr, state)
  const isApart = isKnown(tr) && (tr.getMeta(APART) || last.getState(state)!.isComplete)
  return state.applyTransaction(isApart ? closeHistory(tr) : tr)
}
