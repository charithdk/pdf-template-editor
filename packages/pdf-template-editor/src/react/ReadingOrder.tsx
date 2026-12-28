import { useLayoutEffect, useRef, useState, type ReactElement } from 'react'
import { readingOrder, type Reading, type ReadingKind } from '../editor/reading.js'
import { Icon, type IconName } from './icons.js'
import { Button, EntryName, useScrollTo } from './parts.js'
import type { ToolProps } from './tools.js'

const kinds: Record<ReadingKind, { name: string; icon: IconName }> = {
  heading: { name: 'Heading', icon: 'heading' },
  text: { name: 'Text', icon: 'text' },
  entry: { name: 'Entry of a list', icon: 'bullets' },
  table: { name: 'Table', icon: 'table' },
  image: { name: 'Image', icon: 'image' },
  barcode: { name: 'Barcode', icon: 'barcode' },
  field: { name: 'Field', icon: 'field' },
  shape: { name: 'Shape or text box', icon: 'textBox' },
}

/** What screen readers read on the page in view, one after the other. */
export function ReadingOrder({ editor, snapshot }: ToolProps): ReactElement {
  const [isOpen, setIsOpen] = useState(false)
  const { page, isPdfPage, pageCount } = snapshot
  return (
    <section className="pte-reading-order">
      <h2>
        <EntryName className="pte-found-name" isOpen={isOpen} onToggle={() => setIsOpen(!isOpen)}>
          <Icon name={isOpen ? 'next' : 'chevron'} />
          Reading order{pageCount > 1 && ` of page ${page + 1}`}
        </EntryName>
      </h2>
      {isOpen && (isPdfPage ? <OwnOrder /> : <ReadingList editor={editor} page={page} />)}
    </section>
  )
}

function OwnOrder(): ReactElement {
  return (
    <p className="pte-explanation">
      This page comes from an existing PDF. In which order a screen reader reads it is up to that program.
    </p>
  )
}

function ReadingList({ editor, page }: { editor: ToolProps['editor']; page: number }): ReactElement {
  const part = useRef<HTMLDivElement>(null)
  useScrollTo(part)
  const list = useRef<HTMLOListElement>(null)
  /** What was moved last, by the button that did it. It's somewhere else in the list then. */
  const moved = useRef<keyof typeof directions>(undefined)
  const [, update] = useState({})
  const read = () => readingOrder(editor.state.doc, editor.layout, page)
  const all = read()
  useLayoutEffect(() => {
    if (!moved.current) return
    const { from } = editor.state.selection
    const entry = list.current!.children[all.findIndex((reading) => reading.from === from)]
    const [same, other] = [`[data-direction=${moved.current}]:enabled`, 'button:enabled']
    const button = entry?.querySelector<HTMLElement>(same) ?? entry?.querySelector<HTMLElement>(other)
    button?.focus()
    moved.current = undefined
  })
  const move = (i: number, direction: keyof typeof directions) => {
    // Somebody may have typed since the list was made.
    const command = read()[i]?.[direction]
    if (!command) return
    editor.run(command)
    moved.current = direction
    update({})
  }
  const canMove = all.some(({ earlier, later }) => earlier ?? later)
  return (
    <div ref={part}>
      <p className="pte-explanation">
        {all.length === 0 ? 'There’s nothing to read on this page.' : 'This is what screen readers read here.'} They leave out
        headers and footers.{canMove && ' What has a place of its own on the page can be read earlier or later.'}
      </p>
      <ol ref={list} className="pte-reading">
        {all.map((reading, i) => (
          <Entry key={i} reading={reading} show={() => editor.show(read()[i] ?? reading)} move={(direction) => move(i, direction)} />
        ))}
      </ol>
    </div>
  )
}

const directions = {
  earlier: { label: 'Read it earlier', icon: 'previous' },
  later: { label: 'Read it later', icon: 'next' },
} as const

interface EntryProps {
  reading: Reading
  show: () => void
  move: (direction: keyof typeof directions) => void
}

function Entry({ reading, show, move }: EntryProps): ReactElement {
  const { kind, text, isSkipped, earlier, later } = reading
  const { name, icon } = kinds[kind]
  const missing = isSkipped ? 'Only decoration, so it isn’t read' : 'Nothing says what it is'
  return (
    <li className={isSkipped ? 'pte-skipped' : undefined}>
      <button type="button" className="pte-reading-text" title={text || undefined} onClick={show}>
        <Icon name={icon} />
        <span className="pte-only-read">{name}: </span>
        <span dir="auto" className={text ? undefined : 'pte-subject'}>
          {text || missing}
        </span>
      </button>
      {(earlier || later) &&
        (['earlier', 'later'] as const).map((direction) => (
          <Button
            key={direction}
            label={directions[direction].label}
            icon={directions[direction].icon}
            data-direction={direction}
            disabled={!reading[direction]}
            onClick={() => move(direction)}
          />
        ))}
    </li>
  )
}
