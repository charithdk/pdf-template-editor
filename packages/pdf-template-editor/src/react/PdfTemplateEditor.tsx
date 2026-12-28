import {
  useEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type CSSProperties,
  type KeyboardEvent,
  type ReactElement,
  type RefObject,
} from 'react'
import { Editor } from '../editor/editor.js'
import { isMac } from '../editor/keys.js'
import type { Snapshot } from '../editor/snapshot.js'
import { PdfTemplateError } from '../error.js'
import { createTemplate, type PdfTemplate } from '../template.js'
import { FindBar } from './FindBar.js'
import { goToPart, goToTools, keepFocus } from './focus.js'
import { Panel } from './Panel.js'
import { Button, CurrentEditor } from './parts.js'
import { Shortcuts } from './Shortcuts.js'
import { StatusBar } from './StatusBar.js'
import { Toolbar } from './Toolbar.js'

export interface PdfTemplateEditorProps {
  /** The template to edit. Without one, the editor starts with an empty page. */
  template?: PdfTemplate
  /** Gets a new template after every change. */
  onChange?: (template: PdfTemplate) => void
  className?: string
  style?: CSSProperties
}

/** A Word-like editor for PDF templates. It fills the element around it, so that needs a height. */
export function PdfTemplateEditor({ template, onChange, className = '', style }: PdfTemplateEditorProps): ReactElement {
  const scroller = useRef<HTMLDivElement>(null)
  const { editor, problem, open, setProblem } = useEditor(scroller, template, onChange)
  /** The editor in which the message about a signature has been closed. */
  const [unsigned, setUnsigned] = useState<Editor>()

  const snapshot = useSyncExternalStore(editor?.subscribe ?? noStore, editor?.getSnapshot ?? noSnapshot, noSnapshot)
  const [search, setSearch] = useState<{ withReplace: boolean }>()
  const [hasShortcuts, showShortcuts] = useState(false)
  const question = snapshot?.question
  const [answered, setAnswered] = useState(question)
  // Not in an effect, because the next letter that is typed has to go into the search field already.
  if (question !== answered) {
    setAnswered(question)
    const { about } = question ?? {}
    if (about === 'find' || about === 'replace') setSearch({ withReplace: about === 'replace' })
  }
  const root = useRef<HTMLDivElement>(null)
  /** The keys that work everywhere, such as those that lead from one part of the editor to another. */
  const handleKey = (event: KeyboardEvent) => {
    const { key, code, altKey, ctrlKey, metaKey, shiftKey, defaultPrevented } = event
    const target = event.target as Element
    if (!editor || defaultPrevented || target.closest('.pte-shortcuts')) return
    // The browser itself closes small windows, and goes back to where the focus was before.
    const isElsewhere = !scroller.current!.contains(target) && !target.closest('.pte-popover')
    // On a Mac, this types a letter.
    const isOther = !isMac && altKey && !ctrlKey && !metaKey && !shiftKey && code === 'Digit0'
    if (key === 'F1' || isOther) showShortcuts(true)
    else if (key === 'F10' && altKey) goToTools(root.current!)
    else if (key === 'F6' && (isMac ? metaKey : ctrlKey)) goToPart(root.current!, shiftKey ? -1 : 1, goToText)
    else if (key === 'Escape' && isElsewhere) editor.focus()
    else if (!isElsewhere || !editor.pressOutside(event.nativeEvent, target.matches('input, textarea'))) return
    event.preventDefault()
  }
  const goToText = () => editor?.focus()
  return (
    <CurrentEditor.Provider value={editor}>
      <div
        ref={root}
        className={`pte-root ${className}`}
        // Its own texts are in English, whatever language the app around it is in.
        lang="en"
        dir="ltr"
        style={style}
        onKeyDown={handleKey}
        onClickCapture={() => keepFocus(root.current!, goToText)}
      >
        {editor && snapshot ? (
          <Toolbar editor={editor} snapshot={snapshot} onFind={() => setSearch({ withReplace: false })} />
        ) : (
          <div className="pte-toolbar" />
        )}
        <div className="pte-main">
          <div className="pte-text-area">
            {editor?.isSigned && editor !== unsigned && (
              <div className="pte-banner" role="status">
                <p>
                  This PDF is signed. The signature only counts for the file as it is, so PDFs that you make with this
                  template don’t have it.
                </p>
                <Button icon="close" label="Hide this message" onClick={() => setUnsigned(editor)} />
              </div>
            )}
            <div
              ref={scroller}
              className="pte-scroller"
              // In Firefox, Tab stops at everything that can be scrolled. From the tools, it has to lead to the text.
              onFocus={({ target, currentTarget, relatedTarget }) => {
                if (target === currentTarget && !currentTarget.contains(relatedTarget)) goToText()
              }}
            />
            {editor && snapshot && search && (
              <FindBar
                editor={editor}
                snapshot={snapshot}
                request={search}
                onClose={() => {
                  setSearch(undefined)
                  editor.focus()
                }}
              />
            )}
            {editor && snapshot ? (
              <StatusBar editor={editor} snapshot={snapshot} onHelp={() => showShortcuts(true)} />
            ) : (
              <div className="pte-status" />
            )}
          </div>
          <Panel tools={editor && snapshot && { editor, snapshot }} />
          {problem !== undefined && (
            <Failure title="This template can’t be opened." error={problem} onRetry={open} />
          )}
          {editor && snapshot?.failure !== undefined && (
            <Failure
              title="Something went wrong, and the last change wasn’t applied."
              error={snapshot.failure}
              onRetry={() => void editor.restart().catch(setProblem)}
            />
          )}
        </div>
        {hasShortcuts && <Shortcuts onClose={() => showShortcuts(false)} />}
      </div>
    </CurrentEditor.Provider>
  )
}

