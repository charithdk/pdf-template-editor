import type { Command } from 'prosemirror-state'
import type { Details, TemplateAttachment, Words } from '../types.js'
import { changeSettings } from './styles.js'

// What a PDF says about itself, and the files that it brings along.

const order = ['title', 'author', 'subject', 'keywords'] as const

/** Changes one of the texts that say what the document is. */
export function setDetail(name: keyof Details, words: Words | null): Command {
  return changeSettings(({ details }) => {
    const next: Details = { ...details, [name]: words ?? undefined }
    return { details: Object.fromEntries(order.flatMap((name) => (next[name] ? [[name, next[name]]] : []))) }
  })
}

/** What a file is called in the PDF. */
export function nameOfFile({ file, name }: TemplateAttachment): string {
  return name ?? file.slice(file.lastIndexOf('/') + 1)
}

/** Why a file can't have this name in the PDF, or undefined if it can. `others` are the names of the other files. */
export function fileNameProblem(name: string, others: string[]): string | undefined {
  if (!name) return 'A file needs a name.'
  if (/[\\/\p{Cc}]/u.test(name)) return 'The name of a file can’t have slashes in it.'
  return others.includes(name) ? 'There is already a file with this name.' : undefined
}

/** A name that no other file has: `terms (2).pdf`. */
function freeFileName(name: string, others: string[]): string {
  const ending = /(?<=.)\.[^.]*$/s.exec(name)?.[0] ?? ''
  const base = name.slice(0, name.length - ending.length)
  let next = name
  for (let n = 2; others.includes(next); n++) next = `${base} (${n})${ending}`
  return next
}

/** Leaves out what is the same as without it. */
function tidy({ file, ...others }: { [name in keyof TemplateAttachment]: TemplateAttachment[name] | undefined }): TemplateAttachment {
  const given = Object.entries(others).filter(([name, value]) => {
    const isUsual = value === 'unspecified' || (name === 'name' && value === nameOfFile({ file: file! }))
    return value !== undefined && !isUsual
  })
  return { file: file!, ...Object.fromEntries(given) }
}

/** Lets every PDF bring these files along, which the template has under these names. No file is there twice. */
export function attachFiles(files: string[]): Command {
  return changeSettings(({ attachments }) => {
    const next = [...attachments]
    for (const file of files) {
      if (next.some((attachment) => attachment.file === file)) continue
      next.push(tidy({ file, name: freeFileName(nameOfFile({ file }), next.map(nameOfFile)) }))
    }
    return { attachments: next }
  })
}

type FileChange = { [name in keyof TemplateAttachment]?: TemplateAttachment[name] | undefined }

/** Changes what is known about an attached file, or takes another file. What is undefined goes. */
export function changeFile(index: number, change: FileChange): Command {
  return changeSettings(({ attachments }) => {
    const others = attachments.filter((_, i) => i !== index).map(nameOfFile)
    const changed = { ...attachments[index]!, ...change } as TemplateAttachment
    const next = tidy({ ...changed, name: freeFileName(nameOfFile(changed), others) })
    return { attachments: attachments.map((attachment, i) => (i === index ? next : attachment)) }
  })
}

export function detachFile(index: number): Command {
  return changeSettings(({ attachments }) => ({ attachments: attachments.filter((_, i) => i !== index) }))
}
