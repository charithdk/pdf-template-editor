import type { Node } from 'prosemirror-model'
import type { Command, Transaction } from 'prosemirror-state'
import type { Finding, Standard } from '../types.js'
import { barcodeKinds } from './barcodes.js'
import { descriptionsOf } from './descriptions.js'
import type { Editor } from './editor.js'
import { isNumbered } from './fields.js'
import type { Files } from './files.js'
import { spanOf, type Span } from './paths.js'
import { templateFrom } from './pdf-pages.js'
import { fieldsOf, type NodeAt } from './places.js'
import { isBarcode, isField, nodes } from './schema.js'
import { settingsOf } from './select.js'
import { shorten, wordsToText } from './words.js'

/** What a problem is about, for people who read a list of them. */
export interface Subject {
  /** The text in that place, or what it's called. */
  text: string
  /** The name of an image that says more than its name. */
  image?: string
}

/** Something that stands in the way of a good PDF. */
export interface FoundProblem extends Omit<Finding, 'path' | 'alsoAt'> {
  /** Stays the same as long as the problem does, also if it moves because of something else. */
  id: number
  subject: Subject | undefined
  /** In how many places of the document it is. Something like the title has none. */
  places: number
}

export interface CheckResult {
  /** The standards that PDFs from the template can follow. */
  standards: Standard[]
  /** The worst is first. */
  problems: FoundProblem[]
  /** Whether nobody knows anything about this document, because the check itself went wrong. */
  hasFailed: boolean
}

/** A problem and all of its places. */
type Located = Omit<Finding, 'path' | 'alsoAt'> & { spans: Span[] }

/** A problem that only the editor knows about: a radio button that nobody has given a text yet. */
export const NAMELESS = 'missing-answer'

/** How long people have to stop editing before the document is checked again, in milliseconds. */
const PAUSE = 700

/** So that no two problems have the same one, also not in another document. */
let lastId = 0

/** What the checks need from an editor. */
export interface Checked extends Pick<Editor, 'state' | 'isBusy' | 'run' | 'show' | 'restart'> {
  readonly files: Pick<Files, 'review' | 'pdfs' | 'hasFailed'>
}

/**
 * Looks for everything that stands in the way of a good PDF, as long as somebody wants to know it. The places of what was
 * found move along with the text, but everything is only looked at again when nobody types.
 */
export class Checks {
  readonly #editor: Checked
  readonly #listeners = new Set<() => void>()
  #result: CheckResult | undefined
  /** Where the problems are, by their numbers. */
  #spans = new Map<number, Span[]>()
  /** The document that the result is about. */
  #checked: Node | undefined
  #timer: ReturnType<typeof setTimeout> | undefined
  /** How long it took the last time. */
  #duration = 0

  constructor(editor: Checked) {
    this.#editor = editor
  }

