import type { Attrs } from 'prosemirror-model'
import type { Condition, Details, Format, Words, WordsPart } from '../types.js'

/** The attributes of images, barcodes, shapes and fields that are texts with inputs in them. */
const names = ['content', 'alt', 'label', 'value']

/** The texts of an object, each with the name of its attribute. */
export function wordsOf(attrs: Attrs): [name: string, parts: WordsPart[]][] {
  return names.flatMap((name): [string, WordsPart[]][] => (attrs[name] ? [[name, partsOf(attrs[name])]] : []))
}

export function partsOf(words: Words | null | undefined): WordsPart[] {
  return typeof words === 'string' ? (words ? [{ text: words }] : []) : (words ?? [])
}

/** The shortest way to write a text. If there's nothing in it, it's none. */
export function tidyWords(parts: WordsPart[]): Words | null {
  if (parts.length === 0) return null
  return parts.every((part) => 'text' in part) ? parts.map(({ text }) => text).join('') || null : parts
}

/** A text the way people write it, with inputs in braces: `https://example.com/{number}`. */
export function wordsToText(words: Words | null | undefined): string {
  return partsOf(words)
    .map((part) => ('variable' in part ? `{${part.variable}}` : part.text))
    .join('')
}

/** The beginning of a text in one line. Signs that only mean something with their own font are left out. */
export function shorten(text: string, longest: number): string {
  const all = text.replace(/\p{Co}/gu, '').replace(/\s+/g, ' ').trim()
  const letters = [...all]
  return letters.length > longest ? `${letters.slice(0, longest).join('').trimEnd()}…` : all
}

/** The opposite of `wordsToText`. Inputs keep the format that they had in the old text, and new ones get the usual one. */
export function textToWords(
  text: string,
  old: Words | null = null,
  usualFormat: (name: string) => Format | null = () => null,
): WordsPart[] {
  const known = (name: string): WordsPart => {
    const before = partsOf(old).find((part) => 'variable' in part && part.variable === name)
    if (before) return before
    const format = usualFormat(name)
    return { variable: name, ...(format && { format }) }
  }
  // Every second part is what was in braces.
  const parts = text.split(/\{([\p{L}\p{N}\p{Mn}\p{Mc}_.-]+)\}/u)
  return parts.flatMap((part, i): WordsPart[] => (i % 2 === 1 ? [known(part)] : part ? [{ text: part }] : []))
}

/** Changes the inputs in a text. Without any change, it's the same list. */
export function changeParts(parts: WordsPart[], change: (part: WordsPart & { variable: string }) => WordsPart): WordsPart[] {
  const next = parts.map((part) => ('variable' in part ? change(part) : part))
  return next.every((part, i) => part === parts[i]) ? parts : next
}

/** Changes the inputs in the texts that say what the document is. */
export function changeDetails(details: Details, change: (part: WordsPart & { variable: string }) => WordsPart): Details {
  let next = details
  for (const [name, words] of Object.entries(details)) {
    const [parts, changed] = [partsOf(words), changeParts(partsOf(words), change)]
    if (changed.some((part, i) => part !== parts[i])) next = { ...next, [name]: tidyWords(changed) ?? '' }
  }
  return next
}

/** When a box is ticked or a button is on at first, if that depends on the data. */
export function conditionOf(checked: boolean | Condition | undefined): Condition | null {
  return typeof checked === 'object' ? checked : null
}
