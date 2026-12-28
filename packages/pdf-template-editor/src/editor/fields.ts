import type { Attrs, Mark, Node, ResolvedPos } from 'prosemirror-model'
import type { Command, EditorState, Transaction } from 'prosemirror-state'
import type {
  Choice,
  Comparison,
  Condition,
  FieldKind,
  Format,
  FormField,
  InputType,
  Test,
  Words,
  WordsPart,
} from '../types.js'
import { cellAt, descriptionsOf, groupsOf, hasTextBehind, isQuestion } from './descriptions.js'
import {
  canBeUsed,
  clashWith,
  findInput,
  freeName,
  insideProblem,
  listsAround,
  listsFor,
  spellingProblem,
  testsOf,
} from './inputs.js'
import { nameFrom } from './labels.js'
import { BODY, fieldsOf, type FieldAt, type NodeAt } from './places.js'
import { isField, isSame, nodes, schema, type Settings } from './schema.js'
import { selectedNode } from './select.js'
import { conditionOf, partsOf, tidyWords } from './words.js'

const { form_field, variable, pdf_page } = nodes

// What people can fill in in the finished PDF. Fields with the same name are one field that is there in several places, and
// radio buttons with the same name belong together.

/** What people can insert. */
export type NewField = 'line' | 'lines' | Exclude<FieldKind, 'text'>

interface NewFieldInfo {
  name: string
  /** What people do with it, in a few words. */
  holds: string
  /** Its name as long as nothing says what it's about. */
  base: string
  attrs: Pick<FormField, 'kind' | 'width' | 'height' | 'multiline' | 'options'>
}

export const newFields: Record<NewField, NewFieldInfo> = {
  line: { name: 'Text', holds: 'one line', base: 'text', attrs: { kind: 'text', width: 160, height: 20 } },
  lines: {
    name: 'Long text',
    holds: 'several lines',
    base: 'text',
    attrs: { kind: 'text', width: 320, height: 60, multiline: true },
  },
  checkbox: { name: 'Check box', holds: 'yes or no', base: 'tick', attrs: { kind: 'checkbox', width: 11, height: 11 } },
  radio: { name: 'Radio button', holds: 'one of several answers', base: 'choice', attrs: { kind: 'radio', width: 11, height: 11 } },
  dropdown: {
    name: 'Dropdown',
    holds: 'a list of answers',
    base: 'choice',
    attrs: { kind: 'dropdown', width: 160, height: 20, options: ['Option 1', 'Option 2'] },
  },
  signature: { name: 'Signature', holds: 'room to sign', base: 'signature', attrs: { kind: 'signature', width: 200, height: 50 } },
}

/** Dark enough for everybody to see where a field is. */
const newBorder = { color: '#7F8A99', width: 0.75 }

/** What kinds of fields are called in the middle of a sentence. */
const kindNames: Record<FieldKind, string> = {
  text: 'text field',
  checkbox: 'check box',
  radio: 'radio button',
  dropdown: 'dropdown',
  signature: 'signature',
}

/** The selected field. */
export function currentField(state: EditorState): NodeAt | undefined {
  const selected = selectedNode(state)
  return selected && isField(selected.node.type) ? selected : undefined
}

/** All places where a field is, or all buttons of a group. */
function placesOf(doc: Node, name: string): FieldAt[] {
  return groupsOf(doc).get(name) ?? []
}

// New fields

/** A new field that isn't wider than this. It needs a name, which depends on what is around it. */
export function newField(kind: NewField, room: number): Node {
  const { attrs } = newFields[kind]
  return form_field.create({ ...attrs, name: '', width: Math.min(attrs.width, room), border: newBorder })
}

/** Gives a new field a name that says what it's about, or adds a new radio button to those next to it. */
export function introduce(tr: Transaction, pos: number): void {
  const { kind } = tr.doc.nodeAt(pos)!.attrs
  const beside = kind === 'radio' ? groupBeside(tr.doc, pos) : undefined
  if (beside) joinGroup(tr, pos, placesOf(tr.doc, beside.node.attrs.name))
  else tr.setNodeAttribute(pos, 'name', newName(tr.doc, pos))
}