  // For React's `useSyncExternalStore`. Nothing is checked before the first one listens.

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener)
    if (this.#listeners.size === 1) this.#schedule(0)
    return () => {
      this.#listeners.delete(listener)
      if (this.#listeners.size === 0) clearTimeout(this.#timer)
    }
  }

  readonly getSnapshot = (): CheckResult | undefined => this.#result

  /** Nobody can listen any more. */
  stop(): void {
    this.#listeners.clear()
    clearTimeout(this.#timer)
  }

  /** Goes along with an edit. */
  follow(transactions: readonly Transaction[]): void {
    const edits = transactions.filter(({ docChanged }) => docChanged)
    if (edits.length === 0) return
    if (this.#listeners.size === 0) {
      this.#result = this.#checked = undefined
      this.#spans.clear()
      return
    }
    for (const { mapping } of edits) {
      for (const [id, spans] of this.#spans) {
        const next = spans.map(({ from, to }) => ({ from: mapping.map(from), to: mapping.map(to, -1) }))
        this.#spans.set(id, next.filter(({ from, to }) => from < to))
      }
    }
    this.#schedule(Math.max(PAUSE, 4 * this.#duration))
  }

  /** All places that a problem is about. */
  spansOf(id: number): readonly Span[] {
    return this.#spans.get(id) ?? []
  }

  /** One of the places that a problem is about. For text, it's only the first part that looks the same. */
  placeOf(id: number, index: number = 0): NodeAt | undefined {
    const span = this.#spanAt(id, index)
    return span && { node: this.#editor.state.doc.nodeAt(span.from)!, pos: span.from }
  }

  /** Selects one of the places that a problem is about. */
  show(id: number, index: number = 0): void {
    const span = this.#spanAt(id, index)
    if (span) this.#editor.show(span)
  }

  /** Runs a command that should solve a problem, and looks at once whether it did. */
  repair(command: Command): void {
    this.#editor.run(command)
    if (this.#editor.state.doc !== this.#checked) this.#schedule(0)
  }

  #spanAt(id: number, index: number): Span | undefined {
    const spans = this.spansOf(id)
    return spans[index % spans.length]
  }

  #schedule(pause: number): void {
    clearTimeout(this.#timer)
    this.#timer = setTimeout(() => this.#run(), pause)
  }

  #run(): void {
    const { state, files, isBusy } = this.#editor
    const { doc } = state
    if (doc === this.#checked) return
    // Fonts and pages that are still on their way would be missing.
    if (isBusy) return this.#schedule(PAUSE)
    const start = performance.now()
    try {
      const { standards, findings } = files.review(templateFrom(doc, files.pdfs))
      const found = findings.map(({ path, alsoAt = [], ...finding }): Located => {
        return { ...finding, spans: [path, ...alsoAt].flatMap((path) => spanOf(doc, path) ?? []) }
      })
      this.#take(doc, standards, [...found, ...namelessAnswers(doc)])
    } catch (error) {
      console.error(error)
      this.#spans.clear()
      this.#result = { standards: [], problems: [], hasFailed: true }
      if (files.hasFailed) void this.#editor.restart()
    }
    this.#checked = doc
    this.#duration = performance.now() - start
    for (const listener of this.#listeners) listener()
  }

  #take(doc: Node, standards: Standard[], found: Located[]): void {
    // It's the same problem as before if it's still in one of its places.
    const keysOf = (code: string, spans: readonly Span[]) => {
      return spans.length > 0 ? spans.map(({ from }) => `${code} ${from}`) : [code]
    }
    const known = new Map<string, number>()
    for (const { id, code } of this.#result?.problems ?? []) {
      for (const key of keysOf(code, this.spansOf(id))) known.set(key, id)
    }
    const all = new Map<number, Span[]>()
    const problems = found.map(({ spans, ...finding }): FoundProblem => {
      const ids = keysOf(finding.code, spans).map((key) => known.get(key))
      const id = ids.find((id) => id !== undefined && !all.has(id)) ?? ++lastId
      all.set(id, spans)
      return { ...finding, id, subject: subjectOf(doc, finding, spans[0]), places: spans.length }
    })
    this.#spans = all
    this.#result = { standards, problems, hasFailed: false }
  }
}

/** Radio buttons that only have a number. Nobody knows what that stands for, neither people nor programs. */
function namelessAnswers(doc: Node): Located[] {
  const descriptions = descriptionsOf(doc)
  return fieldsOf(doc).flatMap(({ pos, node: { attrs, nodeSize } }): Located[] => {
    const option: string | null = attrs.option ?? descriptions.get(pos)!.option
    if (option === null || !isNumbered(option)) return []
    const message = `Nothing says what the button stands for. Screen readers and programs only get "${option}"`
    return [{ code: NAMELESS, message, level: 'warning', standards: [], spans: [{ from: pos, to: pos + nodeSize }] }]
  })
}

/** Longer texts are cut off. */
const LONGEST = 60

function subjectOf(doc: Node, { style }: Pick<Finding, 'style'>, span: Span | undefined): Subject | undefined {
  const styleName = style && settingsOf({ doc }).styles[style]?.name
  if (styleName) return { text: `Style “${styleName}”` }
  if (!span) return undefined
  const { type, attrs, isTextblock } = doc.nodeAt(span.from)!
  if (type === nodes.figure || type === nodes.image) {
    return attrs.variable ? { text: attrs.variable } : { text: 'Image', image: attrs.source }
  }
  if (isBarcode(type)) {
    const { name } = barcodeKinds[attrs.kind as keyof typeof barcodeKinds]
    return { text: [name, shorten(wordsToText(attrs.content), LONGEST)].filter(Boolean).join(': ') }
  }
  if (isField(type)) return { text: attrs.name }
  const leaf = (node: Node) => (node.type === nodes.variable ? `{${node.attrs.name}}` : ' ')
  const [from, to] = isTextblock ? [span.from + 1, span.to - 1] : [span.from, span.to]
  const texts = doc.textBetween(from, to, '\n', leaf).split('\n').filter((text) => text.trim())
  const text = shorten(texts.join(', '), LONGEST)
  return text ? { text: `“${text}”` } : undefined
}
