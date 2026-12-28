import { useContext, useId, useLayoutEffect, useRef, type ReactElement } from 'react'
import { nameKey, shortcuts } from '../editor/shortcuts.js'
import { Button, CurrentEditor } from './parts.js'

/** A window with everything that can be done with keys. */
export function Shortcuts({ onClose }: { onClose: () => void }): ReactElement {
  const id = useId()
  const editor = useContext(CurrentEditor)
  const dialog = useRef<HTMLDialogElement>(null)
  const list = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const wasInText = (document.activeElement as HTMLElement | null)?.isContentEditable
    const element = dialog.current!
    element.showModal()
    // The arrow keys scroll it then.
    list.current!.focus()
    return () => {
      element.close()
      if (wasInText) editor?.focus()
    }
  }, [])
  return (
    <dialog
      ref={dialog}
      className="pte-shortcuts"
      aria-labelledby={id}
      // In strict mode, React closes it and opens it again at the start. The browser only says so afterwards.
      onClose={({ currentTarget }) => currentTarget.open || onClose()}
      // What is around the window belongs to it, too. With `onClick`, screen readers would call all of it clickable.
      onMouseDown={(event) => {
        if (event.target !== event.currentTarget) return
        // Otherwise the browser takes the focus away from where it goes back to.
        event.preventDefault()
        onClose()
      }}
    >
      <div className="pte-shortcuts-top">
        <h2 id={id}>Keyboard shortcuts</h2>
        <Button icon="close" label="Close" onClick={onClose} />
      </div>
      <div ref={list} className="pte-shortcuts-list" tabIndex={0} role="region" aria-label="All shortcuts">
        {shortcuts.map(([group, entries], i) => (
          <section key={group}>
            <h3 id={`${id}-${i}`}>{group}</h3>
            <table aria-labelledby={`${id}-${i}`}>
              <tbody>
                {entries.map(([does, ...keys]) => (
                  <tr key={does}>
                    <th scope="row">{does}</th>
                    <td>
                      {keys.map((key, i) => (
                        <span key={key}>
                          {i > 0 && ' or '}
                          <Key name={key} />
                        </span>
                      ))}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        ))}
      </div>
    </dialog>
  )
}

function Key({ name }: { name: string }): ReactElement {
  const { shown, said } = nameKey(name)
  return (
    <>
      <kbd aria-hidden="true">{shown}</kbd>
      <span className="pte-only-read">{said}</span>
    </>
  )
}
