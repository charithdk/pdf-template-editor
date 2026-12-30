import {
  createContext,
  useContext,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type Context,
  type KeyboardEvent,
  type ReactElement,
  type ReactNode,
  type RefObject,
} from 'react'
import type { Editor } from '../editor/editor.js'
import { nameKey } from '../editor/shortcuts.js'
import { parse, toText, type Unit } from '../editor/units.js'
import { focusFirst, goRound, moveFocus } from './focus.js'
import { Icon, type IconName } from './icons.js'
import { fitTools } from './ToolRow.js'

export interface ButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  /** What the button does, if that isn't written on it. */
  label?: string
  /** A key that does the same, such as `Mod-b`. */
  shortcut?: string
  icon?: IconName
  /** For buttons that switch something on and off. */
  isOn?: boolean
}

/** A button that leaves the cursor in the text while it is pressed. A field that has to pass something on loses it. */
export function Button({ label, shortcut, icon, isOn, className = '', children, ...rest }: ButtonProps): ReactElement {
  const key = shortcut === undefined ? undefined : nameKey(shortcut)
  const title = [label, key && `(${key.shown})`].filter(Boolean).join(' ')
  return (
    <button
      type="button"
      className={`pte-button ${className}`}
      title={title || undefined}
      aria-label={label}
      // Otherwise, screen readers would say the name again together with the key.
      aria-description={rest.title === undefined ? key?.said : undefined}
      aria-pressed={isOn}
      onMouseDown={(event) => {
        if (!document.activeElement?.matches('[data-changed]')) event.preventDefault()
      }}
      {...rest}
    >
      {icon && <Icon name={icon} />}
      {children}
    </button>
  )
}

export function Separator(): ReactElement {
  return <span className="pte-separator" role="separator" aria-orientation="vertical" />
}

// Small windows

/** The editor that gets the focus back when a small window closes. */
export const CurrentEditor: Context<Editor | undefined> = createContext<Editor | undefined>(undefined)

const Closer = createContext(() => {})

/** Closes the small window that a component is in. */
export function useClose(): () => void {
  return useContext(Closer)
}

export interface DropdownProps extends ButtonProps {
  text?: ReactNode
  /** Whether there's nothing but a menu in its window. */
  isMenu?: boolean
  /** Opens it from elsewhere, such as with a shortcut. It opens whenever this is another object. */
  request?: object
  /** What opens below the button. It only exists while it's open. */
  children: ReactNode
}

/** A button that opens a small window below it. */
export function Dropdown({ text, isMenu, request, children, className = '', ...rest }: DropdownProps): ReactElement {
  const id = useId()
  const editor = useContext(CurrentEditor)
  const button = useRef<HTMLSpanElement>(null)
  const popover = useRef<HTMLDivElement>(null)
  // Another object each time it opens, because the browser may have closed the window and only says so a little later.
  const [opened, setOpened] = useState<object>()
  const isOpen = opened !== undefined
  // A click outside closes the window. If that click is on the button, it must not open it again.
  const wasOpen = useRef(false)

  useLayoutEffect(() => {
    if (request) setOpened(request)
  }, [request])
  useLayoutEffect(() => {
    const element = popover.current
    if (!opened || !element) return
    const wasInText = (document.activeElement as HTMLElement | null)?.isContentEditable
    // The browser would go back to the text too, but puts the cursor somewhere else for a moment. And it doesn't if the
    // focus is nowhere, such as after a click on a button in Safari.
    const handleClose = (event: Event) => {
      const { activeElement: active, body } = document
      const isClosing = (event as ToggleEvent).newState === 'closed'
      if (isClosing && wasInText && (active === body || element.contains(active))) editor?.focus()
    }
    const handleToggle = () => !element.matches(':popover-open') && setOpened(undefined)
    element.addEventListener('beforetoggle', handleClose)
    element.addEventListener('toggle', handleToggle)
    // The tools can have changed at the same time, and then the button is somewhere else once they all fit.
    const tools = button.current!.closest<HTMLElement>('.pte-tools')
    if (tools) fitTools(tools)
    element.showPopover()
    place(element, button.current!.firstElementChild!)
    focusFirst(element)
    return () => {
      element.removeEventListener('toggle', handleToggle)
      if (element.matches(':popover-open')) element.hidePopover()
      element.removeEventListener('beforetoggle', handleClose)
    }
  }, [opened])

  const close = () => setOpened(undefined)
  return (
    <>
      <span ref={button} className="pte-dropdown">
        <Button
          {...rest}
          id={id}
          className={`pte-dropdown-button ${className}`}
          aria-haspopup={isMenu ? 'menu' : 'dialog'}
          aria-expanded={isOpen}
          onPointerDown={() => (wasOpen.current = isOpen)}
          onClick={() => {
            setOpened(wasOpen.current ? undefined : {})
            wasOpen.current = false
          }}
        >
          {text}
          <span className="pte-arrow" />
        </Button>
      </span>
      <div
        ref={popover}
        className="pte-popover"
        tabIndex={-1}
        {...{ popover: 'auto' }}
        {...(!isMenu && { role: 'dialog', 'aria-labelledby': id })}
        onKeyDown={(event) => goRound(event, close)}
      >
        {isOpen && <Closer.Provider value={close}>{children}</Closer.Provider>}
      </div>
    </>
  )
}

