import { expect } from '@playwright/test'
import type { Hands } from './hands.js'
import { browserCaret, caret, text } from './tools.js'

const long =
  'This paragraph is long enough to fill more than one line on the page, because it goes on and on and on, just so that it wraps at the right edge.'

/** How many elements there are. */
const count = (hands: Hands, selector: string) =>
  hands.evaluate((selector) => document.querySelectorAll(selector).length, selector)

const contentOf = (hands: Hands, selector: string) =>
  hands.evaluate((selector) => document.querySelector(selector)?.textContent, selector)

async function clickButton(hands: Hands, name: string): Promise<void> {
  const { x, y, width, height } = await hands.evaluate((name) => {
    const nameOf = (button: Element) => button.getAttribute('aria-label') ?? button.textContent!.trim()
    const button = [...document.querySelectorAll('button')].find((button) => nameOf(button) === name)
    if (!button) throw new Error(`There is no button "${name}".`)
    return button.getBoundingClientRect().toJSON() as DOMRect
  }, name)
  await hands.click(x + width / 2, y + height / 2)
}

/** The text of the document in front of the browser's own cursor. */
const textBefore = (hands: Hands) =>
  hands.evaluate(() => {
    const range = getSelection()!.getRangeAt(0).cloneRange()
    range.setStart(document.querySelector('.ProseMirror [data-body]')!, 0)
    return range.toString()
  })

