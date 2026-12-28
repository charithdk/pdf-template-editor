import { fileURLToPath } from 'node:url'
import { expect, test } from '@playwright/test'
import type { PdfTemplate, PdfTemplateError, RenderOptions } from 'pdf-template-editor/generate'
import { parityUrl, readJson } from './tools.js'

interface Case {
  name: string
  template: string
  /** The name of a file with the data. */
  file?: string
  data?: object | string
  options?: RenderOptions
  /** Whether it's about what the review of the template says, and not about a PDF. */
  review?: boolean
}

/** What the page gets from this computer. Browsers can run the generator as it is in the package. */
const folders: Record<string, URL> = {
  package: new URL('../../packages/pdf-template-editor/dist/', import.meta.url),
  parity: parityUrl('./'),
}

test('makes the whole shared set like all other libraries', async ({ page }) => {
  await page.route(/\/from\/\w+\/.+/, (route) => {
    const [, folder, name] = /\/from\/(\w+)\/(.+)$/.exec(route.request().url())!
    return route.fulfill({ path: fileURLToPath(new URL(name!, folders[folder!]!)) })
  })
  await page.goto('/')
  const { date, cases } = readJson('cases.json') as { date: string; cases: Case[] }
  const results = await page.evaluate(
    async ({ date, cases }) => {
      const address = '/from/package/generate.js'
      const { loadTemplate } = (await import(address)) as typeof import('pdf-template-editor/generate')
      const get = (name: string) => fetch(`/from/parity/${name}`)
      // Locked PDFs need random numbers. Here they are always the same.
      crypto.getRandomValues = (bytes) => (bytes as unknown as Uint8Array).fill(7) as unknown as typeof bytes
      const templates = new Map<string, PdfTemplate>()

      const run = async ({ template: name, file, options, ...test }: Case) => {
        if (!templates.has(name)) {
          templates.set(name, await loadTemplate(new Uint8Array(await (await get(`out/${name}.pdftemplate`)).arrayBuffer())))
        }
        const template = templates.get(name)!
        if (test.review) return { review: await template.review() }
        const data = file ? await (await get(file)).text() : (test.data ?? template.sample)
        // Both refuse templates with a fault.
        const found = await template.check(data).catch(() => null)
        try {
          const pdf = await template.render(data, { ...options, date: new Date(date) })
          const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', pdf))
          return { sha256: Array.from(hash, (byte) => byte.toString(16).padStart(2, '0')).join(''), ...(found?.length !== 0 && { found }) }
        } catch (error) {
          const { code, message, problems } = error as PdfTemplateError
          const isSame = code !== 'invalid-data' || problems.length === 0 || JSON.stringify(problems) === JSON.stringify(found)
          return { error: { code, message, problems }, ...(!isSame && { found }) }
        }
      }

      const results: Record<string, unknown> = {}
      for (const test of cases) results[test.name] = await run(test)
      return results
    },
    { date, cases },
  )
  expect(results).toEqual(readJson('expected.json'))
})
