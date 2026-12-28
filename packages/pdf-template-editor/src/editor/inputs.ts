import type { Node, ResolvedPos } from 'prosemirror-model'
import type { Transaction } from 'prosemirror-state'
import type { Comparison, Condition, Details, Input, InputType, Test, Words, WordsPart } from '../types.js'
import { isSame, marks, nodes } from './schema.js'
import { changeParts, conditionOf, partsOf, tidyWords, wordsOf } from './words.js'

const { variable, table_row, section } = nodes

/** An input that was found by its full name, such as `orders.items.price`. */
export interface Found {
  input: Input
  /** The full names of the lists that it's in, from the outside in. */
  lists: string[]
  /** Its name in the last of them. */
  name: string
}

export function findInput(inputs: Input[], name: string): Found | undefined {
  const lists: string[] = []
  let [level, rest] = [inputs, name]
  for (;;) {
    const input = level.find((input) => input.name === rest)
    if (input) return { input, lists, name: rest }
    const list = level.find((input) => input.type === 'list' && rest.startsWith(`${input.name}.`))
    if (!list) return undefined
    rest = rest.slice(list.name.length + 1)
    lists.push(name.slice(0, name.length - rest.length - 1))
    level = list.fields ?? []
  }
}

/** The full name of the list that an input is a field of. */
export function listOf(inputs: Input[], name: string): string | undefined {
  return findInput(inputs, name)?.lists.at(-1)
}

/** The name with which something in the document uses an input. `list` is the full name of the list that it's in. */
export function fullName(list: string | undefined, name: string): string {
  return list === undefined ? name : `${list}.${name}`
}

/** The inputs themselves, or the fields of a list. */
export function inputsIn(inputs: Input[], list: string | undefined): Input[] {
  return list === undefined ? inputs : (findInput(inputs, list)?.input.fields ?? [])
}

/** The full names of all lists, each before those that are in it. */
export function allLists(inputs: Input[], around?: string): string[] {
  return inputs.flatMap(({ name, type, fields = [] }) => {
    const list = fullName(around, name)
    return type === 'list' ? [list, ...allLists(fields, list)] : []
  })
}

/** An input by its full name. */
export interface NamedInput {
  name: string
  type: InputType
}

/** The inputs that can be used inside of what repeats for these lists, or anywhere if they are all of them. */
export function usableInputs(inputs: Input[], lists: readonly string[], around?: string): NamedInput[] {
  return inputs.flatMap(({ name: own, type, fields = [] }) => {
    const name = fullName(around, own)
    return [{ name, type }, ...(lists.includes(name) ? usableInputs(fields, lists, name) : [])]
  })
}

/**
 * The lists whose fields can be used in what repeats for this one. For the items of all orders, it's also known which
 * order each belongs to.
 */
export function listsFor(inputs: Input[], list: string): string[] {
  const found = findInput(inputs, list)
  return found?.input.type === 'list' ? [...found.lists, list] : []
}

/** The lists that repeat what is around a position: those of the sections and that of the table row. */
export function listsAround($pos: ResolvedPos, inputs: Input[]): string[] {
  const lists = new Set<string>()
  for (let depth = 2; depth <= $pos.depth; depth++) {
    const { type, attrs } = $pos.node(depth)
    const repeats = (type === section || type === table_row) && attrs.repeat !== null
    if (repeats) for (const list of listsFor(inputs, attrs.repeat)) lists.add(list)
  }
  return [...lists]
}

// What a document takes from the data

/**
 * An input that is used somewhere: as text, also in a barcode or a description, as an image, for repeating something, or in
 * a condition.
 */
export interface Use {
  name: string
  as: 'text' | 'image' | 'list' | Test
}

