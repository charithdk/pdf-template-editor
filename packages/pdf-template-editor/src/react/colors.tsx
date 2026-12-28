import { useEffect, useId, useRef, type ReactElement } from 'react'
import { HUES, nameOfColor, palette } from '../editor/palette.js'
import { moveFocus } from './focus.js'
import { Button, Dropdown, useClose, type DropdownProps } from './parts.js'

interface ColorMenuProps {
  /** Undefined if what is selected has different ones, and null for none. */
  value: string | null | undefined
  /** What having no colour is called, if that's possible. */
  none?: string
  /** Colours that are used in the document already. */
  used: () => string[]
  onPick: (color: string | null) => void
}

export interface ColorButtonProps extends ColorMenuProps, Omit<DropdownProps, 'children' | 'value'> {}

/** A button that shows a colour and lets people choose another one. */
export function ColorButton({ value, none, used, onPick, ...rest }: ColorButtonProps): ReactElement {
  const style = value ? { background: value } : undefined
  return (
    <Dropdown {...rest} className="pte-color-button" text={<span className="pte-color-bar" style={style} />}>
      <ColorMenu value={value} none={none} used={used} onPick={onPick} />
    </Dropdown>
  )
}

function ColorMenu({ value, none, used, onPick }: ColorMenuProps): ReactElement {
  const id = useId()
  const close = useClose()
  const known = useRef<string[]>(undefined)
  known.current ??= used().filter((color) => !palette.some((entry) => entry.color === color))
  const pick = (color: string | null) => {
    close()
    onPick(color)
  }
  const swatch = (color: string) => (
    <button
      key={color}
      type="button"
      className="pte-swatch"
      style={{ background: color }}
      title={nameOfColor(color)}
      aria-label={nameOfColor(color)}
      aria-pressed={value === color}
      onClick={() => pick(color)}
    />
  )
  return (
    <div className="pte-colors">
      {none && (
        <Button isOn={value === null} onClick={() => pick(null)}>
          {none}
        </Button>
      )}
      <div className="pte-swatches" role="group" aria-label="Colours" onKeyDown={(event) => moveFocus(event, HUES)}>
        {palette.map(({ color }) => swatch(color))}
      </div>
      {known.current.length > 0 && (
        <>
          <p id={id}>In this document</p>
          <div className="pte-swatches" role="group" aria-labelledby={id} onKeyDown={(event) => moveFocus(event, HUES)}>
            {known.current.map(swatch)}
          </div>
        </>
      )}
      <OtherColor value={value ?? '#000000'} onPick={pick} />
    </div>
  )
}

/** The colour picker of the browser. */
function OtherColor({ value, onPick }: { value: string; onPick: (color: string) => void }): ReactElement {
  const input = useRef<HTMLInputElement>(null)
  const pick = useRef(onPick)
  useEffect(() => {
    pick.current = onPick
  })
  useEffect(() => {
    // React's `onChange` runs for every colour that the mouse passes over. This one only runs for the final choice.
    const element = input.current!
    const handleChange = () => pick.current(element.value.toUpperCase())
    element.addEventListener('change', handleChange)
    return () => element.removeEventListener('change', handleChange)
  }, [])
  return (
    <label className="pte-button pte-other-color">
      <input ref={input} type="color" defaultValue={value} />
      Another colour…
    </label>
  )
}

/** All colours that are written somewhere in a document. */
export function colorsIn(document: unknown): string[] {
  const colors = JSON.stringify(document).match(/"#[\da-f]{6}"/gi) ?? []
  return [...new Set(colors.map((color) => color.slice(1, -1).toUpperCase()))]
}
