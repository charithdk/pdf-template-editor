import { useState, type ReactElement } from 'react'
import { numberLooks, removeNumbers, setNumberLook, setNumberOnFirst, type NumberLook, type NumberPlace } from '../editor/page-numbers.js'
import { moveFocus } from './focus.js'
import { Button, Check, useClose } from './parts.js'
import type { ToolProps } from './tools.js'

const places: [label: string, NumberPlace][] = [
  ['Top left', { kind: 'header', side: 'left' }],
  ['Top center', { kind: 'header', side: 'center' }],
  ['Top right', { kind: 'header', side: 'right' }],
  ['Bottom left', { kind: 'footer', side: 'left' }],
  ['Bottom center', { kind: 'footer', side: 'center' }],
  ['Bottom right', { kind: 'footer', side: 'right' }],
]

/** What page numbers look like and where they are. The window only closes once there's a place, which it could cover. */
export function PageNumbers({ editor, snapshot }: ToolProps): ReactElement {
  const close = useClose()
  const { pageNumbers: numbers, settings } = snapshot
  // These are for the first page number. After that, the document has them.
  const [look, setLook] = useState<NumberLook>(numbers?.look ?? 0)
  const [isOnFirst, setOnFirst] = useState(numbers?.isOnFirst ?? true)
  const current = numbers ?? { look, isOnFirst, place: undefined }
  const pickLook = (look: NumberLook) => {
    setLook(look)
    if (numbers) editor.run(setNumberLook(look))
  }
  const changeFirst = (isOnFirst: boolean) => {
    setOnFirst(isOnFirst)
    if (numbers) editor.runForPages(setNumberOnFirst(isOnFirst))
  }
  return (
    <div className="pte-form">
      <div className="pte-tiles pte-two" role="group" aria-label="What they look like" onKeyDown={(event) => moveFocus(event, 2)}>
        {numberLooks(settings.language).map((text, i) => (
          <Button key={i} lang={settings.language} isOn={i === current.look} onClick={() => pickLook(i as NumberLook)}>
            <bdi>{text}</bdi>
          </Button>
        ))}
      </div>
      <div className="pte-tiles pte-three" role="group" aria-label="Where they are" onKeyDown={(event) => moveFocus(event, 3)}>
        {places.map(([label, place]) => (
          <Button
            key={label}
            label={label}
            isOn={current.place?.kind === place.kind && current.place.side === place.side}
            onClick={() => {
              close()
              editor.placeNumbers(place, look, isOnFirst)
            }}
          >
            <PagePicture {...place} />
          </Button>
        ))}
      </div>
      <Check isOn={current.isOnFirst} onChange={changeFirst}>
        On the first page, too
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
