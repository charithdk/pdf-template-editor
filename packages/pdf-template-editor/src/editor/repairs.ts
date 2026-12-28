import type { Attrs } from 'prosemirror-model'
import { NodeSelection, type Command, type EditorState } from 'prosemirror-state'
import type { Words } from '../types.js'
import { changeInput } from './input-commands.js'
import { findInput } from './inputs.js'
import type { Span } from './paths.js'
import { marks, type Settings } from './schema.js'
import { settingsOf } from './select.js'
import { changeSettings } from './styles.js'
import { partsOf } from './words.js'

// What the panel for checks can put right. Unlike with most other commands, the place doesn't have to be selected.

/** The document with something else selected. */
export function selecting(state: EditorState, pos: number): EditorState {
  return state.apply(state.tr.setSelection(NodeSelection.create(state.doc, pos)))
}

/** Runs a command for a selected object on another one. */
export const at = (pos: number, command: Command): Command => (state, dispatch) => command(selecting(state, pos), dispatch)

/** Changes something in the document. What is undefined gets its usual value. */
export function changeAt(pos: number, change: Attrs): Command {
  return (state, dispatch) => {
    const { tr } = state
    for (const [name, value] of Object.entries(change)) tr.setNodeAttribute(pos, name, value)
    dispatch?.(tr)
    return true
  }
}

/** Gives texts, barcodes and fields another colour. */
export function recolor(spans: readonly Span[], color: string): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    const mark = marks.color.create({ value: color })
    for (const { from, to } of spans) {
      const { type, attrs, isTextblock } = doc.nodeAt(from)!
      if ('color' in attrs) tr.setNodeAttribute(from, 'color', color)
      // The number of a list entry looks like its text.
      else if (isTextblock) tr.addMark(from + 1, to - 1, mark)
      else if (type.isInline) tr.addMark(from, to, mark)
    }
    dispatch?.(tr)
    return true
  }
}

/** Puts an image in the place of others. They stay as wide as they are. */
export function replaceImages(spans: readonly Span[], image: { name: string; width: number; height: number }): Command {
  return (state, dispatch) => {
    const { tr, doc } = state
    for (const { from } of spans) {
      const height = (doc.nodeAt(from)!.attrs.width * image.height) / image.width
      tr.setNodeAttribute(from, 'source', image.name)
      tr.setNodeAttribute(from, 'height', Math.max(1, Math.round(height * 100) / 100))
    }
    dispatch?.(tr)
    return true
  }
}

/** Takes letters that no other font has from these. */
export function useFallbacks(fonts: readonly string[]): Command {
  return changeSettings(({ fallbackFonts }) => ({ fallbackFonts: [...new Set([...fallbackFonts, ...fonts])] }))
}

/** The inputs in a text that the data doesn't need to have, so that nothing may be left of it. */
export function optionalInputs({ inputs }: Settings, words: Words | null | undefined): string[] {
  const names = partsOf(words).flatMap((part) => ('variable' in part ? [part.variable] : []))
  return [...new Set(names)].filter((name) => !findInput(inputs, name)?.input.required)
}

/** From then on, the data always has to have an input. */
export function requireInput(name: string): Command {
  return (state, dispatch) => {
    const found = findInput(settingsOf(state).inputs, name)
    return !!found && changeInput(found.lists.at(-1), found.name, { ...found.input, required: true })(state, dispatch)
  }
}
