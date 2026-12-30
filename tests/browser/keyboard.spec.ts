import { readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { expect, test, type Page } from '@playwright/test'
import { loadTemplate } from 'pdf-template-editor/generate'
import { printAsShown } from './looks.js'
import { button, focusDocument, openEmptyPage, openTab, openTemplate, parityUrl, readPdf, sheet, text, titleField } from './tools.js'

// Everything has to work for people who have no mouse, and for those who hear from a screen reader what others see.

/** What a screen reader was told last, besides the text itself. */
const said = (page: Page) => page.locator('.pte-scroller [role=log] > *').last()

/** What the element with the focus is called. */
const focused = (page: Page): Promise<string> =>
  page.evaluate(() => {
    const element = document.activeElement as HTMLInputElement
    return (element.getAttribute('aria-label') ?? element.labels?.[0]?.textContent ?? element.textContent)!.trim()
  })

/** What a key or a click changes is only there with the next picture. */
const nextPicture = (page: Page) =>
  page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))))

/** Presses keys one after the other, and says where the focus is after each of them. */
async function follow(page: Page, ...keys: string[]): Promise<string[]> {
  const names: string[] = []
  for (const key of keys) {
    await page.keyboard.press(key)
    await nextPicture(page)
    names.push(await focused(page))
  }
  return names
}

/** Presses a key until something with this name has the focus. */
async function reach(page: Page, key: string, name: string): Promise<void> {
  const passed: string[] = []
  while (passed.length < 40) {
    await page.keyboard.press(key)
    passed.push(await focused(page))
    if (passed.at(-1) === name) return
  }
  throw new Error(`${key} doesn't lead to "${name}", only to: ${passed.join(', ')}`)
}

test('makes a whole template without a mouse', async ({ page }) => {
  const { keyboard } = page
  const press = async (...keys: string[]) => {
    for (const key of keys) await keyboard.press(key)
  }
  await page.goto('/')
  await expect(sheet(page, 1)).toBeVisible()
  await reach(page, 'Tab', 'Blank page')
  await press('Enter')
  await expect.poll(() => text(page)).toEqual([''])
  await reach(page, 'Tab', 'Document')

  await keyboard.type('Tour of the lighthouse')
  await press('ControlOrMeta+Alt+1')
  await expect(said(page)).toHaveText('Heading 1.')
  await press('Enter')
  // A word becomes an input, in the panel.
  await keyboard.type('Dear Ada')
  await press('Shift+ArrowLeft', 'Shift+ArrowLeft', 'Shift+ArrowLeft', 'ControlOrMeta+F6', 'ControlOrMeta+F6')
  expect(await focused(page)).toBe('Inputs')
  await reach(page, 'Tab', 'Make the selected text an input')
  await press('Enter')
  await expect.poll(() => focused(page)).toBe('Name')
  await keyboard.type('guest')
  await press('Enter', 'Escape')
  await keyboard.type(', this is when we meet:')
  await press('Enter')

  await press('Alt+F10', 'Alt+F10')
  expect(await focused(page)).toBe('Header')
  await reach(page, 'ArrowRight', 'Insert a table')
  await press('Enter', 'ArrowRight', 'ArrowDown', 'Enter')
  for (const cell of ['Day', 'Time', 'Friday', '10:30']) {
    await keyboard.type(cell)
    await press('Tab')
  }
  await expect(said(page)).toHaveText('The table has 3 rows and 2 columns. Row 3, column 1: empty.')
  await keyboard.type('Saturday')
  await press('Tab')
  await expect(said(page)).toHaveText('Column 2: empty.')
  await keyboard.type('11:00')
  await press('Alt+F10')
  await reach(page, 'ArrowRight', 'Heading row')
  await press('Enter')

  await press('ControlOrMeta+End', 'Alt+F10', 'Alt+F10')
  const chooser = page.waitForEvent('filechooser')
  await reach(page, 'ArrowRight', 'Insert an image')
  await press('Enter')
  await (await chooser).setFiles(fileURLToPath(parityUrl('images/hills.jpg')))
  await expect(said(page)).toHaveText('Image selected, it has no description.')
  await press('Alt+F10')
  await reach(page, 'ArrowRight', 'Description')
  await press('Enter')
  await keyboard.type('Green hills by the sea')
  await press('Enter', 'Escape', 'ControlOrMeta+End')

  await press('Alt+F10', 'Alt+F10')
  await reach(page, 'ArrowRight', 'Insert a form field')
  await press('ArrowDown', 'c', 'Enter')
  await expect(said(page)).toHaveText(/Check box selected/)
  await press('Escape', 'Escape')
  await keyboard.type(' I’m coming')

  await press('Alt+F10', 'Alt+F10')
  await reach(page, 'ArrowLeft', 'Footer')
  await press('Enter')
  await expect(said(page)).toHaveText('Footer.')
  await keyboard.type('Page ')
  await press('Alt+F10')
  expect(await focused(page)).toBe('Page number')
  await press('Enter', 'Escape')
  await expect(said(page)).toHaveText('Text of page 1.')

  // What a screen reader finds in the text now.
  await expect(page.locator('.pte-input')).toMatchAriaSnapshot(`
    - textbox "Document":
      - heading "Tour of the lighthouse" [level=1]
      - paragraph: "Dear {guest}, this is when we meet:"
      - table:
        - rowgroup:
          - row "Day Time"
          - row "Friday 10:30"
          - row "Saturday 11:00"
      - paragraph:
        - img "Green hills by the sea"
        - img "Check box"
        - text: I’m coming
      - group "Footer":
        - paragraph:
          - text: Page
          - img "Page number"
  `)
  await press('Alt+F10')
  await reach(page, 'Shift+Tab', 'Save file')
  const [file] = await Promise.all([page.waitForEvent('download'), press('Enter')])
  const { document } = await loadTemplate(readFileSync(await file.path()))
  expect(document.body).toMatchObject([
    { style: 'heading1' },
    { content: [{}, { variable: 'guest' }, {}] },
    { type: 'table', headerRows: 1 },
    { content: [{ image: { alt: 'Green hills by the sea' } }, { formField: { kind: 'checkbox', label: 'I’m coming' } }, {}] },
  ])
  expect(document.sample).toEqual({ guest: 'Ada' })
})

