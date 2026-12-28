import { execFile } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { chromium, expect, test } from '@playwright/test'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { parityUrl, readJson } from './tools.js'

// What people get when they copy text from one of our PDFs. Programs also search in this text. Each line of the template
// has to come out as it was written. That is hard for Arabic, Hebrew and Hindi.

const pdf = fileURLToPath(parityUrl('out/copying-a3a-ua1.pdf'))
const lines: string[] = readJson('templates/copying.json').body.map(({ content }: { content: [{ text: string }] }) => content[0].text)
const run = async (command: string, ...args: string[]) => (await promisify(execFile)(command, args)).stdout

interface Program {
  /** Where the test runs. */
  project: string
  copy(): Promise<string>
  /** What it doesn't get right in anyone's PDFs. */
  mistakes?: string[]
}

const programs: Record<string, Program> = {
  Chrome: {
    project: 'chromium',
    async copy() {
      // The usual Chromium of these tests can't show PDFs. So this is the browser that people have, or the whole of
      // Chromium if Chrome isn't there. Its version 153 got the order of Arabic words wrong in all PDFs.
      const browser = await chromium.launch({ channel: 'chrome' }).catch(() => chromium.launch({ channel: 'chromium' }))
      const context = await browser.newContext({ permissions: ['clipboard-read'] })
      await context.route('http://localhost/', (route) => route.fulfill({ contentType: 'text/html', body: '' }))
      await context.route('http://localhost/pdf', (route) => route.fulfill({ contentType: 'application/pdf', path: pdf }))
      const [page, other] = [await context.newPage(), await context.newPage()]
      await other.goto('http://localhost/')
      const copied = async () => {
        await page.bringToFront()
        await page.mouse.click(640, 600)
        await page.keyboard.press('ControlOrMeta+a')
        await page.keyboard.press('ControlOrMeta+c')
        await other.bringToFront()
        return other.evaluate(() => navigator.clipboard.readText())
      }
      await page.goto('http://localhost/pdf')
      await expect.poll(copied).toContain(lines.at(-1))
      const text = await copied()
      await browser.close()
      return text
    },
  },
  Firefox: {
    project: 'chromium',
    async copy() {
      const { items } = await (await (await getDocument({ url: pdf, verbosity: 0 }).promise).getPage(1)).getTextContent()
      return items.map((item) => ('str' in item ? item.str + (item.hasEOL ? '\n' : '') : '')).join('')
    },
    mistakes: ['('],
  },
  // This is in the PDF programs of many Linux systems. It puts the space on the other side of a number.
  Poppler: { project: 'chromium', copy: () => run('pdftotext', '-layout', pdf, '-'), mistakes: ['(', '12345'] },
  'Safari and Preview': { project: 'safari', copy: () => run('swift', fileURLToPath(new URL('pdfkit.swift', import.meta.url)), pdf) },
}

/** Without signs that only control the direction, and with single spaces and usual letters. */
const plain = (text: string) =>
  text.replace(/[\u200b-\u200f\u202a-\u202e\u2066-\u2069\ufeff]/g, '').normalize('NFKC').trim().replace(/\s+/g, ' ')

for (const [name, { project, copy, mistakes = [] }] of Object.entries(programs)) {
  test(`${name} copies the text as it was written`, async ({}, info) => {
    test.skip(info.project.name !== project)
    const copied = (await copy()).split(/\r?\n/).map(plain).filter(Boolean)
    const wrong = lines.filter((line) => !copied.includes(plain(line)) && !mistakes.some((part) => line.includes(part)))
    expect(wrong, `This is what it copied:\n${copied.join('\n')}`).toEqual([])
  })
}