/** Makes a radio button one more answer to a question. */
function joinGroup(tr: Transaction, pos: number, group: readonly FieldAt[]): void {
  const { option, checked } = tr.doc.nodeAt(pos)!.attrs
  const [first] = group
  becomePlaceOf(tr, pos, first!.node)
  const has = (setting: string, value: unknown) => group.some(({ node }) => node.attrs[setting] === value)
  if (option !== null && has('option', option)) tr.setNodeAttribute(pos, 'option', null)
  if (checked === true && has('checked', true)) tr.setNodeAttribute(pos, 'checked', false)
  const { input } = answerInput(first!.node) ?? {}
  if (input !== undefined) decideFrom(tr, pos, input)
}

const namesIn = (doc: Node): string[] => [...groupsOf(doc).keys()].filter(Boolean)

const baseOf = (kind: FieldKind) => Object.values(newFields).find(({ attrs }) => attrs.kind === kind)!.base

/** A name for a field that doesn't have one. */
function newName(doc: Node, pos: number): string {
  return nameFromLabel(doc, pos) ?? freeName(baseOf(doc.nodeAt(pos)!.attrs.kind), namesIn(doc))
}

/** A free name that comes from the label of a field, or from the text around it. */
function nameFromLabel(doc: Node, pos: number): string | undefined {
  const { name: old, label } = doc.nodeAt(pos)!.attrs
  const words: Words | null = label ?? descriptionsOf(doc).get(pos)?.label ?? null
  const name = nameFrom(partsOf(words).flatMap((part) => ('text' in part ? [part.text] : [])).join(' '))
  return name && freeName(name, namesIn(doc).filter((other) => other !== old))
}

/** Whether nobody has said yet what a field is called. */
const isAutomatic = (name: string) => /^(text|tick|choice|signature)\d*$/.test(name)

/** How far radio buttons on a page of a PDF are away from each other at most: in a line, and below each other. */
const [NEXT, BELOW] = [130, 45]
/** How far they can be out of line. */
const OFF = 6

/** A radio button that a new one belongs to: next to it, or above or below it in a list of answers. */
function groupBeside(doc: Node, pos: number): FieldAt | undefined {
  const $pos = doc.resolve(pos)
  const radios = fieldsOf(doc).filter(({ node, pos: other }) => node.attrs.kind === 'radio' && other !== pos)
  if ($pos.parent.type === pdf_page) {
    const place = ({ attrs }: Node) => ({ x: attrs.placement?.x ?? 0, y: attrs.placement?.y ?? 0 })
    const own = place($pos.nodeAfter!)
    const near = radios.flatMap((field) => {
      if (doc.resolve(field.pos).parent !== $pos.parent) return []
      const [x, y] = [Math.abs(place(field.node).x - own.x), Math.abs(place(field.node).y - own.y)]
      return (y < OFF && x < NEXT) || (x < OFF && y < BELOW) ? [{ field, distance: x + y }] : []
    })
    return near.sort((a, b) => a.distance - b.distance)[0]?.field
  }
  const before = radios.filter((field) => field.pos < pos).at(-1)
  const after = radios.find((field) => field.pos > pos)
  const isNear = (field: FieldAt | undefined) => field && belongTogether(doc.resolve(field.pos), $pos)
  return isNear(before) ? before : isNear(after) ? after : undefined
}

/** Whether two radio buttons seem to be answers to the same question. The second one is new. */
function belongTogether($other: ResolvedPos, $pos: ResolvedPos): boolean {
  const { doc, parent } = $pos
  if (!parent.isTextblock || !$other.parent.isTextblock || !isSameRepeat($other, $pos)) return false
  const [$first, $last] = $other.pos < $pos.pos ? [$other, $pos] : [$pos, $other]
  // A text such as `Do you sail?` between them asks something new.
  if ($first.sameParent($last)) return !/[?:]\s*$/.test(doc.textBetween($first.pos + 1, $last.pos, ' ', ' '))
  if (parent.textBetween(0, $pos.parentOffset).trim()) return false
  const [cell, other] = [cellAt($pos), cellAt($other)]
  if (cell || other) {
    if (cell?.row.table !== other?.row.table) return false
    if (cell!.row.pos === other!.row.pos) return true
    return cell!.index === other!.index && !isQuestion($pos) && !isQuestion($other) && !hasOthers($other)
  }
  if ($pos.node(-1) !== $other.node(-1)) return false
  const between = $pos.node(-1).children.slice($first.index(-1) + 1, $last.index(-1))
  return between.length <= 1 && between.every(({ content }) => content.size === 0)
}

/** Whether there are more radio buttons in the table row around this one. */
function hasOthers($pos: ResolvedPos): boolean {
  let count = 0
  cellAt($pos)?.row.node.descendants(({ type, attrs }) => {
    if (isField(type) && attrs.kind === 'radio') count++
  })
  return count > 1
}

