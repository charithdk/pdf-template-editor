import { closeHistory } from 'prosemirror-history'
import type { Command, EditorState, Transaction } from 'prosemirror-state'

// "Undo" takes back everything at once that happened at one place within half a second. That's right for letters, but not
// for a command that somebody uses right after typing, or for two of them.

const APART = 'apart'

/** Marks a change that people take back on its own. */
export const apart = (tr: Transaction): Transaction => tr.setMeta(APART, true)

/** Makes a command whose changes people take back on their own. */
export function alone(command: Command): Command {
  return (state, dispatch, view) => command(state, dispatch && ((tr) => dispatch(apart(tr))), view)
}

/** Applies a change. */
export function applyChange(state: EditorState, tr: Transaction): ReturnType<EditorState['applyTransaction']> {
  if (!tr.getMeta(APART)) return state.applyTransaction(tr)
  const { state: next, transactions } = state.applyTransaction(closeHistory(tr))
  return { state: next.apply(closeHistory(next.tr)), transactions }
}
