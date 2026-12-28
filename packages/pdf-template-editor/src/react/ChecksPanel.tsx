import { useEffect, useLayoutEffect, useRef, useState, useSyncExternalStore, type ReactElement } from 'react'
import { NAMELESS, type CheckResult, type FoundProblem } from '../editor/checks.js'
import { setDetail } from '../editor/details.js'
import type { Editor } from '../editor/editor.js'
import { optionProblem, setLabel, setOption } from '../editor/fields.js'
import { listsAround, namesForText } from '../editor/inputs.js'
import type { NodeAt } from '../editor/places.js'
import * as repairs from '../editor/repairs.js'
import { changeSettings, changeStyle } from '../editor/styles.js'
import { smallestHeading } from '../editor/tables.js'
import type { FieldKind, Standard, Words } from '../types.js'
import { fieldTexts } from './FieldTools.js'
import { Icon } from './icons.js'
import { descriptions } from './ObjectTools.js'
import { Button, Check, Details, EntryName, FileButton, TextField } from './parts.js'
import { ReadingOrder } from './ReadingOrder.js'
import type { ToolProps } from './tools.js'
import { WordsField } from './WordsField.js'

/** What stands in the way of a PDF that everybody can read, and what helps against it. */
export function ChecksPanel({ editor, snapshot }: ToolProps): ReactElement {
  const { checks } = editor
  const result = useSyncExternalStore(checks.subscribe, checks.getSnapshot, checks.getSnapshot)
  // Pages of existing PDFs aren't a mistake that somebody could repair.
  const problems = result?.problems.filter(({ code }) => code !== EXISTING) ?? []
  const [opened, setOpened] = useState<number>()
  const root = useRef<HTMLDivElement>(null)
  const status = useRef<HTMLParagraphElement>(null)
  const lastPlace = useRef(0)
  const focused = useRef<Element>(undefined)
  const place = problems.findIndex(({ id }) => id === opened)
  if (place >= 0) lastPlace.current = place
  useLayoutEffect(() => {
    // What is repaired goes away. If it had the focus, that goes to what comes next.
    const { current } = focused
    if (!current || current.isConnected) return
    focused.current = undefined
    if (document.activeElement !== document.body) return
    const names = root.current!.querySelectorAll<HTMLElement>('.pte-found-name')
    const next = names[Math.min(lastPlace.current, names.length - 1)] ?? status.current!
    next.focus()
  })
  const found = result ? summary(result, problems.length) : 'Checking…'
  useEffect(() => {
    // What has the focus is read anyway.
    if (document.activeElement !== status.current) editor.say('checks', found)
  }, [editor, found])
  return (
    <div
      ref={root}
      className="pte-checks"
      onFocus={(event) => (focused.current = event.target)}
      onBlur={() => (focused.current = undefined)}
    >
      {result && !result.hasFailed && <Standards result={result} />}
      <p ref={status} className="pte-found-count" tabIndex={-1}>
        {found}
      </p>
      {groups.map(({ name, includes }) => {
        const found = problems.filter(includes)
        if (found.length === 0) return null
        return (
          <section key={name}>
            <h2>{name}</h2>
            <ul className="pte-inputs">
              {found.map((problem) => (
                <Problem
                  key={problem.id}
                  editor={editor}
                  snapshot={snapshot}
                  problem={problem}
                  isOpen={problem.id === opened}
                  onToggle={(isOpen) => setOpened(isOpen ? problem.id : undefined)}
                />
              ))}
            </ul>
          </section>
        )
      })}
      {result && !result.hasFailed && (
        <p className="pte-explanation pte-found-hint">
          No program can tell whether a description says the right thing, or whether something that looks like a heading is one.
        </p>
      )}
      <ReadingOrder editor={editor} snapshot={snapshot} />
    </div>
  )
}

/** The code for pages of existing PDFs. */
const EXISTING = 'existing-pages'

const isMistake = ({ level, standards }: FoundProblem) => level === 'error' && standards.length === 0

