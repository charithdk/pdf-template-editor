import { readFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { getDocument } from 'pdfjs-dist/legacy/build/pdf.mjs'
import { comparePages, largeWindow, printAsShown } from './looks.js'
import { openTemplate, parityUrl } from './tools.js'

test.use(largeWindow)

const names = ['invoice', 'orders', 'values', 'languages', 'report', 'features', 'letter', 'certificate', 'codes', 'sales', 'form', 'programme']
for (const name of names) {
  test(`shows the ${name} as it looks in the PDF`, async ({ page }, info) => {
    const pdf = await getDocument({ data: await printAsShown(readFileSync(parityUrl(`out/${name}.pdftemplate`))) }).promise
    await openTemplate(page, name)
    await expect(page.locator('.pte-page')).toHaveCount(pdf.numPages)
    expect(await comparePages(page, pdf, info)).toEqual([])
  })
}
