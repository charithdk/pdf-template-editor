// Installs the packed npm package in small apps, as its users do, and tries it in a browser: with the development
// server and in the finished app. Build the package first.
import { execFile, spawn } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, mkdtempSync, readdirSync, readFileSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout } from 'node:timers/promises'
import { fileURLToPath } from 'node:url'
import { promisify } from 'node:util'
import { chromium, expect } from '@playwright/test'
import { createTemplate, loadTemplate } from 'pdf-template-editor/generate'

const run = promisify(execFile)
const file = (path) => fileURLToPath(new URL(path, import.meta.url))
const readJson = (path) => JSON.parse(readFileSync(file(path), 'utf8'))
const hash = (content) => createHash('sha256').update(new Uint8Array(content)).digest('hex')
/** An existing PDF. */
const invoice = file('../pdfs/invoice.pdf')

// Outside the repository, so that nothing is found that isn't installed.
const folder = mkdtempSync(join(tmpdir(), 'consumers-'))
const browser = await chromium.launch()
try {
  await run('pnpm', ['pack', '--pack-destination', folder], { cwd: file('../../packages/pdf-template-editor') })
  const [tarball] = readdirSync(folder)
  const results = await Promise.allSettled([
    tryApp('vite', tarball, 4181, tryEditor),
    tryApp('next', tarball, 4182, async (url) => {
      await tryEditor(url)
      await tryServer(url)
    }),
  ])
  for (const { reason } of results) if (reason) console.error(reason)
  process.exitCode = results.every(({ status }) => status === 'fulfilled') ? 0 : 1
} finally {
  await browser.close()
  rmSync(folder, { recursive: true, force: true })
}

async function tryApp(name, tarball, port, check) {
  const cwd = join(folder, name)
  cpSync(file(name), cwd, { recursive: true })
  // When a server of Next.js ends, its telemetry would go on in another process and write into the folder.
  const env = { ...process.env, NEXT_TELEMETRY_DISABLED: '1' }
  const npm = (...args) => run('npm', args, { cwd, maxBuffer: 1e8, env })
  await npm('install', '--no-audit', '--no-fund', join('..', tarball))
  await npm('run', 'build')
  for (const script of ['start', 'dev']) {
    // In a process group of its own, because npm doesn't stop what it has started.
    const options = { cwd, env, detached: true, stdio: 'ignore' }
    const server = spawn('npm', ['run', script, '--', '--port', String(port)], options)
    try {
      await check(`http://localhost:${port}/`)
      console.log(`${name}: npm run ${script} works`)
    } catch (error) {
      throw new Error(`${name}: npm run ${script} doesn't work`, { cause: error })
    } finally {
      await stop(server)
    }
  }
}

/** Stops a server and everything it has started, and waits until all of that has ended. It may still write files. */
async function stop({ pid }) {
  process.kill(-pid)
  for (let i = 0; i < 100; i++) {
    await setTimeout(100)
    try {
      process.kill(-pid, 0)
    } catch {
      return // Nobody is left.
    }
  }
}

/** Writes something in the editor and makes a PDF from it. Then does the same with an existing PDF. */
async function tryEditor(url) {
  const page = await browser.newPage()
  const errors = []
  page.on('pageerror', (error) => errors.push(error))
  page.on('console', (message) => message.type() === 'error' && errors.push(message.text()))
  await expect(async () => void (await page.goto(url))).toPass({ timeout: 60_000 })
  await page.locator('.pte-page').click({ timeout: 30_000 })
  await page.keyboard.type('Hello')
  await expect(page.locator('.ProseMirror')).toContainText('Hello')
  const pdf = page.locator('output')
  await page.getByRole('button', { name: 'Make PDF' }).click()
  await expect(pdf).toHaveText(/^%PDF-1.7, \d+ bytes$/)
  const before = await pdf.textContent()
  await page.locator('#open').setInputFiles(invoice)
  await expect(page.locator('.ProseMirror')).toContainText('Northfold Joinery')
  // The name at the top.
  await page.locator('.pte-page').click({ position: { x: 90, y: 90 } })
  await page.keyboard.type('Hello')
  await expect(page.locator('.ProseMirror')).toContainText('Hello')
  await page.getByRole('button', { name: 'Make PDF' }).click()
  await expect(pdf).not.toHaveText(before)
  await expect(pdf).toHaveText(/^%PDF-1.7, \d+ bytes$/)
  expect(errors).toEqual([])
  await page.close()
}

/** Sends a template and an existing PDF to the server, which has to make the same PDFs as everything else. */
async function tryServer(url) {
  const send = async (body) => {
    const response = await fetch(new URL('invoice', url), { method: 'POST', body })
    return hash(await response.arrayBuffer())
  }
  const template = await createTemplate(readJson('../../parity/templates/invoice.json'))
  expect(await send(await template.toFile())).toBe(readJson('../../parity/expected.json').invoice.sha256)
  const existing = await loadTemplate(readFileSync(invoice))
  expect(await send(readFileSync(invoice))).toBe(hash(await existing.render({}, { date: new Date('2026-12-23T10:00:00Z') })))
}
