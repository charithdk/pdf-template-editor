import type { Fragment } from 'prosemirror-model'
import type { Input, Style } from '../types.js'
import { entriesAt, inputsOf, nameProblem, textTypes, valueAt, withValue } from './inputs.js'
import type { Settings } from './schema.js'

/** What a part of a document needs from its template. It's copied along, so that it also works in another one. */
export interface Belongings {
  inputs: Input[]
  sample: Settings['sample']
  styles: Record<string, Style>
}

export function belongingsOf(content: Fragment, settings: Settings): Belongings {
  const names = new Set<string>()
  const looks = new Set<string>()
  content.descendants((node) => {
    for (const name of inputsOf(node)) names.add(name)
    if (node.isTextblock) looks.add(node.attrs.style)
  })
  const used = (inputs: Input[], around: string): Input[] =>
    inputs.flatMap((input) => {
      const name = around + input.name
      if (input.type !== 'list') return names.has(name) ? [input] : []
      const fields = used(input.fields ?? [], `${name}.`)
      return fields.length > 0 || names.has(name) ? [{ ...input, fields }] : []
    })
  const inputs = used(settings.inputs, '')
  const styles = Object.entries(settings.styles).filter(([key]) => looks.has(key))
  return { inputs, sample: samplesFor(inputs, settings.sample) as Settings['sample'], styles: Object.fromEntries(styles) }
}

/** The part of the sample data that some inputs have. Images only have a name in it, which means nothing elsewhere. */
function samplesFor(inputs: Input[], data: unknown): object {
  return inputs.reduce<object>((picked, { name, type, fields = [] }) => {
    if (type === 'image') return picked
    const value = valueAt(data, name)
    const isList = type === 'list' && Array.isArray(value)
    return withValue(picked, name, isList ? value.map((entry) => samplesFor(fields, entry)) : value)
  }, {})
}

/** Adds what pasted content needs and the template doesn't have yet. What has the same name here stays as it is. */
export function withBelongings(settings: Settings, { inputs, sample, styles }: Belongings): Settings {
  const merged = mergeInputs(settings.inputs, inputs)
  const missing = Object.entries(styles).filter(([key]) => !Object.hasOwn(settings.styles, key))
  if (merged === settings.inputs && missing.length === 0) return settings
  return {
    ...settings,
    inputs: merged,
    sample: mergeSamples(settings.sample, sample, settings.inputs, merged) as Settings['sample'],
    styles: { ...settings.styles, ...Object.fromEntries(missing) },
  }
}

/** Adds inputs and fields of lists that aren't there yet. If there are none, it's still the same list. */
function mergeInputs(known: Input[], added: Input[]): Input[] {
  let merged = known
  for (const input of added) {
    const same = merged.find(({ name }) => name === input.name)
    if (!same) {
      const isFine = !nameProblem(input.name, merged.map(({ name }) => name))
      if (isFine) merged = [...merged, input]
    } else if (same.type === 'list' && input.type === 'list') {
      const old = same.fields ?? []
      const fields = mergeInputs(old, input.fields ?? [])
      if (fields !== old) merged = merged.map((other) => (other === same ? { ...same, fields } : other))
    }
  }
  return merged
}

/** Adds the sample values of inputs that are new, also in the entries of lists that were there before. */
function mergeSamples(data: unknown, added: unknown, known: Input[], merged: Input[]): object {
  return merged.reduce<object>((data, input) => {
    const { name, fields = [] } = input
    const old = known.find((other) => other.name === name)
    if (old === input) return data
    if (!old) return withValue(data, name, valueAt(added, name))
    const [entries, more] = [entriesAt(data, name), entriesAt(added, name)]
    const next = entries.map((entry, i) => mergeSamples(entry, more[i] ?? more[0], old.fields ?? [], fields))
    return withValue(data, name, entries.length > 0 ? next : more)
  }, data as object)
}

/** Reads belongings from the clipboard, where any program can write. */
export function readBelongings(json: string): Belongings | undefined {
  try {
    const { inputs, sample, styles } = JSON.parse(json) as Belongings
    const isStyle = ({ name, font, color, size, lineSpacing }: Style) =>
      [name, font, color].every((value) => typeof value === 'string') && size > 0 && lineSpacing > 0
    const isFine = inputs.every((input) => isInput(input)) && Object.values(styles).every(isStyle)
    return isFine ? { inputs, sample, styles } : undefined
  } catch {
    return undefined
  }
}

/** Lists that are deeper inside each other than this can't have been made by anybody. */
const DEEPEST = 20

const isInput = ({ name, type, fields = [] }: Input, depth = 0): boolean => {
  if (typeof name !== 'string' || nameProblem(name, [])) return false
  if (type === 'list') return depth < DEEPEST && fields.every((field) => isInput(field, depth + 1))
  return type === 'image' || textTypes.includes(type)
}