const groups: { name: string; includes: (problem: FoundProblem) => boolean }[] = [
  { name: 'Has to be repaired', includes: isMistake },
  { name: 'Missing for screen readers', includes: ({ level, standards }) => level === 'error' && standards.length > 0 },
  { name: 'Missing with some data', includes: ({ level, standards }) => level === 'warning' && standards.length > 0 },
  { name: 'Could be better', includes: ({ level, standards }) => level === 'warning' && standards.length === 0 },
]

function summary({ hasFailed }: CheckResult, count: number): string {
  if (hasFailed) return 'The template couldn’t be checked.'
  return count === 0 ? 'There’s nothing to repair.' : count === 1 ? 'There’s one thing to look at.' : `There are ${count} things to look at.`
}

const kindsOfPdf: { name: string; standards: Standard[] }[] = [
  { name: 'For archives (PDF/A)', standards: ['PDF/A-3a', 'PDF/A-4', 'PDF/A-4f'] },
  { name: 'For screen readers (PDF/UA)', standards: ['PDF/UA-1', 'PDF/UA-2'] },
]

/** Which kinds of PDFs the template can make. */
function Standards({ result: { standards, problems } }: { result: CheckResult }): ReactElement {
  const describe = (kind: Standard[]): string => {
    const missing = problems.filter((problem) => problem.standards.some((standard) => kind.includes(standard)))
    if (standards.some((standard) => kind.includes(standard))) return missing.length > 0 ? 'Possible, but not with all data' : 'Possible'
    if (problems.some(isMistake)) return 'Not before the template is repaired'
    if (missing.some(({ code }) => code === EXISTING)) return 'Not with pages of an existing PDF'
    const count = missing.filter(({ level }) => level === 'error').length
    return count === 1 ? 'One thing is missing' : `${count} things are missing`
  }
  return (
    <ul className="pte-standards">
      {kindsOfPdf.map(({ name, standards: kind }) => {
        const isPossible = kind.some((standard) => standards.includes(standard))
        return (
          <li key={name} title={kind.join(', ')}>
            {isPossible ? <Icon name="done" className="pte-done" /> : <Icon name="close" className="pte-error" />}
            <span>{name}</span>
            <span className="pte-subject">{describe(kind)}</span>
          </li>
        )
      })}
    </ul>
  )
}

/** What is wrong, in a few words. The second text is for what is only so with some data. */
const titles: Record<string, string | [always: string, sometimes: string]> = {
  'missing-title': ['No title', 'The title can be empty'],
  'missing-description': ['No description', 'The description can be empty'],
  'missing-label': ['No label', 'The label can be empty'],
  [NAMELESS]: 'An answer without a name',
  'missing-table-heading': 'Table without headings',
  'missing-headings': 'No headings',
  'missing-letter': 'Letters that no font has',
  'missing-file': 'A file is missing',
  'low-contrast': 'Hard to read',
  'hard-to-scan': 'Hard to scan',
  'private-sign': 'Signs without a meaning',
  'bad-barcode': 'A barcode that doesn’t work',
  'bad-value': 'A value that doesn’t fit',
  'bad-image': 'Damaged image',
  'too-long': 'Longer than a page',
}

function titleOf({ code, level }: FoundProblem): string {
  const title = titles[code] ?? 'A mistake in the template'
  return typeof title === 'string' ? title : title[level === 'error' ? 0 : 1]
}

/** Why something is needed, if there are better words than those for programmers. */
const reasons: Record<string, string> = {
  'missing-title': 'Screen readers say it first, and programs show it at the top of the window.',
  'missing-description': 'Screen readers read a description instead of the image.',
  'missing-label': 'People who can’t see the page need a few words about what goes in here.',
}

function explain({ code, level, message }: FoundProblem): string {
  const reason = level === 'error' ? reasons[code] : undefined
  return reason ?? `${message.replace(/"([^"]*)"/g, '“$1”').replaceAll("'", '’')}.`
}

