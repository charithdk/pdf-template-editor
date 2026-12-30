import { useState, type ReactElement } from 'react'
import type { Command } from 'prosemirror-state'
import { setNumbering } from '../editor/document.js'
import {
  numberLooks,
  removeNumbers,
  setNumberLook,
  setNumberOnFirst,
  setNumbersMirrored,
  type NumberChoice,
  type NumberLook,
  type NumberPlace,
} from '../editor/page-numbers.js'
import { count } from '../editor/units.js'
import type { NumberKind } from '../types.js'
import { moveFocus } from './focus.js'
import { Button, Check, Choice, useClose, ValueField } from './parts.js'
import type { ToolProps } from './tools.js'

const places: [label: string, NumberPlace][] = [
  ['Top left', { kind: 'header', side: 'left' }],
  ['Top center', { kind: 'header', side: 'center' }],
  ['Top right', { kind: 'header', side: 'right' }],
  ['Bottom left', { kind: 'footer', side: 'left' }],
  ['Bottom center', { kind: 'footer', side: 'center' }],
  ['Bottom right', { kind: 'footer', side: 'right' }],
]

const formats: [NumberKind, label: string][] = [
  ['1', '1, 2, 3'],
  ['a', 'a, b, c'],
  ['A', 'A, B, C'],
  ['i', 'i, ii, iii'],
  ['I', 'I, II, III'],
]

/** What page numbers look like and where they are. The window only closes once there's a place, which it could cover. */
export function PageNumbers({ editor, snapshot }: ToolProps): ReactElement {
  const close = useClose()
  const { pageNumbers: numbers, settings, hasEvenPages } = snapshot
  const { format, start } = settings.pageNumbers
  // This is for the first page number. After that, the document says what they are like.
  const [first, setFirst] = useState<NumberChoice>({ look: 0, isOnFirst: true, isMirrored: hasEvenPages })
  const { look, isOnFirst, isMirrored } = numbers ?? first
  const current = numbers?.place
  const pickLook = (look: NumberLook) => (numbers ? editor.run(setNumberLook(look)) : setFirst({ ...first, look }))
  const change = (choice: Partial<NumberChoice>, command: Command) => {
    if (numbers) editor.runForPages(command)
    else setFirst({ ...first, ...choice })
  }
  return (
    <div className="pte-form">
      <div className="pte-tiles pte-two" role="group" aria-label="What they look like" onKeyDown={(event) => moveFocus(event, 2)}>
        {numberLooks(settings.language).map((text, i) => (
          <Button key={i} lang={settings.language} isOn={i === look} onClick={() => pickLook(i as NumberLook)}>
            <bdi>{text.replace('1', format)}</bdi>
          </Button>
        ))}
      </div>
      <div className="pte-columns">
        <Choice label="Number format" value={format} options={formats} onPick={(format) => editor.run(setNumbering({ format }))} />
        <ValueField
          label="Start at"
          value={start}
          unit={count}
          least={format === '1' ? 0 : 1}
          most={999_999}
          onCommit={(start) => editor.runForPages(setNumbering({ start: Math.round(start) }))}
        />
      </div>
      <div className="pte-tiles pte-three" role="group" aria-label="Where they are" onKeyDown={(event) => moveFocus(event, 3)}>
        {places.map(([label, place]) => (
          <Button
            key={label}
            label={label}
            isOn={current?.kind === place.kind && current.side === place.side}
            onClick={() => {
              close()
              editor.placeNumbers(place, { look, isOnFirst, isMirrored })
            }}
          >
            <PagePicture {...place} />
          </Button>
        ))}
      </div>
      <Check isOn={isOnFirst} onChange={(isOnFirst) => change({ isOnFirst }, setNumberOnFirst(isOnFirst))}>
        On the first page, too
      </Check>
      <Check
        isOn={isMirrored}
        title="For documents that are printed on both sides of the paper"
        disabled={numbers && (!current || current.side === 'center')}
        onChange={(isMirrored) => change({ isMirrored }, setNumbersMirrored(isMirrored))}
      >
        On even pages at the other side
      </Check>
      <Button
        icon="trash"
        className="pte-below"
        disabled={!numbers}
        onClick={() => {
          close()
          editor.runForPages(removeNumbers)
          editor.notify('Page numbers removed.')
          editor.focus()
        }}
      >
        Remove page numbers
      </Button>
    </div>
  )
}

/** A small page with some text, and a mark where the number is. */
function PagePicture({ kind, side }: NumberPlace): ReactElement {
  const x = { left: 7, center: 13, right: 19 }[side]
  return (
    <svg className="pte-icon" viewBox="0 0 32 40" width="32" height="40" aria-hidden="true">
      <path className="pte-faint" d="M7 13h18M7 17h18M7 21h18M7 25h18M7 29h9" />
      <path d="M3 2h26v36H3z" />
      <path className="pte-number-mark" d={`M${x} ${kind === 'header' ? 7 : 34}h6`} />
    </svg>
  )
}