/** Whether two places repeat for the same lists. */
function isSameRepeat($one: ResolvedPos, $other: ResolvedPos): boolean {
  const { inputs } = $one.doc.attrs.settings
  return isSame(listsAround($one, inputs), listsAround($other, inputs))
}

// Settings

/** What a field is like in all places where it is. */
const common = ['label', 'required', 'readOnly', 'value', 'multiline', 'maxLength', 'options', 'editable']

export type FieldChange = Partial<Omit<FormField, 'kind' | 'name' | 'label' | 'option' | 'value'>> & {
  label?: Words | null
  option?: string | null
  value?: Words | null
}

function change(tr: Transaction, { node, pos }: NodeAt, settings: FieldChange): void {
  const { kind, name } = node.attrs
  const places = placesOf(tr.doc, name)
  for (const [setting, value] of Object.entries(settings)) {
    const isCommon = common.includes(setting) || (setting === 'checked' && kind !== 'radio')
    for (const place of isCommon ? places : [{ pos }]) tr.setNodeAttribute(place.pos, setting, value)
  }
  // Of radio buttons, only one can be on.
  const others = kind === 'radio' && settings.checked === true ? places.filter((place) => place.pos !== pos) : []
  for (const { node, pos } of others) if (node.attrs.checked === true) tr.setNodeAttribute(pos, 'checked', false)
}

/** Changes the selected field. What isn't only about this place changes wherever the field is. */
export function changeField(settings: FieldChange): Command {
  return withField((tr, field) => change(tr, field, settings))
}

function withField(edit: (tr: Transaction, field: NodeAt, state: EditorState) => void): Command {
  return (state, dispatch) => {
    const field = currentField(state)
    if (!field) return false
    const { tr } = state
    edit(tr, field, state)
    dispatch?.(tr)
    return true
  }
}

/** Says what to fill in or to tick. A box without any text around it gets the text behind it on the page. */
export function setLabel(label: Words | null): Command {
  return withField((tr, field) => {
    const { pos, node } = field
    const { kind, name, label: old } = node.attrs
    const around = descriptionsOf(tr.doc).get(pos)?.label ?? null
    const isBare = kind === 'checkbox' && around === null && old === null
    const isWritten = isBare && label !== null && writeBehind(tr, field, partsOf(label))
    // What the text around it says doesn't have to be said again.
    change(tr, field, { label: isWritten || isSame(label, around) ? null : label })
    const next = isAutomatic(name) ? nameFromLabel(tr.doc, pos) : undefined
    if (next) for (const place of placesOf(tr.doc, name)) tr.setNodeAttribute(place.pos, 'name', next)
  })
}

/** Says what a radio button stands for. If there's no text next to it yet, it's also written on the page. */
export function setOption(option: string | null): Command {
  return withField((tr, field) => {
    const { pos, node } = field
    const { name, option: old } = node.attrs
    const input = answerInput(node)?.input
    tr.setNodeAttribute(pos, 'option', null)
    const around = descriptionsOf(tr.doc).get(pos)!
    const isBare = around.isNumbered && (old === null || isNumbered(old))
    const isWritten = isBare && option !== null && writeBehind(tr, field, [{ text: option }])
    if (!isWritten && option !== null && option !== around.option) tr.setNodeAttribute(pos, 'option', option)
    // If the data says which button is on, it has to be about the new answer.
    if (input !== undefined) decideFrom(tr, pos, input)
    // A group that nobody has named yet can get its name from the question by now.
    const next = isAutomatic(name) ? nameFromLabel(tr.doc, pos) : undefined
    if (next) for (const place of placesOf(tr.doc, name)) tr.setNodeAttribute(place.pos, 'name', next)
  })
}

/** Whether an option only says which one it is, because nobody has given it a text. */
export const isNumbered = (option: string): boolean => /^Option \d+$/.test(option)

/** Why the selected radio button can't stand for this, or undefined if it can. */
export function optionProblem(state: EditorState, option: string): string | undefined {
  const field = currentField(state)
  const others = field ? placesOf(state.doc, field.node.attrs.name).filter(({ pos }) => pos !== field.pos) : []
  const descriptions = descriptionsOf(state.doc)
  const isTaken = others.some(({ pos }) => descriptions.get(pos)!.option === option)
  return isTaken ? `There is already a button for “${option}”.` : undefined
}