/** Collects everything that a screen reader is told from now on. */
async function listen(page: Page): Promise<() => Promise<string[]>> {
  const said = await page.locator('.pte-scroller [role=log]').evaluateHandle((log) => {
    const said: string[] = []
    const collect = (changes: MutationRecord[]) =>
      changes.forEach(({ addedNodes }) => addedNodes.forEach(({ textContent }) => said.push(textContent!)))
    new MutationObserver(collect).observe(log, { childList: true })
    return said
  })
  return () => said.jsonValue()
}

/** Presses keys, and checks what is said after each of them. With an empty text, nothing is. */
async function hear(page: Page, steps: [key: string, words: string][]): Promise<void> {
  const heard = await listen(page)
  const expected: string[] = []
  for (const [key, words] of steps) {
    await page.keyboard.press(key)
    if (words) expected.push(words)
    await expect.poll(heard, `after ${key}`).toEqual(expected)
  }
}

test('says what a command has changed', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.type('Tour')
  await hear(page, [
    ['ControlOrMeta+b', 'Bold on.'],
    ['ControlOrMeta+b', 'Bold off.'],
    ['ControlOrMeta+e', 'Centered.'],
    ['ControlOrMeta+Alt+1', 'Heading 1.'],
    ['ControlOrMeta+Shift+8', 'Bulleted list.'],
    ['Tab', 'Level 2.'],
    // Each of them can be taken back on its own.
    ['ControlOrMeta+z', 'Undone. Level 1.'],
    ['ControlOrMeta+z', 'Undone. No list.'],
    ['ControlOrMeta+z', 'Undone. Normal.'],
    ['ControlOrMeta+z', 'Undone. Aligned at the start.'],
    ['ControlOrMeta+y', 'Redone. Centered.'],
    ['ControlOrMeta+Enter', 'Page 2.'],
    ['ControlOrMeta+Home', 'Page 1.'],
    ['ControlOrMeta+a', 'Page 2.'],
    ['ControlOrMeta+Shift+x', 'Strikethrough on.'],
    ['ControlOrMeta+Shift+.', '12 points.'],
  ])
})