interface ProblemProps extends ToolProps {
  problem: FoundProblem
}

interface ProblemItemProps extends ProblemProps {
  isOpen: boolean
  onToggle: (isOpen: boolean) => void
}

function Problem({ isOpen, onToggle, ...props }: ProblemItemProps): ReactElement {
  const { editor, problem } = props
  const { id, level, subject } = problem
  return (
    <li>
      <EntryName
        className="pte-found-name"
        isOpen={isOpen}
        onToggle={() => {
          onToggle(!isOpen)
          if (!isOpen) editor.checks.show(id)
        }}
      >
        <Icon name={level} className={`pte-${level}`} />
        <span>
          {titleOf(problem)}
          {subject && (
            <span dir="auto" className="pte-subject">
              {subject.text}
            </span>
          )}
        </span>
        {subject?.image && (
          <img src={editor.files.addressOf(subject.image)} alt="" onError={({ currentTarget }) => (currentTarget.hidden = true)} />
        )}
      </EntryName>
      {isOpen && <ProblemDetails {...props} />}
    </li>
  )
}

function ProblemDetails(props: ProblemProps): ReactElement {
  const { editor, problem } = props
  const { id, places } = problem
  const [index, setIndex] = useState(0)
  const shown = index % Math.max(1, places)
  const showNext = () => {
    setIndex(shown + 1)
    editor.checks.show(id, shown + 1)
  }
  return (
    <Details>
      <p className="pte-explanation">{explain(problem)}</p>
      <Repairs {...props} place={editor.checks.placeOf(id, shown)} show={() => editor.checks.show(id, shown)} />
      {places > 1 && (
        <Button onClick={showNext}>
          Next place ({shown + 1} of {places})
        </Button>
      )}
    </Details>
  )
}

interface RepairProps extends ProblemProps {
  /** Where the problem is, if that is still there. */
  place: NodeAt | undefined
  /** Selects that place. */
  show: () => void
}

/** What helps against a problem, if the editor can do something. */
function Repairs(props: RepairProps): ReactElement | null {
  const { editor, snapshot, problem, place } = props
  const { checks } = editor
  const { id, code, level, style, suggestedColor } = problem
  const { settings } = snapshot
  if (code === 'missing-title') {
    const { title, details } = settings
    if (level === 'error') {
      return <TextField label="Title" value={title} onCommit={(title) => checks.repair(changeSettings(() => ({ title })))} />
    }
    const names = namesForText(settings.inputs, [])
    return (
      <>
        <WordsField
          editor={editor}
          label="Title of each PDF"
          names={names}
          value={details.title}
          onCommit={(words) => checks.repair(setDetail('title', words))}
        />
        <RequiredInputs {...props} words={details.title} />
      </>
    )
  }
  if (code === 'low-contrast' && suggestedColor) {
    const change = style ? changeStyle(style, { color: suggestedColor }) : repairs.recolor(checks.spansOf(id), suggestedColor)
    return (
      <Button onClick={() => checks.repair(change)}>
        <span className="pte-swatch" style={{ background: suggestedColor }} />
        {style ? 'Give the style this colour' : 'Use this colour'}
      </Button>
    )
  }
  if (code === 'missing-letter') return <MissingLetters {...props} />
  return place ? <PlaceRepairs {...props} place={place} /> : null
}

