import { closeHistory, history } from 'prosemirror-history'
import { Plugin, PluginKey, type Command, type EditorState, type Transaction } from 'prosemirror-state'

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
 * Marks a change that people don't know of, such as an empty line that is only there for the cursor. They take it back
 * together with the last one that they do know of.
 */
export function unnoticed(tr: Transaction, state: EditorState): Transaction {
  const { change } = last.getState(state)!
  return change ? tr.setMeta(APPENDED, change) : tr.setMeta(IN_HISTORY, false)
}

/** Makes a command whose changes people take back on their own. */
export function alone(command: Command): Command {
  return (state, dispatch, view) => command(state, dispatch && ((tr) => dispatch(apart(tr))), view)
}

/** Applies a change. */
export function applyChange(state: EditorState, tr: Transaction): ReturnType<EditorState['applyTransaction']> {
  const isApart = isKnown(tr) && (tr.getMeta(APART) || last.getState(state)!.isComplete)
  return state.applyTransaction(isApart ? closeHistory(tr) : tr)
}