test('goes from object to object, and says where they are', async ({ page }) => {
  await openTemplate(page, 'letter')
  await sheet(page, 1).click({ position: { x: 150, y: 350 } })
  await hear(page, [
    ['ControlOrMeta+Alt+5', 'Image selected, First draft of the poster: green hills under a pale sun.'],
    ['ArrowRight', '13.38 cm from the left, 9.61 cm from the top.'],
    ['Shift+ArrowDown', '13.38 cm from the left, 9.96 cm from the top.'],
    ['Tab', 'Page 2. Rounded rectangle selected, Any questions? {sender.name} is happy to help: {sender.phone}.'],
    ['Escape', ''],
    ['ControlOrMeta+Alt+5', 'Page 1. Image selected, First draft of the poster: green hills under a pale sun.'],
    ['Delete', 'Image deleted.'],
    ['ControlOrMeta+z', 'Undone. Image selected, First draft of the poster: green hills under a pale sun.'],
    ['ControlOrMeta+End', 'Page 2.'],
  ])
})

test('says what repeats and what is only there sometimes', async ({ page }) => {
  await openTemplate(page, 'orders')
  await sheet(page, 1).click({ position: { x: 150, y: 150 } })
  const heard = await listen(page)
  const expected = [
    'This is only there if customer.member is yes.',
    'End of what is only there if customer.member is yes. This repeats for each of orders.',
    'This repeats for each of orders.items.',
    'End of what repeats for each of orders.items. This is only there if orders.delivery is more than 0.',
    'End of what is only there if orders.delivery is more than 0.',
    'End of what repeats for each of orders.',
  ]
  for (let i = 0; i < 40 && (await heard()).length < expected.length; i++) {
    await page.keyboard.press('ControlOrMeta+ArrowDown')
    await nextPicture(page)
    // Of what is said in quick succession, only the last one counts. On the page's own clock, this is always long enough.
    await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 170)))
  }
  expect(await heard()).toEqual(expected)
})

// Screen readers don't do so by themselves.
test('reads cells that Tab leads to, and inputs at the cursor', async ({ page }) => {
  await openTemplate(page, 'form')
  await sheet(page, 1).click({ position: { x: 98, y: 500 } })
  await expect(said(page)).toHaveText('This is only there if children has entries.')
  await hear(page, [
    ['Tab', 'Column 2: Date of birth.'],
    ['Tab', 'Column 3: Can swim.'],
    ['Tab', 'Row 2, column 1: {children.name}. This repeats for each of children.'],
    ['ArrowLeft', 'Input children.name.'],
    ['ArrowRight', ''],
    ['Tab', 'Column 2: Text field.'],
    ['Shift+Tab', 'Column 1: {children.name}.'],
    ['Shift+Tab', 'Row 1, column 3: Can swim. End of what repeats for each of children.'],
    ['Shift+ArrowRight', '6 cells selected.'],
    ['Shift+ArrowUp', '3 cells selected.'],
  ])
})

test('says what is found and replaced', async ({ page }) => {
  await openTemplate(page, 'letter')
  await sheet(page, 1).click({ position: { x: 150, y: 350 } })
  await page.keyboard.press('ControlOrMeta+f')
  await page.keyboard.type('poster')
  await expect(said(page)).toHaveText('1 of 5, You also find a first draft of the poster here. It is only meant to show.')
  await hear(page, [
    ['Enter', '2 of 5, The posters, the programme and the banners share the same picture and the same fonts, so people.'],
    ['Shift+Enter', '1 of 5, You also find a first draft of the poster here. It is only meant to show.'],
    ['q', 'Not found.'],
    ['Backspace', '1 of 5, You also find a first draft of the poster here. It is only meant to show.'],
  ])
  expect(await follow(page, 'ControlOrMeta+h')).toEqual(['Replace with'])
  await page.keyboard.type('cards')
  await hear(page, [['Enter', '1 of 4, The posters, the programme and the banners share the same picture and the same fonts, so people.']])
  await reach(page, 'Tab', 'Replace all')
  await hear(page, [['Enter', '4 replaced.']])
  await expect(page.locator('.pte-notice')).toHaveText('4 replaced.')
})

test('says how much there is to repair', async ({ page }) => {
  await openTemplate(page, 'letter')
  await openTab(page, 'Checks')
  await expect(said(page)).toHaveText('There’s nothing to repair.')
  await openTab(page, 'Document')
  await titleField(page).fill('')
  await openTab(page, 'Checks')
  await expect(said(page)).toHaveText('There’s one thing to look at.')
})

test('says nothing twice', async ({ page }) => {
  await page.clock.install()
  await openEmptyPage(page)
  const messages = page.locator('.pte-scroller [role=log] > *')
  await page.keyboard.press('ControlOrMeta+b')
  await page.clock.runFor(5000)
  await page.keyboard.press('ControlOrMeta+i')
  await page.clock.runFor(3000)
  // If the first one went alone, browsers would tell screen readers that the others are new.
  await expect(messages).toHaveText(['Bold on.', 'Italic on.'])
  await page.clock.runFor(5000)
  await expect(messages).toHaveCount(0)
})

