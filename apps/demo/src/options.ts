import type { PdfTemplate, Permission, RenderOptions, Standard } from 'pdf-template-editor/generate'
import type { Data } from './files.js'

/** What people can do with a PDF. */
export const rights = {
  'Everything is allowed': undefined,
  'Only printing and filling in': ['print', 'fill-in'],
  'Only reading': [],
} satisfies Record<string, Permission[] | undefined>

/** What people choose on the Generate page. */
export interface Choices {
  version: '1.7' | '2.0'
  isArchivable: boolean
  isAccessible: boolean
  includeTemplate: boolean
  attachData: boolean
  password: string
  rights: keyof typeof rights
}

export const usual: Choices = {
  version: '1.7',
  isArchivable: false,
  isAccessible: false,
  includeTemplate: false,
  attachData: false,
  password: '',
  rights: 'Everything is allowed',
}

/** Which of the standards a PDF can meet, and why not the others. */
export interface Possible {
  archivable?: Standard
  accessible?: Standard
  note?: string
}

/** `standards` are those that the template can meet, as `review` says. */
export function whatIsPossible(template: PdfTemplate, choices: Choices, standards: Standard[]): Possible {
  const { body, attachments = [] } = template.document
  const isLocked = choices.password !== '' || choices.rights !== usual.rights
  // With a file attached, PDF/A-4 has another name.
  const hasFiles = choices.includeTemplate || choices.attachData || attachments.length > 0
  const [archivable, accessible]: Standard[] =
    choices.version === '1.7' ? ['PDF/A-3a', 'PDF/UA-1'] : [hasFiles ? 'PDF/A-4f' : 'PDF/A-4', 'PDF/UA-2']
  const canArchive = standards.includes(archivable!)
  const canRead = standards.includes(accessible!)
  const missing = [!canArchive && 'archivable (PDF/A)', !canRead && 'accessible (PDF/UA)'].filter(Boolean).join(' or ')
  let note: string | undefined
  if (missing && body.some((block) => block.type === 'pdf-page')) {
    note = `With pages of an existing PDF, the result can’t be ${missing}.`
  } else if (missing) {
    note = `Something is missing before the PDF can be ${missing}. The tab “Checks” on the Design page helps with that.`
  } else if (isLocked) {
    note = 'A PDF that needs a password or forbids something can’t be archivable (PDF/A).'
  }
  return { archivable: canArchive && !isLocked ? archivable : undefined, accessible: canRead ? accessible : undefined, note }
}

export function optionsFor(choices: Choices, { archivable, accessible }: Possible, data: Data): RenderOptions {
  const standards = [choices.isArchivable && archivable, choices.isAccessible && accessible].filter((name) => !!name) as Standard[]
  const content = JSON.stringify(data, null, 2)
  return {
    ...(choices.version === '2.0' && { version: '2.0' }),
    ...(standards.length > 0 && { standards }),
    ...(choices.includeTemplate && { includeTemplate: true }),
    ...(choices.attachData && { attachments: [{ name: 'data.json', content, relationship: 'data' }] }),
    ...(choices.password && { password: choices.password }),
    ...(rights[choices.rights] && { permissions: rights[choices.rights] }),
  }
}