export function usesOf({ type, attrs, marks: set }: Node): Use[] {
  const uses: Use[] = []
  const add = (name: string, as: Use['as']) => uses.push({ name, as })
  if (type === variable) add(attrs.name, 'text')
  if ((type === table_row || type === section) && attrs.repeat !== null) add(attrs.repeat, 'list')
  if (attrs.variable) add(attrs.variable, 'image')
  for (const part of wordsOf(attrs).flatMap(([, parts]) => parts)) if ('variable' in part) add(part.variable, 'text')
  for (const when of [attrs.when, conditionOf(attrs.checked), marks.when.isInSet(set)?.attrs.value]) {
    for (const test of testsOf(when)) add(test.input, test)
  }
  return uses
}

/** The inputs in the texts that say what the document is. */
export function usesInDetails(details: Details): Use[] {
  const parts = Object.values(details).flatMap((words) => partsOf(words))
  return parts.flatMap((part) => ('variable' in part ? [{ name: part.variable, as: 'text' }] : []))
}

/** The names of all inputs that something uses. */
export function inputsOf(node: Node): string[] {
  return usesOf(node).map(({ name }) => name)
}

export function testsOf(when: Condition | null | undefined): Test[] {
  return when ? ('all' in when ? when.all : when.any) : []
}

/** A condition with other tests, or none if all of them are gone. If nothing changes, it's still the same one. */
export function changeTests(when: Condition | null, change: (test: Test) => Test | undefined): Condition | null {
  const tests = testsOf(when)
  const next = tests.flatMap((test) => change(test) ?? [])
  if (next.length === tests.length && next.every((test, i) => test === tests[i])) return when
  return next.length > 0 ? (when && 'all' in when ? { all: next } : { any: next }) : null
}

/** A condition that needs two others at once. If one can't say that, it's only the second of them. */
export function joinConditions(one: Condition | null, other: Condition | null): Condition | null {
  if (!one || !other || isSame(one, other)) return other ?? one
  const needsAll = (when: Condition) => 'all' in when || when.any.length === 1
  if (!needsAll(one) || !needsAll(other)) return other
  return { all: [...testsOf(one), ...testsOf(other).filter((test) => !testsOf(one).some((known) => isSame(known, test)))] }
}

/** Changes a condition of a block, or those of the pieces of text in a range. */
export function setWhen(tr: Transaction, node: Node, pos: number, when: Condition | null): void {
  if (!node.isInline) tr.setNodeAttribute(pos, 'when', when)
  else if (when) tr.addMark(pos, pos + node.nodeSize, marks.when.create({ value: when }))
  else tr.removeMark(pos, pos + node.nodeSize, marks.when)
}

export function whenOf(node: Node): Condition | null {
  return node.isInline ? (marks.when.isInSet(node.marks)?.attrs.value ?? null) : (node.attrs.when ?? null)
}

/** Gives inputs other names, wherever a document uses them. */
export function renameUses(tr: Transaction, rename: (name: string) => string): void {
  const { doc } = tr
  const renamed = <T extends object>(object: T, property: keyof T, name: string): T => {
    return rename(name) === name ? object : { ...object, [property]: rename(name) }
  }
  doc.descendants((node, pos) => {
    const { type, attrs } = node
    if (usesOf(node).every(({ name }) => rename(name) === name)) return
    if (type === variable) tr.setNodeAttribute(pos, 'name', rename(attrs.name))
    if ((type === table_row || type === section) && attrs.repeat !== null) tr.setNodeAttribute(pos, 'repeat', rename(attrs.repeat))
    if (attrs.variable) tr.setNodeAttribute(pos, 'variable', rename(attrs.variable))
    for (const [name, parts] of wordsOf(attrs)) {
      const next = changeParts(parts, (part) => renamed(part, 'variable', part.variable))
      if (next !== parts) setWords(tr, pos, name, next)
    }
    const renameTests = (when: Condition) => changeTests(when, (test) => renamed(test, 'input', test.input))
    const [when, checked] = [whenOf(node), conditionOf(attrs.checked)]
    if (when) setWhen(tr, node, pos, renameTests(when))
    if (checked) tr.setNodeAttribute(pos, 'checked', renameTests(checked))
  })
}

/** Changes one of the texts of an object. */
export function setWords(tr: Transaction, pos: number, name: string, parts: WordsPart[]): void {
  // Barcodes can be empty for a while, but they always have a content.
  tr.setNodeAttribute(pos, name, name === 'content' ? parts : tidyWords(parts))
}

