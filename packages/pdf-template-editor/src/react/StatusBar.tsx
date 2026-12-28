import { useEffect, type ReactElement } from 'react'
import { LEAST_ZOOM, MOST_ZOOM, type Zoom } from '../editor/pages.js'
import { Button, Dropdown, Menu, MenuItem, Separator } from './parts.js'
import type { ToolProps } from './tools.js'

const zooms: [Zoom, label: string][] = [
  ['width', 'Page width'],
  ['page', 'Whole page'],
  ...[0.5, 0.75, 1, 1.25, 1.5, 2, 3].map((zoom): [Zoom, string] => [zoom, `${zoom * 100}%`]),
]

/** How long a message can be read, in milliseconds. */
const NOTICE_TIME = 12_000

/** What is on the screen, and how large. */
export function StatusBar({ editor, snapshot, onHelp }: ToolProps & { onHelp: () => void }): ReactElement {
  const { page, pageCount, zoom, zoomChoice, notice, isBusy } = snapshot
  const percentage = `${Math.round(zoom * 100)}%`
  useEffect(() => {
    if (!notice) return
    const timer = setTimeout(() => editor.notify(undefined), NOTICE_TIME)
    return () => clearTimeout(timer)
  }, [editor, notice])
  const step = (direction: 1 | -1) => {
    // To the next multiple of 10%.
    const steps = direction > 0 ? Math.floor(zoom * 10 + 1.01) : Math.ceil(zoom * 10 - 1.01)
    editor.setZoom(steps / 10)
  }
  return (
    <div className="pte-status" role="group" aria-label="Status bar">
      <span className="pte-page-number">
        Page {page + 1} of {pageCount}
      </span>
      <span className="pte-notice">
        {/* The editor itself tells screen readers its messages, together with what else has changed. */}
        {notice}
        <span role="status">{!notice && isBusy && 'Loading…'}</span>
      </span>
      {notice && <Button icon="close" label="Hide this message" onClick={() => editor.notify(undefined)} />}
      <Button icon="keyboard" label="Keyboard shortcuts" shortcut="F1" onClick={onHelp} />
      <Separator />
      <Button icon="minus" label="Zoom out" disabled={zoom <= LEAST_ZOOM} onClick={() => step(-1)} />
      <Dropdown isMenu title="Zoom" className="pte-zoom" text={percentage} aria-label={`Zoom: ${percentage}`}>
        <Menu label="Zoom">
          {zooms.map(([choice, label]) => (
            <MenuItem
              key={choice}
              isOn={choice === zoomChoice || (zoomChoice === 'auto' && choice === zoom)}
              onPick={() => {
                editor.setZoom(choice)
                editor.focus()
              }}
            >
              {label}
            </MenuItem>
          ))}
        </Menu>
      </Dropdown>
      <Button icon="plus" label="Zoom in" disabled={zoom >= MOST_ZOOM} onClick={() => step(1)} />
    </div>
  )
}
