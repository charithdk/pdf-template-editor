import type { Command } from 'prosemirror-state'
import type { Target } from '../editor/conditions.js'
import type { Editor } from '../editor/editor.js'
import type { RepeatTarget } from '../editor/repeating.js'
import type { Snapshot } from '../editor/snapshot.js'
import { colorsIn } from './colors.js'

export interface ToolProps {
  editor: Editor
  snapshot: Snapshot
}

/** Runs a command on a click, and goes on with the text. */
export function runner(editor: Editor): (command: Command) => () => void {
  return (command) => () => {
    editor.run(command)
    editor.focus()
  }
}

/** What something is called that the data can have an influence on. `list` is the one that it repeats for. */
export function nameOfTarget({ kind, count }: Pick<Target | RepeatTarget, 'kind' | 'count'>, list?: string | null): string {
  switch (kind) {
    case 'text':
      return 'This text'
    case 'object':
      return 'This object'
    case 'rows':
      return count === 1 ? 'This row' : `These ${count} rows`
    case 'blocks':
      return count === 1 ? 'This paragraph' : 'What is selected'
    case 'table':
      return 'The whole table'
    case 'page':
      return 'The whole page'
    case 'section':
      return list ? `The part for each of ${list}` : 'This part'
  }
}

export const usedColors = (editor: Editor) => (): string[] => colorsIn(editor.state.doc.toJSON())

/** The widths of lines to choose from, in points. */
export const lineWidths: (readonly [value: string, label: string])[] = [0.25, 0.5, 0.75, 1, 1.5, 2.25, 3, 4.5, 6].map(
  (width) => [String(width), `${width} pt`],
)
