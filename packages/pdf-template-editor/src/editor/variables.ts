import type { Node } from 'prosemirror-model'
import { NodeSelection, type Command, type EditorState } from 'prosemirror-state'
import type { Format } from '../types.js'
import { findInput, sampleOf, setWords } from './inputs.js'
import { isBarcode, isField, isSame, nodes } from './schema.js'
import { settingsOf } from './select.js'
import { partsOf } from './words.js'

/** The numbers, dates or yes/no values that are selected or beside the cursor. */
export interface VariableInfo {
  type: Format['type']
  /** The input of the first one, and its value in the sample data. */
  name: string
  value: unknown
  /** How they are printed. Null stands for "as in the data". Without it, they have different formats. */
  format?: Format | null
}

/** A variable in the text, or one of those in a barcode or in the value of a field. */
interface Place {
  name: string
  type: Format['type']
  format: Format | null
  pos: number
  part?: number
}

/** What a barcode or a field shows, as the name of the attribute that has it. */
const shownBy = (node: Node) => (isBarcode(node.type) ? 'content' : 'value')

/** The selected variables that can have a format, as long as they are of the same type as the first of them. */
function placesOf(state: EditorState): Place[] {
  const { doc, selection } = state
  const { inputs } = settingsOf(state)
  const places: Place[] = []
  const add = (name: string, format: Format | null, pos: number, part?: number) => {
    const type = findInput(inputs, name)?.input.type
    if (type === 'number' || type === 'date' || type === 'boolean') places.push({ name, type, format, pos, ...(part !== undefined && { part }) })
  }
  const visit = (node: Node, pos: number) => {
    if (node.type === nodes.variable) add(node.attrs.name, node.attrs.format, pos)
  }
  const { $from, empty } = selection
  if (selection instanceof NodeSelection && (isBarcode(selection.node.type) || isField(selection.node.type))) {
    // In a larger selection they stay as they are, because scanners need to read the same as before.
    const { node } = selection
    const parts = partsOf(node.attrs[shownBy(node)])
    parts.forEach((part, i) => 'variable' in part && add(part.variable, part.format ?? null, selection.from, i))
  } else if (empty) {
    const { nodeBefore, nodeAfter } = $from
    if (nodeBefore) visit(nodeBefore, $from.pos - nodeBefore.nodeSize)
    if (nodeAfter && places.length === 0) visit(nodeAfter, $from.pos)
  } else {
    for (const range of selection.ranges) doc.nodesBetween(range.$from.pos, range.$to.pos, visit)
  }
  return places.filter(({ type }) => type === places[0]!.type)
}

export function describeVariable(state: EditorState): VariableInfo | undefined {
  const [first, ...others] = placesOf(state)
  if (!first) return undefined
  const { name, type, format } = first
  const isShared = others.every((other) => isSame(other.format, format))
  return { type, name, value: sampleOf(settingsOf(state), name), ...(isShared && { format }) }
}

/** Prints the selected variables in another way, or as they are in the data. */
export function setFormat(format: Format | null): Command {
  return (state, dispatch) => {
    const places = placesOf(state).filter(({ type }) => !format || type === format.type)
    if (places.length === 0) return false
    const { tr } = state
    for (const { pos, part } of places) {
      if (part === undefined) {
        tr.setNodeAttribute(pos, 'format', format)
        continue
      }
      const node = tr.doc.nodeAt(pos)!
      const next = partsOf(node.attrs[shownBy(node)]).map((old, i) => {
        return i === part && 'variable' in old ? { variable: old.variable, ...(format && { format }) } : old
      })
      setWords(tr, pos, shownBy(node), next)
    }
    dispatch?.(tr)
    return true
  }
}