/** The lines of the paragraph with the cursor as a screen reader reads them, and its number among all paragraphs. */
const linesInField = (page: Page) =>
  page.evaluate(() => {
    const paragraph = document.querySelector<HTMLElement>('.pte-lines')!
    const lines = [paragraph.dataset.label ?? '']
    const read = (node: Node) => {
      if (node instanceof Text) lines.push(lines.pop() + node.data)
      else if (!(node instanceof HTMLBRElement)) node.childNodes.forEach(read)
      else if (!node.matches('.ProseMirror-trailingBreak')) lines.push('')
    }
    read(paragraph)
    const all = [...document.querySelectorAll('.pte-input [data-body] :is(p, h1, h2, h3)')]
    return { lines, number: all.indexOf(paragraph), isInTable: paragraph.closest('table') !== null }
  })

for (const name of ['letter', 'features']) {
  test(`has the lines of the page for screen readers: ${name}`, async ({ page }) => {
    const pages = await readPdf(await printAsShown(readFileSync(parityUrl(`out/${name}.pdftemplate`))))
    const plain = (text: string) => text.replace(/\s/g, '')
    const printed = pages.flatMap(({ items }) => {
      const lines: { text: string; y: number }[] = []
      for (const { str, transform } of items) {
        const [line, y] = [lines.at(-1), transform[5]]
        // Raised and lowered letters belong to the same line.
        if (line && Math.abs(line.y - y) < 6) line.text += plain(str)
        else lines.push({ text: plain(str), y })
      }
      // In Arabic, pdf.js reads the full stop before the number.
      return lines.map(({ text }) => text.replace(/^\.(\d)/, '$1.'))
    })
    await openTemplate(page, name)
    await sheet(page, 1).click({ position: { x: 150, y: 350 } })
    await page.keyboard.press('ControlOrMeta+Home')
    const found: string[] = []
    const missing: string[] = []
    for (let last = -1; ; ) {
      const { lines, number, isInTable } = await linesInField(page)
      if (number === last) break
      last = number
      for (const [i, line] of (isInTable ? [] : lines).entries()) {
        // What an input prints can go on on the next line.
        const text = `${lines[i - 1]?.endsWith('}') ? '{}' : ''}${plain(line)}`
        const pattern = text.split(/\{.*?\}/).map((part) => part.replace(/\W/g, '\\$&')).join('.*')
        const isThere = printed.some((text) => new RegExp(`^${pattern}$`).test(text))
        ;(isThere ? found : missing).push(line)
      }
      await page.keyboard.press('ControlOrMeta+ArrowDown')
    }
    expect(missing).toEqual([])
    expect(found.length).toBeGreaterThan(40)
  })
}

test('goes round the parts of the editor', async ({ page }) => {
  await openEmptyPage(page)
  const times = (count: number, key: string) => Array.from({ length: count }, () => key)
  const parts = ['Keyboard shortcuts', 'Inputs', 'Paragraph style: Normal', 'Header', 'Document']
  expect(await follow(page, ...times(5, 'ControlOrMeta+F6'))).toEqual(parts)
  const back = ['Header', 'Paragraph style: Normal', 'Inputs', 'Keyboard shortcuts', 'Document']
  expect(await follow(page, ...times(5, 'ControlOrMeta+Shift+F6'))).toEqual(back)
  expect(await follow(page, 'ControlOrMeta+f', ...times(6, 'ControlOrMeta+F6'))).toEqual(['Find', ...parts, 'Find'])
  // Searching works from everywhere, and Escape always leads back to the text.
  await page.keyboard.press('Escape')
  expect(await follow(page, ...times(2, 'ControlOrMeta+F6'), 'ControlOrMeta+f', 'Escape')).toEqual([
    'Keyboard shortcuts',
    'Inputs',
    'Find',
    'Document',
  ])
})

test('stops only once in each row of tools', async ({ page }) => {
  await openEmptyPage(page)
  const [first, second] = ['Paragraph style: Normal', 'Header']
  expect(await follow(page, 'Alt+F10', 'Tab', 'Tab')).toEqual([first, second, 'Document'])
  // It's the tool that had the focus last. The arrow keys go round.
  expect(await follow(page, 'Alt+F10', 'Alt+F10', 'ArrowRight', 'Shift+Tab', 'Tab')).toEqual([
    first,
    second,
    'Options for the header',
    first,
    'Options for the header',
  ])
  expect(await follow(page, 'End', 'ArrowRight', 'ArrowLeft', 'Home')).toEqual(['Input names', second, 'Input names', second])
})

