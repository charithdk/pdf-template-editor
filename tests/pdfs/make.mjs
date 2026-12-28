// Makes the PDFs in this folder, like people get them from a browser, from other software and from a scanner. This is
// only needed to change them.
//
//   npm install --prefix <folder> @fontsource/lato@5.3.1 @fontsource-variable/inter@5.3.2 pdfkit@0.21.0
//   node make.mjs <folder>
import { readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { fileURLToPath } from 'node:url'

const here = fileURLToPath(new URL('./', import.meta.url))
const packages = createRequire(`${process.argv[2]}/`)
const PdfDocument = packages('pdfkit')
const { chromium } = createRequire(`${here}../browser/`)('@playwright/test')

const font = (family, weight, path) =>
  `@font-face { font-family: ${family}; font-weight: ${weight}; src: url(data:font/woff2;base64,${readFileSync(packages.resolve(path), 'base64')}) }`
const lato = [
  font('Lato', 400, '@fontsource/lato/files/lato-latin-400-normal.woff2'),
  font('Lato', 700, '@fontsource/lato/files/lato-latin-700-normal.woff2'),
]
const inter = [font('Inter', '100 900', '@fontsource-variable/inter/files/inter-latin-wght-normal.woff2')]
const invoice = readFileSync(`${here}invoice.html`, 'utf8')
const notice = `<!doctype html><html lang="en"><title>Notice</title>
  <style>body { font: 14px/1.5 Inter } b { font-weight: 600 }</style>
  <h1>Closed on Monday</h1><p>The workshop is closed on Monday. <b>Orders are sent on Tuesday.</b></p></html>`

const browser = await chromium.launch()
await print('invoice', await open(invoice, lato))
await print('variable-font', await open(notice, inter))
await scan('scan', await open(invoice, lato))
await browser.close()
await write('statement', { bufferPages: true, info: { Title: 'Statement', CreationDate: new Date('2026-12-01T09:00:00Z') } }, statement)
await write('locked', { userPassword: 'secret', info: { Title: 'Contract', CreationDate: new Date('2026-12-01T09:00:00Z') } }, contract)

async function open(html, fonts) {
  const page = await browser.newPage({ viewport: { width: 794, height: 1123 }, deviceScaleFactor: 1.5 })
  await page.setContent(html.replace('<style>', `<style>${fonts.join('\n')}`))
  await page.evaluate(() => document.fonts.ready)
  return page
}

async function print(name, page) {
  const pdf = await page.pdf({ preferCSSPageSize: true, printBackground: true, format: 'A4', tagged: true })
  // The date would be another one every time.
  writeFileSync(`${here}${name}.pdf`, Buffer.from(pdf.toString('latin1').replace(/D:\d{14}/g, 'D:20261224120000'), 'latin1'))
}

/** A page that is only a picture, a little crooked. */
async function scan(name, page) {
  await page.addStyleTag({ content: 'body { background: #f7f7f5; filter: grayscale(1) contrast(0.9); transform: rotate(0.4deg) }' })
  const picture = await page.screenshot({ type: 'jpeg', quality: 45 })
  await write(name, { margin: 0, info: { CreationDate: new Date('2026-12-01T09:00:00Z') } }, (pdf) => pdf.image(picture, 0, 0, { width: 595.28 }))
}

async function write(name, options, draw) {
  const pdf = new PdfDocument({ size: 'A4', margin: 50, ...options })
  const parts = []
  pdf.on('data', (part) => parts.push(part))
  const isDone = new Promise((resolve) => pdf.on('end', resolve))
  draw(pdf)
  pdf.end()
  await isDone
  writeFileSync(`${here}${name}.pdf`, Buffer.concat(parts))
}

/** Two pages with a header, page numbers and a table that goes on. Its fonts aren't in the file. */
function statement(pdf) {
  const columns = [50, 130, 380, 465, 545]
  const row = (y, cells) => {
    cells.forEach((cell, i) => pdf.text(cell, columns[i], y, { width: columns[i + 1] - columns[i], align: i > 1 ? 'right' : 'left' }))
    pdf.moveTo(50, y + 15.5).lineTo(545, y + 15.5).lineWidth(0.5).stroke('#c9ced4')
  }
  const head = (y) => {
    pdf.font('Helvetica-Bold')
    row(y, ['Date', 'Description', 'Amount', 'Balance'])
    pdf.font('Helvetica')
  }
  const things = ['Card payment, Tern Coffee', 'Transfer from Harbour Books', 'Rent for the workshop', 'Card payment, Mill Timber', 'Standing order, insurance']
  const amounts = [-4.8, 1032, -640, -212.35, -58]
  const money = (value) => value.toFixed(2).replace(/\B(?=(\d{3})+\.)/g, ',')
  pdf.font('Helvetica-Bold', 20).text('Account statement', 50, 92)
  pdf.font('Helvetica', 10).text('Northfold Joinery Ltd, Unit 4, Mill Lane, Skipton BD23 1LP', 50, 122)
  pdf.text('This statement lists everything that was paid into and out of your account in November. If you don’t know one of the payments, please call us.', 50, 146, { width: 400, lineGap: 2 })
  let balance = 1840.5
  let y = 196
  head(y)
  for (let i = 0; i < 34; i++) {
    if (i === 26) {
      pdf.addPage()
      y = 74
      head(y)
    }
    y += 22
    balance += amounts[i % 5]
    row(y, [`${String(1 + Math.floor(i * 0.85)).padStart(2, '0')} Nov 2026`, things[i % 5], money(amounts[i % 5]), money(balance)])
  }
  pdf.font('Helvetica-Bold').text(`Balance on 30 November: ${money(balance)}`, 50, y + 34)
  pdf.font('Helvetica').text('Your next statement comes at the beginning of January.', 50, y + 54)
  for (let page = 0; page < 2; page++) {
    pdf.switchToPage(page)
    pdf.page.margins.bottom = 0
    pdf.font('Helvetica', 8).fillColor('#5b6670')
    pdf.text('Tideway Bank', 50, 36).text('Account 1200 4471', 345, 36, { width: 200, align: 'right' })
    pdf.text(`Page ${page + 1} of 2`, 50, 800, { width: 495, align: 'center' })
  }
}

function contract(pdf) {
  pdf.font('Times-Bold', 18).text('Contract', { paragraphGap: 10 })
  pdf.font('Times-Roman', 11).text('Northfold Joinery builds the shelves by the end of March. Harbour Books pays half of the price before the work begins, and the rest when it’s finished.', { width: 420, lineGap: 3 })
}
