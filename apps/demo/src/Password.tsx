import { useEffect, useRef, useState } from 'react'

interface PasswordProps {
  /** Why it's needed. */
  message: string
  onPassword: (password: string) => Promise<void>
  onCancel: () => void
}

/** Asks for the password of a locked PDF. */
export function Password({ message, onPassword, onCancel }: PasswordProps) {
  const dialog = useRef<HTMLDialogElement>(null)
  const field = useRef<HTMLInputElement>(null)
  const [password, setPassword] = useState('')
  useEffect(() => dialog.current!.showModal(), [])
  return (
    <dialog ref={dialog} aria-labelledby="password-title" onClose={onCancel}>
      <form
        onSubmit={async (event) => {
          event.preventDefault()
          await onPassword(password)
          // After a wrong one, the next can be typed at once.
          field.current?.select()
        }}
      >
        <h2 id="password-title">Locked PDF</h2>
        <p role="alert">{message}</p>
        <div className="field">
          <label htmlFor="password">Password</label>
          <input
            ref={field}
            id="password"
            type="password"
            autoComplete="off"
            value={password}
            onChange={(event) => setPassword(event.currentTarget.value)}
          />
        </div>
        <div className="actions">
          <button type="button" onClick={onCancel}>
            Cancel
          </button>
          <button className="primary" disabled={!password}>
            Open
          </button>
        </div>
      </form>
    </dialog>
  )
}