test('stays in a small window until it closes', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.press('Alt+F10')
  await reach(page, 'ArrowRight', 'Spacing and indents')
  const [first, ...others] = await follow(page, 'ArrowDown', 'Tab', 'Tab', 'Tab', 'Tab', 'Tab', 'Tab', 'Tab')
  expect(first).toBe('Line spacing')
  expect(others.at(-1)).toBe(first)
  expect(await follow(page, 'Shift+Tab', 'Escape')).toEqual(['Indent of the first line', 'Spacing and indents'])
  await expect(page.locator(':popover-open')).toHaveCount(0)
})

test('shows all keys, and goes back to where it was', async ({ page }) => {
  await openEmptyPage(page)
  expect(await follow(page, 'F1', 'Shift+Tab', 'Enter')).toEqual(['All shortcuts', 'Close', 'Document'])
  await openTab(page, 'Document')
  await titleField(page).focus()
  expect(await follow(page, 'F1', 'Escape')).toEqual(['All shortcuts', 'Title'])
  // A click beside the window closes it, too.
  await page.keyboard.press('F1')
  await page.mouse.click(5, 5)
  await expect(titleField(page)).toBeFocused()
})

test('goes on where the cursor was after a visit to another text field', async ({ page }) => {
  const { keyboard } = page
  const visitTitle = async () => {
    await openTab(page, 'Document')
    await titleField(page).click()
    await focusDocument(page)
  }
  await openEmptyPage(page)
  await keyboard.type('one')
  await keyboard.press('Enter')
  await keyboard.type('two three')
  for (let i = 0; i < 6; i++) await keyboard.press('ArrowLeft')
  await visitTitle()
  await keyboard.type('!')
  expect(await text(page)).toEqual(['one', 'two! three'])
  await button(page, 'Footer').click()
  await keyboard.type('Page')
  await visitTitle()
  await keyboard.type('s')
  await expect(page.locator('.ProseMirror footer')).toHaveText('Pages')

  // Where a picture comes first, browsers put their cursor nowhere by themselves.
  await openTemplate(page, 'sales')
  await sheet(page, 1).click({ position: { x: 200, y: 175 } })
  await keyboard.type('A')
  await visitTitle()
  await keyboard.type('B')
  expect((await text(page))[1]).toContain('AB')
})

test('keeps the focus in the text after a click with the right button', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.type('one')
  await sheet(page, 1).click({ button: 'right', position: { x: 300, y: 300 } })
  await page.keyboard.type(' two')
  expect(await text(page)).toEqual(['one two'])
})

test('never loses the focus when something disappears', async ({ page }) => {
  await openEmptyPage(page)
  await page.keyboard.type('one two one')
  // In a small window
  await button(page, 'Show if').focus()
  expect(await follow(page, 'Enter', 'Enter', 'Escape')).toEqual(['Add a yes/no input', 'Input', 'Show if'])
  await button(page, 'Repeat').focus()
  expect(await follow(page, 'Enter', 'Enter', 'Escape')).toEqual(['Add a list', 'This paragraph repeats for each of', 'Repeat'])
  // In the bar for searching, where nothing is left to replace
  await page.keyboard.press('ControlOrMeta+h')
  await page.keyboard.type('one')
  await reach(page, 'Tab', 'Replace all')
  expect(await follow(page, 'Enter')).toEqual(['Replace with'])
  // In the panel, where the next entry comes in the place of the one that goes
  await openTab(page, 'Styles')
  await button(page, 'Change No spacing').press('Enter')
  await reach(page, 'Tab', 'Delete')
  expect(await follow(page, 'Enter')).toEqual(['Title'])
  await openTab(page, 'Document')
  const chooser = page.waitForEvent('filechooser')
  await button(page, 'Attach files…').click()
  const files = ['terms.txt', 'prices.txt'].map((name) => ({ name, mimeType: 'text/plain', buffer: Buffer.from(name) }))
  await (await chooser).setFiles(files)
  await button(page, 'terms.txt').press('Enter')
  await reach(page, 'Tab', 'Remove')
  expect(await follow(page, 'Enter')).toEqual(['prices.txt'])
})
