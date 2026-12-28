import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactElement } from 'react'
import type { Query } from '../editor/find.js'
import { isMac } from '../editor/keys.js'
import { focus } from './focus.js'
import { Button } from './parts.js'
import type { ToolProps } from './tools.js'

interface FindBarProps extends ToolProps {
  /** Whether it was opened for replacing. Each time it's asked for, this is another object. */
  request: { withReplace: boolean }
  onClose: () => void
}

/** The selected text, if it could be what somebody wants to find. */
function selectedText({ editor }: Pick<ToolProps, 'editor'>): string {
  const { doc, selection } = editor.state
  const { $from, $to, from, to } = selection
  const isShort = $from.sameParent($to) && to - from < 100
  return isShort ? doc.textBetween(from, to) : ''
}

/** Finds and replaces text. */
export function FindBar({ editor, snapshot, request, onClose }: FindBarProps): ReactElement {
  const field = useRef<HTMLInputElement>(null)
  const replacementField = useRef<HTMLInputElement>(null)
  /** Whether the text in the field is about to change to what is selected on the page. */
  const isFilled = useRef(false)
  const [query, setQuery] = useState<Query>({ text: '', matchCase: false, wholeWords: false })
  const [replacement, setReplacement] = useState('')
  const [withReplace, setWithReplace] = useState(request.withReplace)
  /** Changes whenever somebody wants to go on to the field for the other text. */
  const [replacing, setReplacing] = useState(0)
  const { count = 0, current } = snapshot.find ?? {}

  const search = (change: Partial<Query>) => {
    const next = { ...query, ...change }
    setQuery(next)
    editor.find(next.text ? next : undefined)
  }
  // Before the browser goes on, because the next letter that is typed has to go into the field already.
  useLayoutEffect(() => {
    setWithReplace(request.withReplace)
    const text = selectedText({ editor })
    if (text && text !== query.text) {
      isFilled.current = true
      search({ text })
    }
    focus(field.current!)
  }, [request])
  useLayoutEffect(() => {
    if (replacing > 0) focus(replacementField.current!)
  }, [replacing])
  // What people type next replaces the text, also if they are quick.
  useLayoutEffect(() => {
    if (isFilled.current) field.current?.select()
    isFilled.current = false
  }, [query])
  useEffect(() => () => editor.find(undefined), [editor])

  const startReplacing = () => {
    setWithReplace(true)
    setReplacing(replacing + 1)
  }
  const handleKey = (event: KeyboardEvent) => {
    const { key, code, altKey } = event
    const isMod = isMac ? event.metaKey : event.ctrlKey
    // Keyboards for other scripts have no such letters, and with Option, Macs type something else.
    const letter = isMod && (/^[a-z]$/i.test(key) ? key : code.replace('Key', '')).toLowerCase()
    if (key === 'Escape') onClose()
    else if (letter === 'h' || (letter === 'f' && altKey)) startReplacing()
    else if (letter === 'f') focus(field.current!)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  const isMissing = query.text !== '' && count === 0
  return (
    <div className="pte-find" role="search" aria-label="Find and replace" onKeyDown={handleKey}>
      <div className="pte-find-row">
        <input
          ref={field}
          className="pte-text-input"
          aria-label="Find"
          placeholder="Find"
          dir="auto"
          aria-invalid={isMissing}
          value={query.text}
          onChange={(event) => search({ text: event.currentTarget.value })}
          onKeyDown={(event) => {
            if (event.key !== 'Enter') return
            event.preventDefault()
            editor.findNext(event.shiftKey ? -1 : 1)
          }}
        />
        <span className="pte-find-count">
          {isMissing ? 'Not found' : query.text && `${current === undefined ? '–' : current + 1} of ${count}`}
        </span>
        <Button icon="previous" label="Previous" disabled={count === 0} onClick={() => editor.findNext(-1)} />
        <Button icon="next" label="Next" disabled={count === 0} onClick={() => editor.findNext(1)} />
        <Button
          icon="matchCase"
          label="Match case"
          isOn={query.matchCase}
          onClick={() => search({ matchCase: !query.matchCase })}
        />
        <Button
          icon="wholeWords"
          label="Whole words"
          isOn={query.wholeWords}
          onClick={() => search({ wholeWords: !query.wholeWords })}
        />
        <Button icon="close" label="Close" onClick={onClose} />
      </div>
      {withReplace ? (
        <div className="pte-find-row">
          <input
            ref={replacementField}
            className="pte-text-input"
            aria-label="Replace with"
            placeholder="Replace with"
            dir="auto"
            value={replacement}
            onChange={(event) => setReplacement(event.currentTarget.value)}
            onKeyDown={(event) => {
              if (event.key !== 'Enter') return
              event.preventDefault()
              editor.replace(replacement)
            }}
          />
          <Button disabled={count === 0} onClick={() => editor.replace(replacement)}>
            Replace
          </Button>
          <Button disabled={count === 0} onClick={() => void editor.replaceAll(replacement)}>
            Replace all
          </Button>
        </div>
      ) : (
        <Button shortcut={isMac ? 'Mod-Alt-f' : 'Mod-h'} onClick={startReplacing}>
          Replace…
        </Button>
      )}
    </div>
  )
}
