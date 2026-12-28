import { readFileSync } from 'node:fs'
import { expect } from '@playwright/test'
import { createTemplate } from 'pdf-template-editor/generate'
import type { Hands } from './hands.js'
import { parityUrl, readJson } from './tools.js'

declare global {
  interface Window {
    /** How long each key press took. */
    keyTimes: number[]
  }
}

const wait = (time: number) => new Promise((resolve) => setTimeout(resolve, time))

const file = (path: string) => new Uint8Array(readFileSync(parityUrl(path)))
const repeat = <T>(count: number, blocks: T[]): T[] => Array.from({ length: count }, () => blocks).flat()

/** A hundred pages with everything that a document can have: lists, tables, images, shapes, links, a header with fields. */
async function longTemplate(): Promise<Uint8Array> {
  const { body, ...rest } = readJson('templates/features.json')
  const template = await createTemplate(
    { ...rest, body: repeat(34, body) },
    {
      fonts: [file('fonts/Tajawal-Regular.ttf')],
      images: { 'images/logo.png': file('images/logo.png'), 'images/hills.jpg': file('images/hills.jpg') },
    },
  )
  return template.toFile()
}

/** A hundred pages of an existing PDF, with all of them taken apart. That's more than people change by hand. */
async function longPdf(): Promise<Uint8Array> {
  const folder = 'templates/statement-from-pdf'
  const { body, ...rest } = readJson(`${folder}/template.json`)
  const { source } = body[0]
  const template = await createTemplate({ ...rest, body: repeat(50, body) }, { pdfs: { [source]: file(`${folder}/${source}`) } })
  return template.toFile()
}

async function open(hands: Hands, template: Uint8Array): Promise<void> {
  const content = Buffer.from(template).toString('base64')
  await hands.evaluate((content) => {
    const bytes = Uint8Array.from(atob(content), (letter) => letter.charCodeAt(0))
    const transfer = new DataTransfer()
    transfer.items.add(new File([bytes], 'long.pdftemplate'))
    const field = document.querySelector<HTMLInputElement>('.actions input[type=file]')!
    field.files = transfer.files
    field.dispatchEvent(new Event('change', { bubbles: true }))
  }, content)
  const pages = () => hands.evaluate(() => Number(/of (\d+)/.exec(document.querySelector('.pte-page-number')?.textContent ?? '')?.[1]))
  await expect.poll(pages, { timeout: 20_000 }).toBeGreaterThanOrEqual(100)
}

/** Measures from each key press until the browser has drawn the next picture. */
async function timesOf(hands: Hands, act: () => Promise<void>): Promise<number[]> {
  await hands.evaluate(() => {
    if (!window.keyTimes) {
      const { port1, port2 } = new MessageChannel()
      port1.onmessage = ({ data }) => window.keyTimes.push(performance.now() - data)
      // Safari's own driver counts the time of a key press from another start.
      const measure = ({ timeStamp }: Event) => {
        const now = performance.now()
        const start = timeStamp <= now ? timeStamp : now
        requestAnimationFrame(() => port2.postMessage(start))
      }
      document.addEventListener('keydown', measure, true)
    }
    window.keyTimes = []
  })
  await act()
  await wait(300)
  return (await hands.evaluate(() => window.keyTimes)).sort((one, other) => one - other)
}

/** Checks that nobody has to wait for letters while typing in a long document. */
async function checkSpeed(hands: Hands, template: Uint8Array): Promise<void> {
  await open(hands, template)
  const pause = 60
  const clickOnPage = async () => {
    const { x, y, width } = await hands.evaluate(() => document.querySelector('.pte-scroller')!.getBoundingClientRect().toJSON() as DOMRect)
    await hands.click(x + width / 2, y + 400)
  }
  const typing = () => hands.type('Nobody has to wait for a letter. ', pause)
  const newLines = async () => {
    for (let i = 0; i < 16; i++) {
      await hands.press(i % 2 ? 'Backspace' : 'Enter')
      await wait(pause)
    }
  }
  const results: [what: string, times: number[]][] = []
  await clickOnPage()
  results.push(['typing on the first page', await timesOf(hands, typing)])
  results.push(['new lines on the first page', await timesOf(hands, newLines)])
  await hands.evaluate(() => {
    const scroller = document.querySelector('.pte-scroller')!
    scroller.scrollTop = scroller.scrollHeight / 2
  })
  await clickOnPage()
  // Without graphics hardware, WebKit takes a moment to draw pages that it hasn't shown before.
  await wait(1000)
  results.push(['typing in the middle', await timesOf(hands, typing)])
  await hands.press('Mod+End')
  await wait(1000)
  results.push(['typing on the last page', await timesOf(hands, typing)])

  const at = (times: number[], share: number) => times[Math.floor(times.length * share)]!
  for (const [what, times] of results) {
    const [middle, most] = [at(times, 0.5), at(times, 0.9)]
    console.log(`${what}: ${middle.toFixed(0)} ms, 9 of 10 keys within ${most.toFixed(0)} ms, all within ${times.at(-1)!.toFixed(0)} ms`)
  }
  for (const [what, times] of results) {
    expect(times.length, what).toBeGreaterThan(10)
    expect(at(times, 0.9), `${what}, in milliseconds`).toBeLessThan(50)
  }
}

export const speedChecks: Record<string, (hands: Hands) => Promise<void>> = {
  'types without a delay in a document with 100 pages': async (hands) => checkSpeed(hands, await longTemplate()),
  'types without a delay on 100 pages of a PDF': async (hands) => checkSpeed(hands, await longPdf()),
}
