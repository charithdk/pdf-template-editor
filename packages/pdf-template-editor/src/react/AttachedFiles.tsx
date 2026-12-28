import { useState, type ReactElement } from 'react'
import { changeFile, detachFile, fileNameProblem, nameOfFile } from '../editor/details.js'
import type { Editor } from '../editor/editor.js'
import type { Relationship, TemplateAttachment } from '../types.js'
import { Icon } from './icons.js'
import { Button, Choice, Details, EntryName, FileButton, TextField } from './parts.js'

/** What a file has to do with the document. */
const relationships: [Relationship, label: string][] = [
  ['unspecified', 'Not specified'],
  ['supplement', 'Adds something to it'],
  ['data', 'Has the data that it shows'],
  ['alternative', 'Says the same in another form'],
  ['source', 'Is what it was made from'],
]

interface AttachedFilesProps {
  editor: Editor
  attachments: TemplateAttachment[]
}

/** The files that every PDF brings along. */
export function AttachedFiles({ editor, attachments }: AttachedFilesProps): ReactElement {
  const [opened, setOpened] = useState<number>()
  const names = attachments.map(nameOfFile)
  return (
    <>
      <p className="pte-explanation">Every PDF brings them along, such as your terms of sale.</p>
      <ul className="pte-inputs">
        {attachments.map((attachment, i) => (
          <li key={i} className="pte-input-item">
            <div className="pte-input-row">
              <EntryName
                className="pte-input-name pte-file-name"
                isOpen={opened === i}
                onToggle={() => setOpened(opened === i ? undefined : i)}
              >
                <Icon name="attachment" />
                <span>{names[i]}</span>
              </EntryName>
              <span className="pte-hint">{sizeOf(editor, attachment)}</span>
            </div>
            {opened === i && (
              <FileDetails
                editor={editor}
                attachment={attachment}
                index={i}
                others={names.filter((_, other) => other !== i)}
                onRemove={() => {
                  editor.run(detachFile(i))
                  setOpened(undefined)
                }}
              />
            )}
          </li>
        ))}
        <li>
          <FileButton icon="plus" className="pte-add" accept="" onPick={(files) => void editor.attachFiles(files)}>
            Attach files…
          </FileButton>
        </li>
      </ul>
    </>
  )
}

/** How large a file is, as people write it. */
function sizeOf(editor: Editor, { file }: TemplateAttachment): string {
  const size = editor.files.sizeOfAttachment(file)
  if (size < 1000) return `${size} bytes`
  const [unit, name] = size < 999_500 ? [1000, 'KB'] : [1_000_000, 'MB']
  return `${(size / unit).toLocaleString('en', { maximumFractionDigits: size < 10 * unit ? 1 : 0 })} ${name}`
}

interface FileDetailsProps {
  editor: Editor
  attachment: TemplateAttachment
  index: number
  others: string[]
  onRemove: () => void
}

function FileDetails({ editor, attachment, index, others, onRemove }: FileDetailsProps): ReactElement {
  const { description = '', relationship = 'unspecified' } = attachment
  return (
    <Details>
      <TextField
        autoFocus
        label="Name in the PDF"
        value={nameOfFile(attachment)}
        check={(name) => fileNameProblem(name.trim(), others)}
        onCommit={(name) => editor.run(changeFile(index, { name: name.trim() }))}
      />
      <TextField
        label="Description"
        value={description}
        onCommit={(description) => editor.run(changeFile(index, { description: description.trim() || undefined }))}
      />
      <Choice
        label="What it has to do with the document"
        value={relationship}
        options={relationships}
        onPick={(relationship) => editor.run(changeFile(index, { relationship }))}
      />
      <div className="pte-file-tools">
        <FileButton icon="attachment" accept="" single onPick={([file]) => void editor.replaceFile(index, file!)}>
          Another file…
        </FileButton>
        <Button icon="trash" className="pte-danger" onClick={onRemove}>
          Remove
        </Button>
      </div>
    </Details>
  )
}
