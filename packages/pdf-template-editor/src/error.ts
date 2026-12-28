import type { Problem } from './types.js'

/** Something is wrong with a template, its data, the options or a PDF. `problems` lists everything that has to be fixed. */
export class PdfTemplateError extends Error {
  override readonly name = 'PdfTemplateError'
  readonly code: PdfTemplateErrorCode
  readonly problems: Problem[]

  constructor(code: PdfTemplateErrorCode, message: string, problems: Problem[] = []) {
    super(message)
    this.code = code
    this.problems = problems
  }
}

export type PdfTemplateErrorCode =
  | 'invalid-template'
  | 'unsupported-template'
  | 'invalid-data'
  | 'invalid-font'
  | 'invalid-image'
  | 'invalid-options'
  /** The file isn't a PDF, it's damaged, or it can't be opened for another reason. */
  | 'invalid-pdf'
  /** The PDF is locked, and its password is missing or wrong. */
  | 'password-needed'