/** Writes something behind a box in a line of text. */
function writeBehind(tr: Transaction, { node, pos }: NodeAt, parts: WordsPart[]): boolean {
  const $pos = tr.doc.resolve(pos)
  if (!$pos.parent.isTextblock || hasTextBehind($pos)) return false
  const { nodeAfter } = tr.doc.resolve(pos + 1)
  const isBeforeField = nodeAfter !== null && isField(nodeAfter.type)
  const all: WordsPart[] = [{ text: '  ' }, ...parts, ...(isBeforeField ? [{ text: '   ' }] : [])]
  tr.insert(pos + 1, all.map((part) => toNode(part, node.marks)))
  return true
}

const toNode = (part: WordsPart, marks: readonly Mark[]): Node => {
  return 'text' in part ? schema.text(part.text, marks) : variable.create({ name: part.variable, format: part.format }, null, marks)
}

/** What people can choose from, with one option in each line. If programs get another value, it's behind an equals sign. */
export function optionsToText(options: readonly Choice[]): string {
  return options.map(choiceToText).join('\n')
}

const choiceToText = (choice: Choice): string => {
  return typeof choice === 'string' || choice.text === choice.value ? textOf(choice) : `${choice.text} = ${choice.value}`
}

const textOf = (choice: Choice) => (typeof choice === 'string' ? choice : choice.text)
export const valueOf = (choice: Choice): string => (typeof choice === 'string' ? choice : choice.value)

/** The opposite of `optionsToText`. Lines that were there before stay what they were. No value can be there twice. */
export function textToOptions(text: string, old: readonly Choice[]): Choice[] {
  const known = new Map(old.map((choice) => [choiceToText(choice), choice]))
  const options = new Map<string, Choice>()
  for (const line of text.split('\n')) {
    const trimmed = line.trim()
    if (!trimmed) continue
    const [, label, value] = /^(.*\S)\s+=\s+(\S.*)$/.exec(trimmed) ?? []
    const read = label && value && label !== value ? { text: label, value } : trimmed
    const choice = known.get(line) ?? known.get(trimmed) ?? read
    const isTaken = options.has(valueOf(choice))
    const own = isTaken ? textOf(choice) : choice
    if (!options.has(valueOf(own))) options.set(valueOf(own), own)
  }
  return [...options.values()]
}

/** Whether a dropdown can start with a text. Which text an input gives is only known with the data. */
export function isChoice(value: Words | null, options: readonly Choice[]): boolean {
  const words = tidyWords(partsOf(value))
  if (words === null || typeof words !== 'string') return true
  return options.some((choice) => [textOf(choice), valueOf(choice)].some((text) => text.trim() === words.trim()))
}

/** Changes what people can choose from. A value that isn't there any more goes, unless they can write one of their own. */
export function setOptions(options: Choice[], editable: boolean): Command {
  return withField((tr, field) => {
    const { value } = field.node.attrs
    const isKept = editable || isChoice(value, options)
    change(tr, field, { options, editable, ...(!isKept && { value: null }) })
  })
}

// Values from the data

/** The comparison that makes an input decide whether a box is ticked, or whether a radio button is the one that's on. */
function testFor(input: string, type: InputType, option: string | null): Condition | undefined {
  const test = (is: Comparison, value?: string) => ({ all: [{ input, is, ...(value !== undefined && { value }) }] }) as Condition
  if (type === 'boolean') return test('yes')
  const condition = option === null ? undefined : test('equal-to', option)
  return condition && canBeUsed(testsOf(condition)[0]!, type) ? condition : undefined
}

/** The input that has the answer that a radio button stands for, if that's what turns the button on. */
export function answerInput({ attrs }: Node): Test | undefined {
  const [test, ...others] = testsOf(conditionOf(attrs.checked))
  return attrs.kind === 'radio' && test?.is === 'equal-to' && others.length === 0 ? test : undefined
}

/** Turns a radio button on if an input has its answer. From then on, the button and the data have to agree about it. */
function decideFrom(tr: Transaction, pos: number, input: string): void {
  const { option } = descriptionsOf(tr.doc).get(pos)!
  const { inputs } = tr.doc.attrs.settings as Settings
  const { type = 'text' } = findInput(inputs, input)?.input ?? {}
  tr.setNodeAttribute(pos, 'option', option).setNodeAttribute(pos, 'checked', testFor(input, type, option) ?? false)
}

/** Whether an input of this type can say what is in the selected field at first. Signatures are always empty. */
export function takesInput(state: EditorState, field: NodeAt, name: string, type: InputType): boolean {
  const { kind } = field.node.attrs
  if (kind === 'text' || kind === 'dropdown') return canBeUsed('text', type)
  return kind !== 'signature' && conditionFrom(state, field, name, type) !== undefined
}