/** Puts a window below a button, or above it if there's more room, and always inside of the browser window. */
function place(element: HTMLElement, button: Element): void {
  const [margin, distance] = [8, 4]
  const { left, top, bottom } = button.getBoundingClientRect()
  const { width, height } = element.getBoundingClientRect()
  const { clientWidth, clientHeight } = document.documentElement
  const below = clientHeight - bottom - distance - margin
  const above = top - distance - margin
  const isAbove = height > below && above > below
  const room = isAbove ? above : below
  Object.assign(element.style, {
    left: `${Math.max(margin, Math.min(left, clientWidth - width - margin))}px`,
    top: isAbove ? 'auto' : `${bottom + distance}px`,
    bottom: isAbove ? `${clientHeight - top + distance}px` : 'auto',
    maxHeight: `${room}px`,
  })
}

export function Menu({ label, children }: { label: string; children: ReactNode }): ReactElement {
  return (
    <div className="pte-menu" role="menu" aria-label={label} onKeyDown={(event) => moveFocus(event)}>
      {children}
    </div>
  )
}

export interface MenuItemProps extends Omit<ButtonProps, 'label' | 'shortcut'> {
  /** A few words more, in a paler colour. */
  hint?: string
  onPick: () => void
}

/** An entry of a menu. Picking it closes the menu. */
export function MenuItem({ hint, isOn, icon, onPick, children, ...rest }: MenuItemProps): ReactElement {
  const close = useClose()
  return (
    <button
      type="button"
      className="pte-button pte-menu-item"
      role={isOn === undefined ? 'menuitem' : 'menuitemradio'}
      aria-checked={isOn}
      onClick={() => {
        close()
        onPick()
      }}
      {...rest}
    >
      {icon && <Icon name={icon} />}
      <span>{children}</span>
      {hint && <span className="pte-hint">{hint}</span>}
    </button>
  )
}

// Fields

export interface FieldProps {
  label: string
  id: string
  problem?: string
  /** Something that belongs to the field and stands at the end of its label. */
  aside?: ReactNode
  children: ReactNode
}

export interface EntryNameProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  isOpen: boolean
  onToggle: () => void
}

/**
 * The name of an entry in a panel, which shows and hides its details. It stays where it is when people click on it, also if
 * the details of an entry above it go.
 */