/** What helps against a problem with something that is there in the document. */
function PlaceRepairs(props: RepairProps & { place: NodeAt }): ReactElement | null {
  const { editor, snapshot, problem, place, show } = props
  const { node, pos } = place
  const { attrs } = node
  const { checks } = editor
  const { inputs } = snapshot.settings
  const words = { editor, names: namesForText(inputs, listsAround(editor.state.doc.resolve(pos), inputs)) }
  switch (problem.code) {
    case 'missing-description': {
      const type = 'shape' in attrs ? 'shape' : 'kind' in attrs ? 'barcode' : 'image'
      return (
        <>
          <WordsField
            {...words}
            rows={3}
            label={descriptions[type]}
            value={attrs.alt}
            onCommit={(alt) => checks.repair(repairs.changeAt(pos, { alt: alt ?? undefined }))}
          />
          {type === 'image' && (
            <Check isOn={false} onChange={() => checks.repair(repairs.changeAt(pos, { decorative: true }))}>
              It’s only decoration
            </Check>
          )}
          <RequiredInputs {...props} words={attrs.alt} />
        </>
      )
    }
    case 'missing-label':
      return (
        <>
          <WordsField
            {...words}
            label={fieldTexts[attrs.kind as FieldKind].label}
            value={attrs.label}
            onCommit={(label) => checks.repair(repairs.at(pos, setLabel(label)))}
          />
          <RequiredInputs {...props} words={attrs.label} />
        </>
      )
    case NAMELESS:
      return (
        <TextField
          label="The answer that this button stands for"
          value=""
          check={(option) => optionProblem(repairs.selecting(editor.state, pos), option.trim())}
          onCommit={(option) => checks.repair(repairs.at(pos, setOption(option.trim() || null)))}
        />
      )
    case 'missing-table-heading': {
      const headerRows = smallestHeading(node)
      const change = (change: object) => () => checks.repair(repairs.changeAt(pos, change))
      return (
        <>
          {headerRows > 0 && <Button onClick={change({ headerRows })}>The first row is a heading</Button>}
          <Button onClick={change({ headerColumns: 1 })}>The first column is a heading</Button>
          <Button onClick={change({ layout: true })}>It only puts things next to each other</Button>
        </>
      )
    }
    case 'hard-to-scan':
      if (attrs.color === '#000000') return null
      return <Button onClick={() => checks.repair(repairs.recolor(checks.spansOf(problem.id), '#000000'))}>Make it black</Button>
    case 'bad-barcode':
    case 'bad-value': {
      const isBarcode = problem.code === 'bad-barcode'
      const ask = () => {
        show()
        editor.ask(isBarcode ? 'barcode' : 'field')
      }
      return <Button onClick={ask}>{isBarcode ? 'Change its content…' : 'Settings of the field…'}</Button>
    }
    case 'bad-image':
      return (
        <FileButton accept="image/*" single onPick={([file]) => void replaceImage(editor, problem.id, file!)}>
          Choose another image…
        </FileButton>
      )
    default:
      return null
  }
}

async function replaceImage(editor: Editor, id: number, file: File): Promise<void> {
  const added = await editor.addImage(file)
  if (added) editor.checks.repair(repairs.replaceImages(editor.checks.spansOf(id), added))
}

/** Buttons that make sure that a text is never empty. */
function RequiredInputs({ editor, snapshot, words }: ToolProps & { words: Words | null | undefined }): ReactElement {
  return (
    <>
      {repairs.optionalInputs(snapshot.settings, words).map((name) => (
        <Button
          key={name}
          title="Then all data has to have it."
          onClick={() => editor.checks.repair(repairs.requireInput(name))}
        >
          Make {name} required
        </Button>
      ))}
    </>
  )
}

function MissingLetters({ editor, problem }: RepairProps): ReactElement {
  const [tried, setTried] = useState<{ fonts: string[]; problem: FoundProblem }>()
  const add = async (files: File[]) => {
    const fonts = await editor.addFontFiles(files)
    if (fonts.length === 0) return
    setTried({ fonts, problem })
    editor.checks.repair(repairs.useFallbacks(fonts))
  }
  return (
    <>
      <FileButton accept=".ttf,.otf" title="It’s only used for letters that the other fonts don’t have." onPick={(files) => void add(files)}>
        Add a font…
      </FileButton>
      {/* After the next check, it's another object. */}
      {tried && tried.problem !== problem && (
        <p className="pte-problem">
          {tried.fonts.join(' and ')} {tried.fonts.length === 1 ? 'doesn’t' : 'don’t'} have all of them.
        </p>
      )}
    </>
  )
}