/** When a box is ticked or a radio button is on if an input decides that, or undefined if this one can't. */
export function conditionFrom({ doc }: EditorState, { pos }: NodeAt, name: string, type: InputType): Condition | undefined {
  return testFor(name, type, descriptionsOf(doc).get(pos)!.option)
}

/** Fills the selected field from the data. Of radio buttons, the one is on whose answer the input has. */
export function fillFrom(name: string, type: InputType, format: Format | null): Command {
  return withField((tr, field) => {
    const { kind, value, name: own } = field.node.attrs
    const part = { variable: name, ...(format && { format }) }
    const before = kind === 'text' ? partsOf(value) : []
    if (kind === 'text' || kind === 'dropdown') {
      change(tr, field, { value: [...before, ...(before.length > 0 ? [{ text: ' ' }] : []), part] })
    } else if (kind === 'checkbox' || type === 'boolean') {
      change(tr, field, { checked: testFor(name, type, null)! })
    } else {
      for (const { pos } of placesOf(tr.doc, own)) decideFrom(tr, pos, name)
    }
  })
}

// Names

/** Why the selected field can't have this name, or undefined if it can. */
export function fieldNameProblem(state: EditorState, name: string): string | undefined {
  const field = currentField(state)
  const old: string | undefined = field?.node.attrs.name
  if (!field || name === old) return undefined
  const spelling = spellingProblem(name, 'A field')
  if (spelling) return spelling
  const groups = groupsOf(state.doc)
  const clash = clashWith(name, [...groups.keys()].filter((other) => other !== old))
  if (clash === undefined) return undefined
  if (clash !== name) return insideProblem(clash)
  const [places, others] = [groups.get(old!)!, groups.get(name)!]
  const { kind } = field.node.attrs
  const other: FieldKind = others[0]!.node.attrs.kind
  if (kind !== other || kind === 'signature') return `There is already a ${kindNames[other]} called ${name}.`
  const resolve = ({ pos }: NodeAt) => state.doc.resolve(pos)
  if (!isSameRepeat(resolve(places[0]!), resolve(others[0]!))) return `${name} doesn’t repeat for the same list as this field.`
  const descriptions = descriptionsOf(state.doc)
  const optionsOf = (fields: FieldAt[]) => fields.map(({ pos }) => descriptions.get(pos)!.option)
  const twice = kind === 'radio' ? optionsOf(places).find((option) => optionsOf(others).includes(option)) : undefined
  return twice ? `There is already a button called ${name} for “${twice}”.` : undefined
}

/** Gives the selected field another name. If there's already one with that name, it becomes a further place of that one. */
export function setName(name: string): Command {
  return (state, dispatch) => {
    if (fieldNameProblem(state, name)) return false
    return withField((tr, { node }) => {
      const [other] = placesOf(tr.doc, name)
      for (const { pos } of placesOf(tr.doc, node.attrs.name)) {
        if (other) becomePlaceOf(tr, pos, other.node)
        else tr.setNodeAttribute(pos, 'name', name)
      }
    })(state, dispatch)
  }
}

const commonOf = ({ kind }: Attrs) => (kind === 'radio' ? common : [...common, 'checked'])

/** Makes a field one with another, which already says what they are like. */
function becomePlaceOf(tr: Transaction, pos: number, { attrs }: Node): void {
  for (const setting of ['name', ...commonOf(attrs)]) tr.setNodeAttribute(pos, setting, attrs[setting])
}

/** Makes the selected place a field of its own. */
export const separateField: Command = withField((tr, { pos }) => {
  tr.setNodeAttribute(pos, 'name', '')
  tr.setNodeAttribute(pos, 'name', newName(tr.doc, pos))
})

// Fields that come from elsewhere

/**
 * Gives fields that weren't in the document before names of their own, if there are already others with theirs. A single
 * radio button becomes a further one of its group.
 */