export function EntryName({ isOpen, onToggle, ...rest }: EntryNameProps): ReactElement {
  const button = useRef<HTMLButtonElement>(null)
  const wanted = useRef<number>(undefined)
  const top = () => button.current!.getBoundingClientRect().top
  useLayoutEffect(() => {
    const panel = button.current!.closest('.pte-tab-content')
    if (panel && wanted.current !== undefined) panel.scrollTop += top() - wanted.current
    wanted.current = undefined
  }, [isOpen])
  return (
    <button
      ref={button}
      type="button"
      aria-expanded={isOpen}
      title={isOpen ? 'Hide details' : 'Show details'}
      onClick={() => {
        wanted.current = top()
        onToggle()
      }}
      {...rest}
    />
  )
}

/** The details of an entry in a panel, which scrolls until they can be seen. With another `kind`, others are there. */
export function Details({ kind, children }: { kind?: string; children: ReactNode }): ReactElement {
  const ref = useRef<HTMLDivElement>(null)
  useScrollTo(ref, kind)
  return (
    <div ref={ref} className="pte-details">
      {children}
    </div>
  )
}

/** Scrolls a panel until a new part of it can be seen, together with the name above it. */
export function useScrollTo(part: RefObject<HTMLElement | null>, kind?: string): void {
  useEffect(() => {
    const [element, panel] = [part.current, part.current?.closest('.pte-tab-content')]
    if (!element || !panel) return
    const [own, visible] = [element.getBoundingClientRect(), panel.getBoundingClientRect()]
    const distance = Math.min(own.bottom - visible.bottom + 8, own.top - visible.top - 48)
    if (distance > 0) panel.scrollTop += distance
  }, [kind])
}

export function Field({ label, id, problem, aside, children }: FieldProps): ReactElement {
  return (
    <div className={`pte-field ${aside ? 'pte-with-aside' : ''}`}>
      <label htmlFor={id}>{label}</label>
      {children}
      {aside && <div className="pte-field-aside">{aside}</div>}
      {problem && (
        <p id={`${id}-problem`} className="pte-problem" role="alert">
          {problem}
        </p>
      )}
    </div>
  )
}

interface DraftProps {
  value: string
  /** Says what is wrong with a value, or nothing if it is fine. */
  check?: (value: string) => string | undefined
  onCommit: (value: string) => void
}

/** What the user has typed so far. It's passed on when they leave the field or press Enter. */
function useDraft({ value, check, onCommit }: DraftProps) {
  const [draft, setDraft] = useState<string>()
  const [problem, setProblem] = useState<string>()
  const change = (text: string) => {
    setDraft(text)
    // If the message only went when people leave the field, what they click on would move away.
    setProblem(undefined)
  }
  const commit = (text = draft) => {
    if (text === undefined) return
    const found = text === value ? undefined : check?.(text)
    setProblem(found)
    if (found) return
    setDraft(undefined)
    if (text !== value) onCommit(text)
  }
  const reset = () => {
    setDraft(undefined)
    setProblem(undefined)
  }
  return { text: draft ?? value, problem, change, commit, reset, isChanged: draft !== undefined && draft !== value }
}

export interface TextFieldProps extends DraftProps {
  label: string
  placeholder?: string
  /** Puts the cursor here as soon as the field can be seen. */
  autoFocus?: boolean
  /** Lets people write several lines, and shows at least this many. */
  rows?: number
  /** Whether each line is an entry of a list. Then Enter starts a new line, and Escape doesn't take anything back. */
  isList?: boolean
  /** Inputs that people can add to the text, which are in braces there. */
  names?: string[]
  /** Adds one of them in another way than where the cursor is. */
  onAdd?: (name: string) => void
  /** The kind of field that browsers have for this, such as one with a calendar. */
  type?: 'text' | 'date' | 'datetime-local'
}

/**
 * A text field that passes its value on when the user leaves it or presses Enter. If it can have several lines,
 * Shift+Enter starts a new one.
 */
