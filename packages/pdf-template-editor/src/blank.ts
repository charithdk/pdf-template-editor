import { SYMBOLS } from './fonts.js'
import type { Style, TemplateDocument } from './types.js'

const text = { font: 'Carlito', color: '#000000' }
const heading = { font: 'Carlito', color: '#1F3A5F', bold: true, lineSpacing: 1.08, keepWithNext: true }

/** The styles of a new document. */
export const newStyles: Record<string, Style> = {
  normal: { name: 'Normal', role: 'paragraph', ...text, size: 11, lineSpacing: 1.08, spaceAfter: 8 },
  noSpacing: { name: 'No spacing', role: 'paragraph', ...text, size: 11, lineSpacing: 1 },
  title: { name: 'Title', role: 'heading1', ...heading, size: 26, lineSpacing: 1, spaceAfter: 10 },
  heading1: { name: 'Heading 1', role: 'heading1', ...heading, size: 18, spaceBefore: 16, spaceAfter: 6 },
  heading2: { name: 'Heading 2', role: 'heading2', ...heading, size: 14, spaceBefore: 12, spaceAfter: 4 },
  heading3: { name: 'Heading 3', role: 'heading3', ...heading, size: 12, spaceBefore: 10, spaceAfter: 4 },
  headerFooter: { name: 'Header and footer', role: 'paragraph', ...text, color: '#5F6B7A', size: 9, lineSpacing: 1 },
}

/** The style of the text on the pages of existing PDFs. */
export const PDF_STYLE = 'pdf'

/** That text says itself how it looks, so this is for what people add there. */
export const pdfStyle: Style = { ...newStyles.noSpacing!, name: 'Text from a PDF' }

/** An empty A4 page with margins of one inch. */
export function blankDocument(): TemplateDocument {
  return {
    format: 'pdf-template',
    version: 5,
    title: 'Untitled',
    language: 'en-US',
    page: {
      width: 595.28,
      height: 841.89,
      margins: { top: 72, right: 72, bottom: 72, left: 72 },
      headerDistance: 36,
      footerDistance: 36,
    },
    styles: structuredClone(newStyles),
    fallbackFonts: [SYMBOLS],
    inputs: [],
    sample: {},
    header: [],
    body: [{ type: 'paragraph', style: 'normal' }],
    footer: [],
  }
}