export function introduceCopies(tr: Transaction, old: Node): void {
  const known = new Set(fieldsOf(old).map(({ node }) => node))
  const [copies, others] = [new Map<string, number[]>(), new Map<string, FieldAt[]>()]
  for (const field of fieldsOf(tr.doc)) {
    const { name } = field.node.attrs
    if (known.has(field.node)) others.set(name, [...(others.get(name) ?? []), field])
    else copies.set(name, [...(copies.get(name) ?? []), field.pos])
  }
  for (const [name, places] of copies) {
    if (clashWith(name, [...others.keys()]) === undefined) continue
    const group = others.get(name)
    const areRadios = [group?.[0]!.node, tr.doc.nodeAt(places[0]!)].every((node) => node?.attrs.kind === 'radio')
    if (group && places.length === 1 && areRadios) {
      joinGroup(tr, places[0]!, group)
      continue
    }
    for (const pos of places) tr.setNodeAttribute(pos, 'name', '')
    const next = nameFromLabel(tr.doc, places[0]!) ?? freeName(withoutNumber(name), namesIn(tr.doc))
    for (const pos of places) tr.setNodeAttribute(pos, 'name', next)
  }
}

const withoutNumber = (name: string) => name.replace(/(?<=\p{L}[\p{L}\p{M}_-]*)\d+$/u, '')

/** What has to be the same in all places of a field, as a text. */
const looks = new WeakMap<Node, string>()

function lookOf(node: Node): string {
  const known = looks.get(node)
  if (known !== undefined) return known
  const { kind, label, value, options, ...others } = node.attrs
  const texts = [label, value].map((words) => tidyWords(partsOf(words)))
  const choices = options.map((choice: Choice) => [textOf(choice), valueOf(choice)])
  const look = JSON.stringify([kind, texts, choices, commonOf(node.attrs).map((setting) => others[setting] ?? null)])
  looks.set(node, look)
  return look
}

/**
 * Makes sure that fields work, whatever has happened to them: that none is where nobody could fill it in, and that those
 * with the same name can be one field. It leaves everything alone that is right.
 */
export function repairFields(tr: Transaction, old?: Node): Transaction {
  const now = fieldsOf(tr.doc)
  if (now.length === 0 || (old && hasSameFields(now, fieldsOf(old), old, tr.doc))) return tr
  for (const { node, pos, story, isOnAllPages } of now.reverse()) {
    if (story !== BODY || isOnAllPages) tr.delete(pos, pos + node.nodeSize)
  }
  const { inputs } = tr.doc.attrs.settings as Settings
  const fields = fieldsOf(tr.doc)
  const names = new Set<string>(fields.map(({ node }) => node.attrs.name))
  /** What the first field with each name is like, and everything that stands before a dot in these names. */
  const [known, groups] = [new Map<string, string>(), new Set<string>()]
  /** The new names of fields that can't have theirs. Those that belong together stay together. */
  const moved = new Map<string, string>()
  const [options, isOn] = [new Set<string>(), new Set<string>()]
  for (const { node, pos, repeats } of fields) {
    const { name, kind, option, checked } = node.attrs
    const look = JSON.stringify([lookOf(node), repeats.flatMap((list) => listsFor(inputs, list))])
    const key = `${name} ${look}`
    const fits = (name: string) => {
      if (known.has(name)) return known.get(name) === look && kind !== 'signature'
      return !groups.has(name) && !groupsAround(name).some((group) => known.has(group))
    }
    let next = moved.get(key) ?? name
    if (!fits(next)) {
      next = freeName(withoutNumber(name) || baseOf(kind), [...names])
      names.add(next)
      moved.set(key, next)
    }
    known.set(next, look)
    for (const group of groupsAround(next)) groups.add(group)
    if (next !== name) tr.setNodeAttribute(pos, 'name', next)
    if (kind !== 'radio') continue
    const answer = `${next} ${option}`
    if (option !== null && options.has(answer)) tr.setNodeAttribute(pos, 'option', null)
    options.add(answer)
    if (checked !== true) continue
    if (isOn.has(next)) tr.setNodeAttribute(pos, 'checked', false)
    isOn.add(next)
  }
  return tr
}

/** What stands before each dot in a name. */
function groupsAround(name: string): string[] {
  return [...name.matchAll(/\./g)].map(({ index }) => name.slice(0, index))
}

/** Whether nothing has happened to the fields since they were right. */
function hasSameFields(now: Fields, before: Fields, old: Node, doc: Node): boolean {
  if (now.length !== before.length || old.attrs.settings.inputs !== doc.attrs.settings.inputs) return false
  return now.every(({ node, story, repeats, isOnAllPages }, i) => {
    const known = before[i]!
    const isSamePlace = story === known.story && isOnAllPages === known.isOnAllPages && isSame(repeats, known.repeats)
    return node === known.node && isSamePlace
  })
}

type Fields = ReturnType<typeof fieldsOf>