export function TextField(props: TextFieldProps): ReactElement {
  const { label, placeholder, autoFocus, rows, isList = false, names = [], onAdd, type = 'text', ...rest } = props
  const id = useId()
  const field = useRef<HTMLInputElement | HTMLTextAreaElement>(null)
  /** Where the cursor goes as soon as the new text is there. */
  const nextCursor = useRef<number>(undefined)
  const { text, problem, change, commit, reset, isChanged } = useDraft(rest)
  useLayoutEffect(() => {
    // In a small window, this is too early. React's own `autoFocus` tries it anyway, and then Safari takes the focus
    // from the text and gives it to nobody.
    if (autoFocus && field.current!.getClientRects().length > 0) field.current!.focus()
  }, [])
  useLayoutEffect(() => {
    if (nextCursor.current === undefined) return
    field.current!.focus()
    field.current!.setSelectionRange(nextCursor.current, nextCursor.current)
    nextCursor.current = undefined
  })
  /** Adds an input where the cursor is, or was before the click on the menu. */
  const addInput = (name: string) => {
    const place = field.current!.selectionEnd ?? text.length
    const [before, after] = [text.slice(0, place), text.slice(place)]
    const start = `${before}${/[\p{L}\p{N}\p{M}.,;:!?)}\]”’%]$/u.test(before) ? ' ' : ''}{${name}}`
    nextCursor.current = start.length
    commit(start + after)
  }
  const shared = {
    id,
    ref: (element: HTMLInputElement | HTMLTextAreaElement | null) => void (field.current = element),
    value: text,
    placeholder,
    // Arabic and Hebrew start at the right side.
    dir: 'auto',
    'data-autofocus': autoFocus || undefined,
    'data-changed': isChanged || undefined,
    'aria-invalid': problem !== undefined,
    'aria-describedby': problem && `${id}-problem`,
    onBlur: () => {
      // Half a date counts as none, but nobody wants that.
      const isUnfinished = field.current instanceof HTMLInputElement && field.current.validity.badInput
      if (isUnfinished) reset()
      else commit()
    },
  }
  const handleKey = (event: KeyboardEvent) => {
    if (event.key === 'Enter' && !isList && !(rows && event.shiftKey)) {
      event.preventDefault()
      commit()
    }
    if (event.key === 'Escape' && isChanged && !isList) {
      // The first press only takes back what was typed.
      event.preventDefault()
      event.stopPropagation()
      reset()
    }
  }
  const inputs = names.length > 0 && (
    <Dropdown isMenu className="pte-add-input" text="+ Input" aria-label={`Add an input from the data: ${label}`}>
      <Menu label="Inputs">
        {names.map((name) => (
          <MenuItem key={name} onPick={() => (onAdd ?? addInput)(name)}>
            {name}
          </MenuItem>
        ))}
      </Menu>
    </Dropdown>
  )
  return (
    <Field label={label} id={id} problem={problem} aside={inputs}>
      {rows ? (
        <textarea
          {...shared}
          className="pte-text-input"
          title={isList ? undefined : 'Shift+Enter starts a new line'}
          rows={Math.max(rows, Math.min(text.split('\n').length, 12))}
          onChange={(event) => change(event.currentTarget.value)}
          onKeyDown={handleKey}
        />
      ) : (
        <input
          {...shared}
          type={type}
          className="pte-text-input"
          onFocus={(event) => autoFocus && event.currentTarget.select()}
          onChange={(event) => change(event.currentTarget.value)}
          onKeyDown={handleKey}
        />
      )}
    </Field>
  )
}

export interface ValueInputProps {
  id?: string
  label?: string
  /** Undefined if what is selected has different ones. */
  value: number | undefined
  unit: Unit
  least?: number
  most?: number
  className?: string
  onCommit: (value: number) => void
  /** Runs after Enter. */
  onEnter?: () => void
}

