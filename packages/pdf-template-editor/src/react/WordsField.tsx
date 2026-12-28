import type { ReactElement } from 'react'
import type { Editor } from '../editor/editor.js'
import { wordsProblem } from '../editor/inputs.js'
import { usualFormat } from '../editor/insert.js'
import { settingsOf } from '../editor/select.js'
import { textToWords, tidyWords, wordsToText } from '../editor/words.js'
import type { Words } from '../types.js'
import { TextField } from './parts.js'

export interface WordsFieldProps {
  editor: Editor
  label: string
  value: Words | null | undefined
  /** The inputs that it can have. */
  names: string[]
  placeholder?: string | undefined
  autoFocus?: boolean
  rows?: number
  /** What else is wrong with a text. */
  check?: (words: Words | null) => string | undefined
  /** Gets null if there's nothing in the field. */
  onCommit: (words: Words | null) => void
}

/** A field for a text that can have inputs from the data in it. */
export function WordsField({ editor, value = null, check, onCommit, placeholder, ...rest }: WordsFieldProps): ReactElement {
  const read = (text: string) => tidyWords(textToWords(text.trim(), value, (name) => usualFormat(editor.state, name)))
  const problemWith = (text: string) => {
    const words = read(text)
    return wordsProblem(words, settingsOf(editor.state).inputs, rest.names) ?? check?.(words)
  }
  return (
    <TextField
      {...rest}
      {...(placeholder && { placeholder })}
      value={wordsToText(value)}
      check={problemWith}
      onCommit={(text) => onCommit(read(text))}
    />
  )
}