/** What has to work wherever somebody types. Each check starts with an empty page and the cursor in it. */
export const checks: Record<string, (hands: Hands) => Promise<void>> = {
  async 'types where the cursor is'(hands) {
    await hands.type('Dear Zoë, ')
    const middle = await caret(hands)
    await hands.type('thank you.')
    await hands.click(middle.x, middle.y + middle.height / 2)
    expect(await caret(hands)).toEqual(middle)
    await hands.type('and Max, ')
    expect(await text(hands)).toEqual(['Dear Zoë, and Max, thank you.'])
    for (const key of ['ArrowLeft', 'ArrowLeft', 'Backspace', 'Delete']) await hands.press(key)
    expect(await text(hands)).toEqual(['Dear Zoë, and Ma thank you.'])
  },

  async 'keeps the browser’s own cursor under the drawn one'(hands) {
    await hands.type(long)
    for (const key of ['', 'Home', 'ArrowRight', 'ArrowUp', 'End']) {
      if (key) await hands.press(key)
      const [drawn, own] = [await caret(hands), await browserCaret(hands)]
      expect(Math.abs(drawn.x - own.x), key).toBeLessThan(2)
      expect(Math.abs(drawn.y - own.y), key).toBeLessThan(2)
    }
  },

  async 'follows the lines on the page'(hands) {
    await hands.type(long)
    const last = await caret(hands)
    await hands.press('Home')
    const start = await caret(hands)
    expect(start.y).toBe(last.y)
    expect(start.x).toBeLessThan(last.x)
    await hands.press('ArrowUp')
    const above = await caret(hands)
    expect(above.x).toBe(start.x)
    expect(above.y).toBeLessThan(start.y - 10)
    await hands.press('End')
    expect((await caret(hands)).y).toBe(above.y)
    await hands.type('!')
    await hands.press('Mod+End')
    await hands.type('?')
    const [paragraph] = await text(hands)
    expect(paragraph).toMatch(/\w!\w|\w !\w|\w! \w/)
    expect(paragraph).toMatch(/edge\.\?$/)
  },

  async 'types and deletes at both ends of a line'(hands) {
    await hands.type(long)
    // The last line starts in front of a word. The space before it is on the line above.
    await hands.press('Home')
    const above = await textBefore(hands)
    expect(above).toMatch(/\w $/)
    const below = long.slice(above.length)
    const check = async (expected: string) => {
      expect(await text(hands)).toEqual([expected])
      await hands.press('Mod+z')
      expect(await text(hands)).toEqual([long])
    }
    const toStart = async () => {
      for (const key of ['Mod+End', 'Home']) await hands.press(key)
    }
    const toEnd = async () => {
      for (const key of ['Mod+End', 'ArrowUp', 'End']) await hands.press(key)
      expect(await textBefore(hands)).toBe(above)
    }
    const wait = () => new Promise((resolve) => setTimeout(resolve, 600))
    for (const go of [toStart, toEnd]) {
      await go()
      await hands.press('Backspace')
      await check(above.slice(0, -1) + below)
      await go()
      await hands.press('Delete')
      await check(above + below.slice(1))
      await go()
      // Otherwise it's taken back together with what was deleted.
      await wait()
      await hands.type('é')
      await check(`${above}é${below}`)
    }
  },

  async 'splits and joins paragraphs, and takes things back'(hands) {
    await hands.type('OneTwo')
    for (const _ of 'Two') await hands.press('ArrowLeft')
    await hands.press('Enter')
    expect(await text(hands)).toEqual(['One', 'Two'])
    // Changes in quick succession are taken back together.
    await new Promise((resolve) => setTimeout(resolve, 600))
    await hands.press('Backspace')
    expect(await text(hands)).toEqual(['OneTwo'])
    await hands.press('Mod+z')
    expect(await text(hands)).toEqual(['One', 'Two'])
    await hands.press('Mod+Shift+z')
    expect(await text(hands)).toEqual(['OneTwo'])
  },

  async 'moves by words and by paragraphs'(hands) {
    const isMac = await hands.evaluate(() => navigator.platform.startsWith('Mac'))
    const by = isMac ? 'Alt' : 'Control'
    const all = ['One day', 'two nights', 'three meals']
    await hands.type(all[0]!)
    for (const words of all.slice(1)) {
      await hands.press('Enter')
      await hands.type(words)
    }
    /** What is in front of the cursor after a key. */
    const after = async (key: string) => {
      await hands.press(`${by}+${key}`)
      return textBefore(hands)
    }
    expect(await after('ArrowLeft')).toBe('One daytwo nightsthree ')
    // First to the start of the paragraph, then to the one before.
    expect(await after('ArrowUp')).toBe('One daytwo nights')
    expect(await after('ArrowUp')).toBe('One day')
    expect(await after('ArrowDown')).toBe('One daytwo nights')
    expect(await after('ArrowDown')).toBe('One daytwo nightsthree meals')
    await hands.press(`${by}+ArrowUp`)
    await hands.press(`Shift+${by}+ArrowUp`)
    await hands.type('No ')
    expect(await text(hands)).toEqual(['One day', 'No three meals'])
  },

  async 'selects with the mouse and with keys'(hands) {
    await hands.type('First line')
    const { x, y, height } = await caret(hands)
    const middle = y + height / 2
    await hands.press('Enter')
    await hands.type('Second line')
    await hands.drag([
      [x, middle],
      [x - 10, y + height],
      [x - 150, middle],
    ])
    await expect.poll(() => count(hands, '.pte-selection')).toBeGreaterThan(0)
    await hands.press('Mod+b')
    expect(await contentOf(hands, '.ProseMirror strong')).toBe('First line')
    await expect.poll(() => count(hands, '[aria-label=Bold][aria-pressed=true]')).toBe(1)

    await hands.click(x - 10, middle, 2)
    await hands.type('row')
    expect(await text(hands)).toEqual(['First row', 'Second line'])

    // Beside the page, a click does the same as at its edge.
    const edge = await hands.evaluate(() => document.querySelector('.pte-page')!.getBoundingClientRect().x)
    await hands.click(edge - 10, middle)
    await hands.type('My ')
    expect(await text(hands)).toEqual(['My First row', 'Second line'])

    await hands.press('Mod+a')
    await hands.type('New')
    expect(await text(hands)).toEqual(['New'])
  },

  async 'takes letters of all kinds'(hands) {
    await hands.type('Zoë Ångström – Привет, Ελλάδα')
    expect(await text(hands)).toEqual(['Zoë Ångström – Привет, Ελλάδα'])
    await hands.press('Shift+Enter')
    await hands.type('next line')
    expect(await text(hands)).toEqual(['Zoë Ångström – Привет, Ελλάδα\nnext line'])
    await hands.press('Enter')
    await hands.type('👍')
    expect((await text(hands))[1]).toBe('👍')
    await hands.press('Mod+a')
    await hands.type('🎉')
    expect(await text(hands)).toEqual(['🎉'])
  },

  async 'cuts, copies and pastes'(hands) {
    await hands.type('One')
    await hands.press('Enter')
    await hands.type('Two')
    await hands.press('Mod+a')
    await hands.press('Mod+c')
    await hands.press('ArrowRight')
    await hands.press('Mod+v')
    await expect.poll(() => text(hands)).toEqual(['One', 'TwoOne', 'Two'])
    await hands.press('Mod+a')
    await hands.press('Mod+x')
    await expect.poll(() => text(hands)).toEqual([''])
    await hands.press('Mod+v')
    await expect.poll(() => text(hands)).toEqual(['One', 'TwoOne', 'Two'])
  },

  async 'writes in tables'(hands) {
    await clickButton(hands, 'Insert a table')
    await clickButton(hands, '2 rows, 3 columns')
    await hands.type('A')
    await hands.press('Tab')
    await hands.type('B')
    await hands.press('Shift+Tab')
    await hands.type('C')
    await hands.press('ArrowDown')
    await hands.type('D')
    expect((await text(hands))[0]).toEqual([
      ['C', 'B', ''],
      ['D', '', ''],
    ])
  },

  async 'starts lists as in Word'(hands) {
    await hands.type('* one')
    await hands.press('Enter')
    await hands.type('two')
    await hands.press('Enter')
    await hands.press('Enter')
    await hands.type('1. three')
    expect(await text(hands)).toEqual(['one', 'two', 'three'])
    await expect.poll(() => count(hands, '[aria-label="Numbered list"][aria-pressed=true]')).toBe(1)
    // Taking it back leaves what was typed.
    for (const _ of 'three') await hands.press('Backspace')
    await hands.press('Backspace')
    await expect.poll(() => count(hands, '[aria-label="Numbered list"][aria-pressed=true]')).toBe(0)
  },

  async 'starts a new page when one is full'(hands) {
    await hands.type('Top')
    for (let i = 0; i < 39; i++) await hands.press('Enter')
    await expect.poll(() => count(hands, '.pte-page')).toBe(2)
    await hands.type('Second page')
    expect(await text(hands)).toHaveLength(40)
    const { y, height } = await caret(hands)
    const second = await hands.evaluate(() => document.querySelector('[data-page="2"]')!.getBoundingClientRect().toJSON() as DOMRect)
    expect(y).toBeGreaterThan(second.y)
    expect(y + height).toBeLessThan(second.y + second.height)
    await hands.press('Mod+Home')
    await hands.type('!')
    expect((await text(hands))[0]).toBe('!Top')
    await hands.press('Backspace')
    await hands.press('Mod+Enter')
    expect((await text(hands)).slice(0, 3)).toEqual(['', '(page break)', 'Top'])
  },

  async 'goes on in the text when a small window closes'(hands) {
    await hands.type('a')
    await clickButton(hands, 'Insert a QR code or barcode')
    // The first in the menu is the QR code, which asks for its content.
    await hands.press('Enter')
    await hands.type('code')
    await hands.press('Enter')
    await hands.press('Escape')
    await hands.type('b')
    expect(await text(hands)).toEqual(['acodeb'])
    await clickButton(hands, 'Spacing and indents')
    const { x, y } = await hands.evaluate(() => {
      return document.querySelector(':popover-open')!.getBoundingClientRect().toJSON() as DOMRect
    })
    // Then nothing has the focus. In Safari, that's also so after a click on a button.
    await hands.click(x + 4, y + 4)
    await hands.press('Escape')
    await hands.type('c')
    expect(await text(hands)).toEqual(['acodebc'])
  },

  async 'writes headers and footers with page numbers'(hands) {
    await hands.type('Text')
    await hands.press('ArrowLeft')
    await clickButton(hands, 'Header')
    await hands.type('Page ')
    await clickButton(hands, 'Page number')
    await hands.type(' of ')
    await clickButton(hands, 'Number of pages')
    expect(await contentOf(hands, '.ProseMirror header')).toMatch(/^Page \d of \d$/)
    expect(await count(hands, '.ProseMirror header [data-field]')).toBe(2)
    await clickButton(hands, 'Footer')
    await hands.type('End')
    expect(await contentOf(hands, '.ProseMirror footer')).toBe('End')
    // Back to where the cursor was in the text.
    await hands.press('Escape')
    await hands.type('s')
    expect(await text(hands)).toEqual(['Texst'])
    // The browser's own "Select all" would take the headers too.
    await hands.evaluate(() => document.execCommand('selectAll'))
    await hands.type('New')
    expect(await text(hands)).toEqual(['New'])
    expect(await contentOf(hands, '.ProseMirror header')).toMatch(/^Page \d of \d$/)
  },
}
