import { expect, test, type Page } from '@playwright/test'
import axe from 'axe-core'
import { button, choosePdf, inputDetails, openEmptyPage, openPdf, openTab, openTemplate, pick, sheet } from './tools.js'

declare global {
  interface Window {
    axe?: typeof axe
  }
}

// What a program can find out about whether everybody can use the editor and the demo: names for people who can't see the
// buttons, colours that are easy to tell apart, targets that are large enough.

test.skip(({ browserName }) => browserName !== 'chromium', 'The page is the same in all browsers.')

const rules = ['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa', 'best-practice']

/** What is wrong with the page, or with a part of it. */
async function faults(page: Page, part?: string): Promise<string[]> {
  // It stays in the page, because loading it takes longer than a check.
  if (await page.evaluate(() => !window.axe)) await page.evaluate(axe.source)
  const violations = await page.evaluate(
    async ([part, rules]) => (await window.axe!.run(part ?? document, { runOnly: rules })).violations,
    [part, rules] as const,
  )
  return violations.flatMap(({ id, nodes }) =>
    nodes.map(({ target, failureSummary }) => `${id}, ${target.join(' ')}: ${failureSummary}`),
  )
}

/** Goes to the first image, code, shape or field of a template. */
async function selectFirst(page: Page, template: string): Promise<void> {
  await openTemplate(page, template)
  await sheet(page, 1).click({ position: { x: 150, y: 150 } })
  await page.keyboard.press('ControlOrMeta+Alt+5')
  await expect(page.locator('.pte-frame')).toBeVisible()
}

const selected: Record<string, (page: Page) => Promise<void>> = {
  text: openEmptyPage,
  'a header': async (page) => {
    await openEmptyPage(page)
    await button(page, 'Header').click()
  },
  'a table': async (page) => {
    await openEmptyPage(page)
    await pick(page, 'Insert a table', '2 rows, 2 columns')
  },
  'an image': (page) => selectFirst(page, 'letter'),
  'a field': (page) => selectFirst(page, 'form'),
  'a barcode': (page) => selectFirst(page, 'codes'),
  'a shape': async (page) => {
    await openEmptyPage(page)
    await pick(page, 'Insert a shape', 'Ellipse')
  },
  'a table on the page of a PDF': async (page) => {
    await openPdf(page, 'invoice')
    await sheet(page, 1).click({ position: { x: 133, y: 520 } })
  },
}

for (const [name, select] of Object.entries(selected)) {
  test(`the tools for ${name} and their small windows`, async ({ page }) => {
    await select(page)
    expect(await faults(page)).toEqual([])
    const found: Record<string, string[]> = {}
    let count = 0
    for (const tool of await page.locator(':is(.pte-tools, .pte-status) [aria-haspopup]').all()) {
      if (!(await tool.isVisible()) || (await tool.isDisabled())) continue
      const label = (await tool.getAttribute('aria-label')) ?? (await tool.innerText())
      await tool.click()
      const inWindow = await faults(page, ':popover-open')
      if (inWindow.length > 0) found[label] = inWindow
      await page.keyboard.press('Escape')
      await expect(page.locator(':popover-open'), label).toHaveCount(0)
      count++
    }
    expect(found).toEqual({})
    expect(count).toBeGreaterThan(10)
  })
}

const states: Record<string, (page: Page) => Promise<unknown>> = {
  'the inputs': async (page) => {
    await openTemplate(page, 'orders')
    await openTab(page, 'Inputs')
    await page.locator('.pte-input-name').last().click()
  },
  'an input with a wrong name': async (page) => {
    await openTemplate(page, 'orders')
    await openTab(page, 'Inputs')
    await page.locator('.pte-input-name').first().click()
    await inputDetails(page).getByLabel('Name').fill('from')
    await page.keyboard.press('Enter')
    await expect(inputDetails(page).getByRole('alert')).toBeVisible()
  },
  'the styles': async (page) => {
    await openTemplate(page, 'letter')
    await openTab(page, 'Styles')
    await button(page, 'Change Heading 1').click()
  },
  'the document': async (page) => {
    await openTemplate(page, 'manual')
    await page.locator('.pte-input-name', { hasText: 'declaration' }).click()
  },
  'the checks': async (page) => {
    await openTemplate(page, 'faults')
    await openTab(page, 'Checks')
    await page.locator('.pte-panel ul .pte-found-name').first().click()
    await button(page, 'Reading order of page 1').click()
  },
  'find and replace': async (page) => {
    await openEmptyPage(page)
    await page.keyboard.press('ControlOrMeta+h')
    await expect(page.getByLabel('Replace with')).toBeVisible()
  },
  'the list of shortcuts': async (page) => {
    await openEmptyPage(page)
    await page.keyboard.press('F1')
    await expect(page.getByRole('dialog', { name: 'Keyboard shortcuts' })).toBeVisible()
  },
  'the form for the data': async (page) => {
    await openTemplate(page, 'orders')
    await button(page, 'Generate').click()
    await button(page, 'Clear').click()
    await expect(page.locator('.problems li').first()).toBeVisible()
  },
  'the data as JSON': async (page) => {
    await openTemplate(page, 'certificate')
    await button(page, 'Generate').click()
    await button(page, 'JSON').click()
  },
  'using the template elsewhere': async (page) => {
    await openTemplate(page, 'letter')
    await button(page, 'Use elsewhere').click()
  },
  'the question for a password': async (page) => {
    await openEmptyPage(page)
    await choosePdf(page, 'locked')
    await expect(page.getByRole('dialog', { name: 'Locked PDF' })).toBeVisible()
  },
}

for (const [name, open] of Object.entries(states)) {
  test(name, async ({ page }) => {
    await open(page)
    expect(await faults(page)).toEqual([])
  })
}
