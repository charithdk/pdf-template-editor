import type { PdfTemplate } from 'pdf-template-editor/generate'

export type Data = Record<string, unknown>

/** A file name made from the title, such as `service-agreement`. */
export function fileName({ title }: PdfTemplate): string {
  return title.toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '') || 'document'
}

export function save(content: BlobPart, name: string): void {
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob([content]))
  link.download = name
  link.click()
  setTimeout(() => URL.revokeObjectURL(link.href), 60_000)
}