// Types

/** The types whose values can be printed as text. */
export const textTypes: InputType[] = ['text', 'number', 'date', 'boolean']

/** The inputs that a text can have inside of what repeats for these lists. */
export function namesForText(inputs: Input[], lists: readonly string[]): string[] {
  return usableInputs(inputs, lists).flatMap(({ name, type }) => (textTypes.includes(type) ? [name] : []))
}

/** Why a text can't have the inputs that are in it, or undefined if it can. `names` are those that it can have. */
export function wordsProblem(words: Words | null, inputs: Input[], names: readonly string[]): string | undefined {
  for (const part of partsOf(words)) {
    if (!('variable' in part) || names.includes(part.variable)) continue
    const { variable } = part
    const type = findInput(inputs, variable)?.input.type
    if (!type) return `There is no input called ${variable}.`
    if (textTypes.includes(type)) return `${variable} can only be in what repeats for its list.`
    return `${variable} is ${type === 'image' ? 'an image' : 'a list'}, which can’t be in a text.`
  }
  return undefined
}

const comparable: InputType[] = ['text', 'number', 'date']
const ordered: InputType[] = ['number', 'date']

/** The types of inputs that a comparison works for. */
export const comparisons: Record<Comparison, InputType[]> = {
  given: [...textTypes, 'image', 'list'],
  missing: [...textTypes, 'image', 'list'],
  yes: ['boolean'],
  no: ['boolean'],
  'equal-to': comparable,
  'not-equal-to': comparable,
  'more-than': ordered,
  'less-than': ordered,
  'at-least': ordered,
  'at-most': ordered,
}

/** Whether a comparison needs something to compare with. */
export function needsValue(is: Comparison): boolean {
  return !['given', 'missing', 'yes', 'no'].includes(is)
}

/** Whether an input of this type can be used like this. */
export function canBeUsed(as: Use['as'], type: InputType): boolean {
  if (as === 'text') return textTypes.includes(type)
  if (typeof as === 'string') return as === type
  return comparisons[as.is].includes(type) && (!needsValue(as.is) || isValue(type, as.value))
}

/** Whether something can be the value of an input, as the engine reads it. Blank text is none. */
export function isValue(type: InputType, value: unknown): boolean {
  if (typeof value === 'string' && !value.trim()) return false
  switch (type) {
    case 'text':
      return typeof value === 'string' || typeof value === 'number'
    case 'number':
      return isNumber(value)
    case 'date':
      return isDate(value)
    case 'boolean':
      return typeof value === 'boolean' || (typeof value === 'string' && /^(true|false)$/i.test(value.trim()))
    case 'image':
      return typeof value === 'string'
    case 'list':
      return Array.isArray(value)
  }
}

function isNumber(value: unknown): boolean {
  if (typeof value !== 'string') return typeof value === 'number'
  const [isRight, exponent = 0] = /^-?\d+(?:\.\d+)?(?:e([+-]?\d+))?$/i.exec(value.trim()) ?? []
  return isRight !== undefined && Math.abs(Number(exponent)) <= 400
}

const zone = String.raw`(Z|[+-]\d{2}(:?\d{2})?)(\[.+\])?`
const time = String.raw`[T ]([01]\d|2[0-3]):[0-5]\d(:[0-5]\d(\.\d+)?)?(${zone})?`
const date = new RegExp(String.raw`^(\d{4})-(\d{2})-(\d{2})(${time})?$`, 'i')

function isDate(value: unknown): boolean {
  const [, year, month, day] = (typeof value === 'string' && date.exec(value.trim())) || []
  if (!year) return false
  const found = new Date(Date.UTC(Number(year), Number(month) - 1, Number(day)))
  return Number(year) > 0 && found.getUTCMonth() === Number(month) - 1 && found.getUTCDate() === Number(day)
}

// Names

/** What a name looks like once it's typed: spaces can't be part of it. */
export function tidyName(name: string): string {
  return name.trim().replace(/\s+/g, '_')
}