const noStore = () => () => {}
const noSnapshot = (): Snapshot | undefined => undefined

interface OpenedEditor {
  /** Not there while a template is being opened. */
  editor: Editor | undefined
  /** Why the template can't be opened. */
  problem: unknown
  setProblem: (problem: unknown) => void
  /** Tries again. */
  open: () => void
}

/**
 * Has an editor for the template. No function in here may use the current one: editors keep some of these functions, and
 * then each would keep the one before it in memory.
 */
function useEditor(
  scroller: RefObject<HTMLDivElement | null>,
  template: PdfTemplate | undefined,
  onChange: ((template: PdfTemplate) => void) | undefined,
): OpenedEditor {
  const [editor, setEditor] = useState<Editor>()
  const [problem, setProblem] = useState<unknown>()
  const [attempt, setAttempt] = useState(0)
  const { source, emitted } = useOpenedTemplate(template)

  const report = useRef(onChange)
  useEffect(() => {
    report.current = onChange
  })

  useEffect(() => {
    let isCurrent = true
    let opened: Editor | undefined
    const start = async () => {
      const document = source ?? (await createTemplate())
      if (!isCurrent) return
      const editor = await Editor.open(document, scroller.current!, (changed) => {
        emitted.add(changed)
        emitted.latest = changed
        report.current?.(changed)
      })
      if (!isCurrent) return editor.destroy()
      opened = editor
      setEditor(editor)
    }
    setProblem(undefined)
    start().catch((error: unknown) => {
      console.error(error)
      if (isCurrent) setProblem(error)
    })
    return () => {
      isCurrent = false
      opened?.destroy()
      setEditor(undefined)
    }
  }, [scroller, source, emitted, attempt])

  return { editor, problem, setProblem, open: () => setAttempt((attempt) => attempt + 1) }
}

/** The templates that an editor has made. */
class Emitted extends WeakSet<PdfTemplate> {
  latest: PdfTemplate | undefined
}

/**
 * Decides which template to open. The editor's own latest one, which comes back through the props after each change, is
 * already open. An older one may only be late, so it is opened if it stays: then the app went back to it on purpose.
 */
function useOpenedTemplate(template: PdfTemplate | undefined): { source: PdfTemplate | undefined; emitted: Emitted } {
  const [opened, setOpened] = useState(() => ({ source: template, emitted: new Emitted() }))
  useEffect(() => {
    const { source, emitted } = opened
    if (template === (emitted.latest ?? source)) return
    const open = () => setOpened({ source: template, emitted: new Emitted() })
    if (!template || !(emitted.has(template) || template === source)) return open()
    const timer = setTimeout(open, 300)
    return () => clearTimeout(timer)
  }, [template, opened])
  return opened
}

function Failure({ title, error, onRetry }: { title: string; error: unknown; onRetry: () => void }): ReactElement {
  const problems = error instanceof PdfTemplateError ? error.problems : []
  return (
    <div className="pte-failure" role="alert">
      <h2>{title}</h2>
      {problems.length === 0 && error instanceof Error && <p>{error.message}</p>}
      <ul>
        {problems.map(({ path, message }) => (
          <li key={path + message}>{message}</li>
        ))}
      </ul>
      <Button className="pte-primary" onClick={onRetry}>
        Try again
      </Button>
    </div>
  )
}
