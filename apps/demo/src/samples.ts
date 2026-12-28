import { createTemplate, loadTemplate, type PdfTemplate, type TemplateDocument } from 'pdf-template-editor/generate'
import declaration from '../../../parity/attachments/declaration.txt?url'
import parts from '../../../parity/attachments/parts.csv?url'
import evening from '../../../parity/images/evening.svg'
import harbour from '../../../parity/images/harbour.svg'
import hills from '../../../parity/images/hills.jpg'
import logo from '../../../parity/images/logo.png'
import revenue from '../../../parity/images/revenue.svg'
import sold from '../../../parity/images/sold.svg'
import certificate from '../../../parity/templates/certificate.json'
import form from '../../../parity/templates/form.json'
import invoice from '../../../parity/templates/invoice.json'
import letter from '../../../parity/templates/letter.json'
import manual from '../../../parity/templates/manual.json'
import orders from '../../../parity/templates/orders.json'
import sales from '../../../parity/templates/sales.json'
import invoicePdf from '../../../tests/pdfs/invoice.pdf'

/** The libraries for all languages are tested with these templates, too. */
const templates = {
  Invoice: invoice,
  Orders: orders,
  Letter: letter,
  Certificate: certificate,
  'Membership form': form,
  'Sales report': sales,
  'Care guide': manual,
}

const images = {
  'images/evening.svg': evening,
  'images/harbour.svg': harbour,
  'images/hills.jpg': hills,
  'images/logo.png': logo,
  'images/revenue.svg': revenue,
  'images/sold.svg': sold,
}
const attachments = { 'attachments/declaration.txt': declaration, 'attachments/parts.csv': parts }

/** What people can try the editor with: templates, and a PDF that another program has made. */
export const samples = { ...templates, 'Invoice (PDF)': invoicePdf }
export type Sample = keyof typeof samples

export async function openSample(name: Sample): Promise<PdfTemplate> {
  const sample = samples[name]
  if (typeof sample === 'string') return loadTemplate(await load(sample))
  const text = JSON.stringify(sample)
  const needed = async (files: Record<string, string>) => {
    const used = Object.entries(files).filter(([name]) => text.includes(name))
    return Object.fromEntries(await Promise.all(used.map(async ([name, url]) => [name, await load(url)] as const)))
  }
  const [pictures, others] = await Promise.all([needed(images), needed(attachments)])
  return createTemplate(sample as TemplateDocument, { images: pictures, attachments: others })
}

async function load(url: string): Promise<Uint8Array> {
  const response = await fetch(url)
  // Without a connection, `fetch` fails with such an error, too.
  if (!response.ok) throw new TypeError(`${url} is missing.`)
  return new Uint8Array(await response.arrayBuffer())
}
