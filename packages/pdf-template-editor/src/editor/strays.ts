import { NodeRange, type Node } from 'prosemirror-model'
import type { Transaction } from 'prosemirror-state'
import type { Condition, Format, Input } from '../types.js'
import { canBeUsed, changeTests, findInput, joinConditions, listsFor, setWhen, setWords, whenOf, type Use } from './inputs.js'
import { marks, nodes, schema } from './schema.js'
import { conditionOf, wordsOf } from './words.js'

const { paragraph, variable, page_field, table_row, section, shape } = nodes

/** Something that could never show anything, where it is. */
export interface Stray {
  pos: number
  /** The list that would have to repeat around it, or that already does. */
  list: string | undefined
  /** Puts it right. It gets the position when everything behind it has already changed. */
  fix: (tr: Transaction, pos: number) => void
}

/**
 * Finds what takes something from an input that there isn't, or from a list outside of what repeats for it. When it's put
 * right, it becomes text, which can be seen and doesn't keep the template from being saved.
 *
 * `lists` are those that repeat what is around the node.
 */
export function straysIn(node: Node, pos: number, inputs: Input[], lists: readonly string[]): Stray[] {
  const strays: Stray[] = []
  /** Why an input can't be used like this: a list is missing, or something else. */
  const problemWith = (name: string, as: Use['as'], lists: readonly string[]): { list?: string } | undefined => {
    const found = findInput(inputs, name)
    if (!found || !canBeUsed(as, found.input.type)) return {}
    const list = found.lists.filter((list) => !lists.includes(list)).at(-1)
    return list === undefined ? undefined : { list }
  }
  const isFormatFor = (name: string, format?: Format | null) => !format || findInput(inputs, name)?.input.type === format.type
  const visit = (node: Node, pos: number, lists: readonly string[]) => {
    const { type, attrs } = node
    const add = (list: string | undefined, fix: Stray['fix']) => strays.push({ pos, list, fix })
    const repeat: string | null = type === section || type === table_row ? attrs.repeat : null
    const own = repeat === null ? [] : listsFor(inputs, repeat)
    // Nothing repeats for a list twice.
    const isTwice = repeat !== null && lists.includes(repeat)
    const isOnce = isTwice || own.length === 0
    const around = isOnce ? lists : [...new Set([...lists, ...own])]
    let missing: string | undefined
    const usable = (when: Condition | null) =>
      changeTests(when, (test) => {
        const problem = problemWith(test.input, test, around)
        missing ??= problem?.list
        return problem ? undefined : test
      })
    const when = whenOf(node)
    const kept = usable(when)
    const toText = (problem: { list?: string } | undefined, text: string) => {
      if (problem) add(problem.list, (tr, pos) => tr.replaceWith(pos, pos + node.nodeSize, textFor(node, text, kept)))
      return problem !== undefined
    }
    if (type === variable && toText(problemWith(attrs.name, 'text', around), attrs.name)) return
    if (type === variable && !isFormatFor(attrs.name, attrs.format)) {
      add(undefined, (tr, pos) => tr.setNodeAttribute(pos, 'format', null))
    }
    if (attrs.variable && toText(problemWith(attrs.variable, 'image', around), attrs.variable)) return
    const isStrayNumber = type === page_field && attrs.field === 'entry-number' && around.length === 0
    if (isStrayNumber && toText({}, '1')) return
    if (type === section && isOnce) {
      add(isTwice ? repeat : missing, (tr, pos) => takeApart(tr, pos, kept))
    } else {
      if (repeat !== null && isOnce) add(isTwice ? repeat : undefined, (tr, pos) => tr.setNodeAttribute(pos, 'repeat', null))
      if (kept !== when) add(missing, (tr, pos) => setWhen(tr, tr.doc.nodeAt(pos)!, pos, kept))
    }
    const checked = conditionOf(attrs.checked)
    const isChecked = usable(checked)
    if (isChecked !== checked) add(missing, (tr, pos) => tr.setNodeAttribute(pos, 'checked', isChecked ?? false))
    for (const [name, parts] of wordsOf(attrs)) {
      const problems = parts.map((part) => ('variable' in part ? problemWith(part.variable, 'text', around) : undefined))
      const problem = problems.find(Boolean)
      const usable = parts.map((part, i) => {
        if (!('variable' in part)) return part
        if (problems[i]) return { text: part.variable }
        return isFormatFor(part.variable, part.format) ? part : { variable: part.variable }
      })
      // Of all barcodes, only QR codes can hold any text. The others are empty until somebody chooses something else.
      const next = problem && name === 'content' && attrs.kind !== 'qr' ? [] : usable
      if (problem || usable.some((part, i) => part !== parts[i])) add(problem?.list, (tr, pos) => setWords(tr, pos, name, next))
    }
    node.forEach((child, offset) => visit(child, pos + 1 + offset, around))
  }
  visit(node, pos, lists)
  return strays
}

/** An image that isn't part of a line becomes a text box in the same place. */
function textFor(node: Node, text: string, when: Condition | null): Node {
  if (node.isInline) {
    const others = marks.when.removeFromSet(node.marks)
    return schema.text(text, when ? marks.when.create({ value: when }).addToSet(others) : others)
  }
  const { width, height, align, spaceAfter, placement } = node.attrs
  const attrs = { shape: 'rectangle', width, height, align, spaceAfter, placement, when }
  return shape.create({ ...attrs, border: { color: '#BFC7D1', width: 0.75 } }, paragraph.create(null, schema.text(text)))
}

/** Leaves only what is in a section, with its condition for each part. The cursor stays where it is in there. */
export function takeApart(tr: Transaction, pos: number, when: Condition | null): void {
  const node = tr.doc.nodeAt(pos)!
  if (when) node.forEach((block, offset) => tr.setNodeAttribute(pos + 1 + offset, 'when', joinConditions(when, block.attrs.when)))
  const { depth } = tr.doc.resolve(pos)
  const [$start, $end] = [pos + 1, pos + node.nodeSize - 1].map((pos) => tr.doc.resolve(pos))
  tr.lift(new NodeRange($start!, $end!, depth + 1), depth)
}

/** What would be left of a section. */
export function partsOfSection({ attrs, children }: Node): Node[] {
  return children.map((block) => {
    return block.type.create({ ...block.attrs, when: joinConditions(attrs.when, block.attrs.when) }, block.content)
  })
}

/** Puts whole blocks into a section. */
export function putTogether(tr: Transaction, start: number, end: number, repeat: string): void {
  const [$start, $end] = [tr.doc.resolve(start), tr.doc.resolve(end)]
  tr.wrap(new NodeRange($start, $end, $start.depth), [{ type: section, attrs: { repeat } }])
}

/** The lists that would have to repeat around some nodes, if only these ones do. */
export function listsMissing(nodes: readonly Node[], inputs: Input[], lists: readonly string[]): string[] {
  const missing = nodes.flatMap((node) => straysIn(node, 0, inputs, lists).map((stray) => stray.list))
  return [...new Set(missing.filter((list) => list !== undefined))]
}