/** Why an input can't have this name, or undefined if it can. `others` are the names it must not clash with. */
export function nameProblem(name: string, others: string[]): string | undefined {
  const problem = spellingProblem(name, 'An input')
  if (problem) return problem
  const clash = clashWith(name, others)
  return clash === name ? `There is already an input called ${name}.` : clash && insideProblem(clash)
}

/** What's wrong with a name in itself. `owner` is what has it. */
export function spellingProblem(name: string, owner: string): string | undefined {
  if (!name) return `${owner} needs a name.`
  const isFine = name.split('.').every((part) => /^[\p{L}\p{N}\p{Mn}\p{Mc}_-]+$/u.test(part))
  return isFine ? undefined : 'Names use letters, digits, - and _, with dots to group them.'
}

export const insideProblem = (clash: string): string => {
  return `This can’t be used together with ${clash}, because one is inside the other.`
}

/** A name that can't be there together with this one. */
export function clashWith(name: string, others: readonly string[]): string | undefined {
  return others.find((other) => other === name || other.startsWith(`${name}.`) || name.startsWith(`${other}.`))
}

/** A name that isn't used yet. */
export function freeName(base: string, others: readonly string[]): string {
  // Nothing can be inside something that has a name already, whatever it's called there.
  const outside = others.find((other) => base.startsWith(`${other}.`))
  if (outside !== undefined) return freeName(freeName(outside, others) + base.slice(outside.length), others)
  let name = base
  for (let i = 2; clashWith(name, others) !== undefined; i++) name = `${base}${i}`
  return name
}

/** `unit_price` becomes `Unit price`. */
export function label(name: string): string {
  const words = name.replace(/[._-]+/g, ' ').trim()
  return words.charAt(0).toUpperCase() + words.slice(1)
}

// Sample data

type Data = Record<string, unknown>

const isData = (value: unknown): value is Data => typeof value === 'object' && value !== null && !Array.isArray(value)

/** Reads a value where dots lead into groups. */
export function valueAt(data: unknown, name: string): unknown {
  // Every object in JavaScript also has things that nobody put there, such as `constructor`.
  const next = (value: unknown, part: string) => (isData(value) && Object.hasOwn(value, part) ? value[part] : undefined)
  return name.split('.').reduce<unknown>(next, data)
}

/** A copy of the data with another value. Without a value, the entry goes, and so do groups that it leaves empty. */
export function withValue(data: unknown, name: string, value: unknown): Data {
  const [part, ...rest] = name.split('.') as [string, ...string[]]
  const { [part]: old, ...others } = isData(data) ? data : {}
  const next = rest.length > 0 ? withValue(old, rest.join('.'), value) : value
  const isGone = next === undefined || (rest.length > 0 && Object.keys(next as Data).length === 0)
  if (isGone) return others
  // Entries keep their order, so that the data reads the same after a change.
  return isData(data) && Object.hasOwn(data, part) ? { ...data, [part]: next } : { ...others, [part]: next }
}

/** The entries of a list in the data, or none. */
export function entriesAt(data: unknown, name: string): unknown[] {
  const entries = valueAt(data, name)
  return Array.isArray(entries) ? entries : []
}

/** The lists that lead to the fields of one, each with its name in the list before. */
export function pathTo(inputs: Input[], list: string | undefined): string[] {
  if (list === undefined) return []
  const { lists = [], name = list } = findInput(inputs, list) ?? {}
  return [...lists.map((around, i) => around.slice(i > 0 ? lists[i - 1]!.length + 1 : 0)), name]
}

/** The value of an input in the sample data. For a field of a list, it's that of the first entry. */
export function sampleOf({ inputs, sample }: { inputs: Input[]; sample: unknown }, name: string): unknown {
  const found = findInput(inputs, name)
  if (!found) return undefined
  const entry = pathTo(inputs, found.lists.at(-1)).reduce((data, list) => entriesAt(data, list)[0], sample)
  return valueAt(entry, found.name)
}
