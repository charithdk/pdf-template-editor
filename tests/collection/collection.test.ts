import { appendFileSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import type { Node } from 'prosemirror-model'
import type { EditorState } from 'prosemirror-state'
import { expect, test } from 'vitest'
import { Layout, type Box } from '../../packages/pdf-template-editor/src/editor/layout.js'
import { pdfPages } from '../../packages/pdf-template-editor/src/editor/pdf-pages.js'
import { BODY, toPlace } from '../../packages/pdf-template-editor/src/editor/places.js'
import { repair } from '../../packages/pdf-template-editor/src/editor/rules.js'
import { PdfTemplateError } from '../../packages/pdf-template-editor/src/error.js'
import { loadTemplate, type PdfTemplate } from '../../packages/pdf-template-editor/src/template.js'
import type { Original } from '../../packages/pdf-template-editor/src/types.js'
import { edited, open } from '../../packages/pdf-template-editor/test/opened.js'
import { CLOSED, LOST_LETTERS, OTHER_LOOK, OTHER_PAGES, OVERLAPPING, PASSWORDS, STRANGE_LETTERS } from './known.js'
import { differences, Shown, sideBySide } from './pictures.js'

/** How many pages of each file are looked at, and how many paragraphs on each of them are changed or clicked. */
const PAGES = 3
const EDITS = 5
const CLICKS = 20
/** How many percent of a page can look different where nothing was edited. */
const MOST = 0.02

const folder = fileURLToPath(new URL('files/', import.meta.url))
const failed = fileURLToPath(new URL('failed/', import.meta.url))
const [part, parts] = process.env.PART!.split('/').map(Number) as [number, number]
const all = (readdirSync(folder, { recursive: true }) as string[]).filter((name) => name.endsWith('.pdf')).sort()

interface Text {
  node: Node
  pos: number
}

/** The paragraphs on a page whose last line still has its letters. */
function textsOn(state: EditorState, block: number): Text[] {
  const texts: Text[] = []
  const page = pdfPages(state.doc).get(block)
  page?.node.descendants((node, offset) => {
    const { lines } = (node.attrs.original ?? {}) as Original
    if (node.isTextblock && lines?.at(-1)?.pieces?.length) texts.push({ node, pos: page.pos + 1 + offset })
    return !node.isTextblock
  })
  return texts
}

/** Where a paragraph is on a page, with one box for each part of a line. */
function boxesOf(layout: Layout, state: EditorState, page: number, { node, pos }: Text, from = 0): Box[] {
  const [start, end] = [pos + 1 + from, pos + 1 + node.content.size].map((pos) => toPlace(state.doc.resolve(pos)))
  return layout.selection(BODY, page, start!, end!)
}

const heights = (boxes: Box[]) => new Set(boxes.map(([, y]) => Math.round(y))).size

/** Adds a letter to the ends of some paragraphs, if there's enough room in their last lines. */
function addLetters(layout: Layout, given: EditorState): { state: EditorState; places: Box[][] } {
  let state = given
  const places: Box[][] = []
  for (let page = 0; page < PAGES; page++) {
    const changed: Box[] = []
    const count = textsOn(state, page).length
    for (let i = 0, done = 0; i < count && done < EDITS; i++) {
      const text = textsOn(state, page)[Math.floor((i * 7919) % count)]!
      const letter = /[\p{L}\p{N}](?=[^\p{L}\p{N}]*$)/u.exec(text.node.textContent)?.[0]
      if (!letter || text.node.lastChild?.isText !== true) continue
      const { from = 0 } = (text.node.attrs.original as Original).lines!.at(-1)!
      const [before, last] = [boxesOf(layout, state, page, text), boxesOf(layout, state, page, text, from)]
      const next = state.apply(state.tr.insertText(letter, text.pos + 1 + text.node.content.size))
      layout.update(next.doc, false, BODY)
      const longer = { pos: text.pos, node: next.doc.nodeAt(text.pos)! }
      if (heights(boxesOf(layout, next, page, longer)) === heights(before) && layout.pageCount === pdfPages(next.doc).size) {
        changed.push(...last, ...boxesOf(layout, next, page, longer, from))
        state = next
        done++
      } else {
        layout.update(state.doc, false, BODY)
      }
    }
    places.push(changed.map(([x, y, width, height]) => [x - 0.4 * height - 2, y - 0.4 * height, width + 0.8 * height + 4, 1.8 * height]))
  }
  return { state, places }
}

/** Clicks on the middle of some lines, and returns those texts where that leads somewhere else. */
function missedClicks(layout: Layout, state: EditorState): string[] {
  const missed: string[] = []
  for (let page = 0; page < PAGES; page++) {
    const texts = textsOn(state, page)
    for (let i = 0; i < Math.min(texts.length, CLICKS); i++) {
      const text = texts[Math.floor((i * 7919) % texts.length)]!
      const lines = (text.node.attrs.original as Original).lines!
      const { from = 0, to } = lines[lines.length >> 1]!
      const [box] = boxesOf(layout, state, page, text, from)
      if (!box) continue
      const { place } = layout.hit(BODY, page, box[0] + box[2] / 2, box[1] + box[3] / 2)!
      const { paragraph } = toPlace(state.doc.resolve(text.pos + 1))
      if (place.paragraph !== paragraph || place.offset < from || place.offset > to) {
        missed.push(`${page + 1}: ${text.node.textContent.slice(from, to).slice(0, 40)} -> ${place.paragraph - paragraph} ${place.offset}`)
      }
    }
  }
  return missed
}

/** Makes a paragraph on the first page several lines longer, so that everything below moves down. */
function addLines(state: EditorState): EditorState | undefined {
  const texts = textsOn(state, 0)
  const text = texts[texts.length >> 2]
  return text && state.apply(state.tr.insertText(' and a few more words'.repeat(15), text.pos + 1 + text.node.content.size))
}

/** Opens a PDF. If it's locked, it tries the passwords that are known. */
async function openPdf(file: Uint8Array): Promise<PdfTemplate> {
  try {
    return await loadTemplate(file)
  } catch (error) {
    if (!(error instanceof PdfTemplateError) || error.code !== 'password-needed') throw error
    for (const password of PASSWORDS) {
      const template = await loadTemplate(file, { password }).catch(() => undefined)
      if (template) return template
    }
    throw error
  }
}

/** The letters that are less often in the second file than in the first one. Page numbers can change. */
function lostLetters(before: Shown, after: Shown): string[] {
  const left = after.letters()
  const allowed = (letter: string) => (/\p{N}/u.test(letter) ? 2 * before.pageCount : 0)
  const lost = [...before.letters()].filter(([letter, count]) => (left.get(letter) ?? 0) < count - allowed(letter))
  return lost.map(([letter, count]) => `${letter}: ${count} -> ${left.get(letter) ?? 0}`)
}

function save(name: string, content: Uint8Array): void {
  mkdirSync(failed, { recursive: true })
  writeFileSync(failed + name, content)
}

/** How many percent of a page look different, apart from these places. Saves a picture if that's too many. */
async function compare(before: Shown, after: Shown, page: number, places: Box[], name: string): Promise<number> {
  const [width, height] = before.sizeOf(page)
  if (after.sizeOf(page).some((size, i) => Math.abs(size - [width, height][i]!) > 0.1)) return 100
  // At first with a pixel for every point. In small pictures, thin lines can look different only because of that.
  for (const scale of [1, 3].map((scale) => scale * Math.min(1, 1200 / Math.max(width, height)))) {
    const pictures = [await before.page(page, scale), await after.page(page, scale)] as const
    const found = differences(...pictures, places)
    const percent = (100 * found.length) / (pictures[0].width * pictures[0].height)
    if (percent <= MOST) return percent
    if (scale < 1.01) continue
    save(name, sideBySide(...pictures, found, places))
    return percent
  }
  return 0
}

test.each(all.filter((_, i) => i % parts === part))('%s', async (name) => {
  const file = readFileSync(folder + name)
  const report: Record<string, unknown> = { name }
  try {
    let template: PdfTemplate
    try {
      template = await openPdf(file)
    } catch (error) {
      report.error = String(error)
      expect(error).toBeInstanceOf(PdfTemplateError)
      expect((error as Error).message).toBe(CLOSED[name])
      return
    }
    expect(CLOSED).not.toHaveProperty([name])
    const { state: opened, engine } = await open(template, PAGES)
    // The editor has nothing to put right, such as tables whose rows don't have as many cells.
    expect(repair(opened)?.steps.map((step) => JSON.stringify(step).slice(0, 200))).toBeUndefined()
    const layout = new Layout(engine, opened.doc, false)
    const missed = missedClicks(layout, opened)
    report.missed = missed
    if (!OVERLAPPING.includes(name)) expect(missed).toEqual([])

    const { state, places } = addLetters(layout, opened)
    report.edits = places.map((boxes) => boxes.length)
    const making = edited(template, state).render({})
    if (STRANGE_LETTERS.includes(name)) return await expect(making).rejects.toThrow("Some letters of the template can't be printed.")
    const [before, after] = [await Shown.open(file, PASSWORDS), await Shown.open(await making)]
    report.pages = [before.pageCount, after.pageCount]
    if (!OTHER_PAGES.includes(name)) expect(after.pageCount).toBe(before.pageCount)
    const found: number[] = []
    for (let page = 0; page < Math.min(PAGES, before.pageCount, after.pageCount); page++) {
      found.push(await compare(before, after, page, places[page]!, `${name.replaceAll('/', '_')}-${page + 1}.png`))
    }
    report.differences = found
    after.close()

    const longer = addLines(opened)
    if (longer) {
      const pdf = await edited(template, longer).render({})
      const grown = await Shown.open(pdf)
      const lost = lostLetters(before, grown)
      report.lost = lost
      report.grownPages = grown.pageCount
      grown.close()
      if (lost.length > 0) save(`${name.replaceAll('/', '_')}-longer.pdf`, pdf)
      if (!LOST_LETTERS[name]) expect(lost).toEqual([])
    }
    before.close()
    if (!OTHER_LOOK[name]) expect(found.filter((percent) => percent > MOST)).toEqual([])
  } catch (error) {
    report.failure = String(error).slice(0, 300)
    throw error
  } finally {
    if (process.env.REPORT) appendFileSync(process.env.REPORT, `${JSON.stringify(report)}\n`)
  }
})
