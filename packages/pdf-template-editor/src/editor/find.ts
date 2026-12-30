import type { Node } from 'prosemirror-model'
import type { Command } from 'prosemirror-state'
import { storyOf, type Story } from './places.js'
import { plainText } from './select.js'

export interface Query {
  text: string
  matchCase: boolean
  /** Whether the text only counts if no letters are directly before or after it. */
  wholeWords: boolean
}

/** Where the text was found in the document. */
export interface Match {
  from: number
  to: number
}

/** Spaces and quotation marks count as the same, however they are written. */
const alike = ["'‘’‚‛", '"“”„‟', ' \u00a0\u202f', '-\u2010\u2011']

function pattern({ text, matchCase, wholeWords }: Query): RegExp {
  const letters = [...text].map((letter) => {
    const others = alike.find((group) => group.includes(letter))
    if (others) return `[${others.replace('-', '\\-')}]`
    return letter.replace(/[\\^$.*+?()[\]{}|/]/, '\\$&')
  })
  const letter = '[\\p{L}\\p{N}\\p{M}_]'
  const source = wholeWords ? `(?<!${letter})${letters.join('')}(?!${letter})` : letters.join('')
  return new RegExp(source, matchCase ? 'gu' : 'giu')
}

/** Finds a text everywhere in a document, also in headers, footers, tables and text boxes. */
export class Search {
  readonly query: Query
  readonly #pattern: RegExp
  /** What was found in each paragraph, counted from its start. Nodes never change. */
  readonly #known = new WeakMap<Node, Match[]>()

  constructor(query: Query) {
    this.query = query
    this.#pattern = pattern(query)
  }

  find(doc: Node, isWanted: (story: Story) => boolean = () => true): Match[] {
    const matches: Match[] = []
    if (!this.query.text) return matches
    doc.forEach((content, before) => {
      if (content.childCount === 0 || !isWanted(storyOf(content))) return
      content.descendants((node, pos) => {
        if (!node.isTextblock) return true
        const start = before + pos + 2
        for (const { from, to } of this.#findIn(node)) matches.push({ from: start + from, to: start + to })
        return false
      })
    })
    return matches
  }

  #findIn(paragraph: Node): Match[] {
    let matches = this.#known.get(paragraph)
    if (!matches) {
      const found = plainText(paragraph).matchAll(this.#pattern)
      matches = [...found].map(({ index, 0: text }) => ({ from: index, to: index + text.length }))
      this.#known.set(paragraph, matches)
    }
    return matches
  }
}

/** Puts another text in the place of what was found. It looks like the first letter that it replaces. */
export function replaceMatches(matches: Match[], text: string): Command {
  return (state, dispatch) => {
    const { tr } = state
    // From the end, so that the other places stay the same.
    for (const { from, to } of [...matches].reverse()) tr.insertText(text, from, to)
    dispatch?.(tr)
    return matches.length > 0
  }
}