/** A field for a number. The arrow keys make it larger or smaller. */
export function ValueInput(props: ValueInputProps): ReactElement {
  const { id, label, value, unit, least = 0, most = Infinity, className = '', onCommit, onEnter } = props
  const shown = value === undefined ? '' : toText(value, unit)
  const bounded = (value: number) => Math.max(least, Math.min(most, value))
  const { text, problem, change, commit, reset, isChanged } = useDraft({
    value: shown,
    check: (text) => (parse(text, unit) === undefined ? 'Write a number.' : undefined),
    onCommit: (text) => onCommit(bounded(parse(text, unit)!)),
  })
  const handleKey = (event: KeyboardEvent) => {
    const direction = { ArrowUp: 1, ArrowDown: -1 }[event.key]
    if (event.key === 'Enter') {
      event.preventDefault()
      commit()
      onEnter?.()
    } else if (event.key === 'Escape' && isChanged) {
      event.preventDefault()
      event.stopPropagation()
      reset()
    } else if (direction) {
      event.preventDefault()
      const current = (parse(text, unit) ?? 0) / unit.size
      // To the next multiple of the step.
      const steps = direction > 0 ? Math.floor(current / unit.step + 1.001) : Math.ceil(current / unit.step - 1.001)
      commit(toText(bounded(steps * unit.step * unit.size), unit))
    }
  }
  return (
    <span className={`pte-value ${className}`}>
      <input
        id={id}
        className="pte-text-input"
        inputMode="decimal"
        aria-label={label}
        aria-invalid={problem !== undefined}
        data-changed={isChanged || undefined}
        value={text}
        onFocus={(event) => event.currentTarget.select()}
        onChange={(event) => change(event.currentTarget.value)}
        onBlur={() => commit()}
        onKeyDown={handleKey}
      />
      {unit.name && <span className="pte-unit">{unit.name}</span>}
    </span>
  )
}

export function ValueField({ label, ...rest }: ValueInputProps & { label: string }): ReactElement {
  const id = useId()
  return (
    <Field label={label} id={id}>
      <ValueInput id={id} {...rest} />
    </Field>
  )
}

export interface ChoiceProps<T extends string> {
  label: string
  value: T | undefined
  options: readonly (readonly [value: T, label: string])[]
  disabled?: boolean
  title?: string
  onPick: (value: T) => void
}

/** A list to choose from. */
export function Choice<T extends string>({ label, value, options, onPick, ...rest }: ChoiceProps<T>): ReactElement {
  const id = useId()
  return (
    <Field label={label} id={id}>
      <select
        id={id}
        className="pte-select"
        value={value ?? ''}
        onChange={(event) => onPick(event.currentTarget.value as T)}
        {...rest}
      >
        {!options.some(([option]) => option === value) && (
          <option value={value ?? ''} disabled>
            {value ?? ''}
          </option>
        )}
        {options.map(([value, label]) => (
          <option key={value} value={value}>
            {label}
          </option>
        ))}
      </select>
    </Field>
  )
}

export interface CheckProps {
  isOn: boolean
  title?: string
  disabled?: boolean
  onChange: (isOn: boolean) => void
  children: ReactNode
}

export function Check({ isOn, title, disabled, onChange, children }: CheckProps): ReactElement {
  return (
    <label className="pte-check" title={title}>
      <input type="checkbox" checked={isOn} disabled={disabled} onChange={() => onChange(!isOn)} />
      {children}
    </label>
  )
}

export interface FileButtonProps extends ButtonProps {
  /** Which files can be chosen, such as `.ttf,.otf`. With an empty text, all of them. */
  accept: string
  /** Whether only one file can be chosen at a time. */
  single?: boolean
  onPick: (files: File[]) => void
}

/** A button that asks for files. */
export function FileButton({ accept, single = false, onPick, ...rest }: FileButtonProps): ReactElement {
  const input = useRef<HTMLInputElement>(null)
  return (
    <>
      <Button {...rest} onClick={() => input.current?.click()} />
      <input
        ref={input}
        type="file"
        hidden
        multiple={!single}
        accept={accept}
        aria-label={rest.label}
        onChange={(event) => {
          const files = [...(event.currentTarget.files ?? [])]
          // The same file can be chosen again.
          event.currentTarget.value = ''
          if (files.length > 0) onPick(files)
        }}
      />
    </>
  )
}
