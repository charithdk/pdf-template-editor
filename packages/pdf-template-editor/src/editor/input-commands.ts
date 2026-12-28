import type { Node } from 'prosemirror-model'
import type { Command, Transaction } from 'prosemirror-state'
import type { Format, Input, WordsPart } from '../types.js'
import {
  canBeUsed,
  entriesAt,
  findInput,
  fullName,
  inputsOf,
  isValue,
  pathTo,
  renameUses,
  setWords,
  usesInDetails,
  usesOf,
  valueAt,
  withValue,
  type Use,
} from './inputs.js'
import { nodes, type Settings } from './schema.js'
import { settingsOf } from './select.js'
import { changeSettings } from './styles.js'
import { changeDetails, changeParts, wordsOf } from './words.js'

/** Everything in a document that uses an input or one of its fields. */
function usesIn(doc: Node, name: string): Use[] {
  const uses = usesInDetails((doc.attrs.settings as Settings).details)
  doc.descendants((node) => void uses.push(...usesOf(node)))
  return uses.filter((use) => use.name === name || use.name.startsWith(`${name}.`))
}

/** How often an input is used in the text and in objects, in conditions, or as the list of something that repeats. */
export function countUses(doc: Node, name: string): number {
  return usesIn(doc, name).length
}

/** Where an input is used in such a way that it can't have another type. */
export function usesAgainst(doc: Node, name: string, type: Input['type']): Use[] {
  return usesIn(doc, name).filter((use) => use.name !== name || !canBeUsed(use.as, type))
}

/** Changes the inputs, or the fields of a list. */
export function changeInputs(settings: Settings, list: string | undefined, change: (inputs: Input[]) => Input[]): Settings {
  const changeIn = (inputs: Input[], list: string | undefined): Input[] => {
    if (list === undefined) return change(inputs)
    return inputs.map((input) => {
      const isAround = list.startsWith(`${input.name}.`)
      if (input.type !== 'list' || !(isAround || input.name === list)) return input
      const inside = isAround ? list.slice(input.name.length + 1) : undefined
      return { ...input, fields: changeIn(input.fields ?? [], inside) }
    })
  }
  return { ...settings, inputs: changeIn(settings.inputs, list) }
}

/** Changes the sample data, or every entry of a list in it. */
export function changeSample(settings: Settings, list: string | undefined, change: (data: unknown) => object): Settings {
  const changeIn = (data: unknown, [list, ...inside]: string[]): object => {
    if (list === undefined) return change(data)
    return withValue(data, list, entriesAt(data, list).map((entry) => changeIn(entry, inside)))
  }
  return { ...settings, sample: changeIn(settings.sample, pathTo(settings.inputs, list)) as Settings['sample'] }
}

/** Changes the sample data, or the first entry of a list, which is the one that the pages show. */
export function changeFirst(settings: Settings, list: string | undefined, change: (data: unknown) => object): Settings {
  const changeIn = (data: unknown, [list, ...inside]: string[]): object => {
    if (list === undefined) return change(data)
    const [first, ...others] = entriesAt(data, list)
    return withValue(data, list, [changeIn(first, inside), ...others])
  }
  return { ...settings, sample: changeIn(settings.sample, pathTo(settings.inputs, list)) as Settings['sample'] }
}

export const addInput = (list: string | undefined, input: Input): Command =>
  changeSettings((settings) => changeInputs(settings, list, (inputs) => [...inputs, input]))

export const removeInput = (list: string | undefined, name: string): Command =>
  changeSettings((settings) => {
    const without = changeSample(settings, list, (data) => withValue(data, name, undefined))
    return changeInputs(without, list, (inputs) => inputs.filter((input) => input.name !== name))
  })

/**
 * Changes an input. If its name changes, the text and the sample data follow. With another type, samples and formats that
 * don't fit go. `read` can make a new sample value from the old one, and say how that has to be printed to look the same.
 */
export function changeInput(
  list: string | undefined,
  name: string,
  next: Input,
  read?: (value: unknown) => { value: unknown; format: Format | null } | undefined,
): Command {
  return (state, dispatch) => {
    const { tr } = state
    let settings = settingsOf(state)
    const old = findInput(settings.inputs, fullName(list, name))?.input
    if (!old) return false
    const [from, to] = [fullName(list, name), fullName(list, next.name)]
    if (next.type !== old.type) {
      // The name of an image says nothing as a text, and no other text is the name of an image.
      const isImage = [old.type, next.type].includes('image')
      let format: Format | null = null
      settings = changeSample(settings, list, (data) => {
        const value = valueAt(data, name)
        const found = value === undefined ? undefined : read?.(value)
        format ??= found?.format ?? null
        const isKept = !found && !isImage && isValue(next.type, value)
        return isKept ? (data as object) : withValue(data, name, found?.value)
      })
      setFormats(tr, from, format)
      settings = { ...settings, details: changeDetails(settings.details, (part) => withFormat(part, from, format)) }
    }
    if (next.name !== name) {
      settings = changeSample(settings, list, (data) =>
        withValue(withValue(data, name, undefined), next.name, valueAt(data, name)),
      )
      const rename = (used: string) => {
        return used === from ? to : used.startsWith(`${from}.`) ? to + used.slice(from.length) : used
      }
      renameUses(tr, rename)
      const details = changeDetails(settings.details, (part) => {
        return rename(part.variable) === part.variable ? part : { ...part, variable: rename(part.variable) }
      })
      settings = { ...settings, details }
    }
    settings = changeInputs(settings, list, (inputs) => inputs.map((input) => (input.name === name ? next : input)))
    dispatch?.(tr.setDocAttribute('settings', settings))
    return true
  }
}

/** Gives all variables for an input the same format. In barcodes, values are always as in the data then. */
function setFormats(tr: Transaction, name: string, format: Format | null): void {
  tr.doc.descendants((node, pos) => {
    if (node.type === nodes.variable && node.attrs.name === name) tr.setNodeAttribute(pos, 'format', format)
    if (!inputsOf(node).includes(name)) return
    for (const [attribute, parts] of wordsOf(node.attrs)) {
      const next = changeParts(parts, (part) => withFormat(part, name, attribute === 'content' ? null : format))
      if (next !== parts) setWords(tr, pos, attribute, next)
    }
  })
}

function withFormat(part: WordsPart & { variable: string }, name: string, format: Format | null): WordsPart {
  return part.variable === name ? { variable: name, ...(format && { format }) } : part
}

/** Sets the sample value of an input, or that of a list's field in its first entry. */
export const setSample = (list: string | undefined, name: string, value: unknown): Command =>
  changeSettings((settings) => {
    return changeFirst(settings, list, (data) => withValue(data, name, value === '' ? undefined : value))
  })
