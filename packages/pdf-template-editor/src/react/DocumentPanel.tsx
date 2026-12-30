import { useMemo, useState, type ReactElement } from 'react'
import { setDetail } from '../editor/details.js'
import { isLandscape, pageProblem, paperOf, papers, setPage, turnPage } from '../editor/document.js'
import { namesForText } from '../editor/inputs.js'
import { changeSettings } from '../editor/styles.js'
import { lengthUnit } from '../editor/units.js'
import type { Bookmarks, Details, PageSetup } from '../types.js'
import { AttachedFiles } from './AttachedFiles.js'
import { Check, Choice, TextField, ValueField } from './parts.js'
import type { ToolProps } from './tools.js'
import { WordsField } from './WordsField.js'

/** Languages to choose from. Any other can come with a template. */
const languages = `af ar az be bg bn bs ca cs cy da de de-AT de-CH el en-AU en-CA en-GB en-IE en-IN en-NZ en-US en-ZA es
  es-MX et eu fa fi fil fr fr-BE fr-CA fr-CH ga gl gu he hi hr hu hy id is it it-CH ja ka kk km kn ko lb lt lv mk ml mn mr ms
  mt nb ne nl nl-BE nn pa pl pt-BR pt-PT ro ru si sk sl sq sr sv sw ta te th tr uk ur uz vi zh-Hans zh-Hant zu`.split(/\s+/)

const orientations: ['portrait' | 'landscape', label: string][] = [
  ['portrait', 'Portrait'],
  ['landscape', 'Landscape'],
]

const bookmarkChoices: [Bookmarks, label: string][] = [
  ['headings', 'From the headings'],
  ['shown', 'From the headings, shown at once'],
  ['none', 'None'],
]

function languageOptions(current: string): (readonly [string, string])[] {
  const names = new Intl.DisplayNames(['en'], { type: 'language' })
  const nameOf = (tag: string) => {
    try {
      return names.of(tag) ?? tag
    } catch {
      return tag
    }
  }
  return [...new Set([...languages, current])]
    .map((tag) => [tag, nameOf(tag)] as const)
    .sort(([, one], [, other]) => one.localeCompare(other, 'en'))
}

/** Title, language and pages, and what comes with them in the PDF. */
export function DocumentPanel({ editor, snapshot }: ToolProps): ReactElement {
  const { settings, hasFirstPage, hasEvenPages } = snapshot
  const { page, title, language } = settings
  const { width, height, margins, headerDistance, footerDistance } = page
  const [problem, setProblem] = useState<string>()
  const options = useMemo(() => languageOptions(language), [language])
  const unit = lengthUnit(page)
  const paper = paperOf(page)
  const change = (next: Partial<PageSetup>) => {
    const found = pageProblem({ ...page, ...next })
    setProblem(found)
    if (!found) editor.run(setPage(next))
  }
  const setMargin = (side: keyof typeof margins) => (value: number) => change({ margins: { ...margins, [side]: value } })
  const setPaper = (name: string) => {
    const next = papers.find((paper) => paper.name === name)
    if (!next) return
    const [short, long] = [next.width, next.height]
    change(isLandscape(page) ? { width: long, height: short } : { width: short, height: long })
  }
  return (
    <div className="pte-settings">
      <TextField
        label="Title"
        value={title}
        onCommit={(title) => editor.run(changeSettings(() => ({ title })))}
      />
      <Choice
        label="Language of the text"
        title="Screen readers use it to pronounce the text."
        value={language}
        options={options}
        onPick={(language) => editor.run(changeSettings(() => ({ language })))}
      />
      <h2>Pages</h2>
      <div className="pte-columns">
        <Choice
          label="Paper"
          value={paper?.name ?? 'Other'}
          options={papers.map(({ name }) => [name, name] as const)}
          onPick={setPaper}
        />
        <Choice
          label="Orientation"
          value={isLandscape(page) ? 'landscape' : 'portrait'}
          options={orientations}
          onPick={() => editor.run(turnPage)}
        />
        <ValueField label="Width" value={width} unit={unit} least={72} most={5000} onCommit={(width) => change({ width })} />
        <ValueField label="Height" value={height} unit={unit} least={72} most={5000} onCommit={(height) => change({ height })} />
      </div>
      <h2>Margins</h2>
      <div className="pte-columns">
        <ValueField label="Top" value={margins.top} unit={unit} onCommit={setMargin('top')} />
        <ValueField label="Bottom" value={margins.bottom} unit={unit} onCommit={setMargin('bottom')} />
        <ValueField label="Left" value={margins.left} unit={unit} onCommit={setMargin('left')} />
        <ValueField label="Right" value={margins.right} unit={unit} onCommit={setMargin('right')} />
      </div>
      {problem && (
        <p className="pte-problem" role="alert">
          {problem}
        </p>
      )}
      <h2>Header and footer</h2>
      <div className="pte-columns">
        <ValueField
          label="Header from top"
          value={headerDistance}
          unit={unit}
          most={height / 2}
          onCommit={(headerDistance) => change({ headerDistance })}
        />
        <ValueField
          label="Footer from bottom"
          value={footerDistance}
          unit={unit}
          most={height / 2}
          onCommit={(footerDistance) => change({ footerDistance })}
        />
      </div>
      <Check isOn={hasFirstPage} onChange={(isOn) => editor.setDifferent('firstPage', isOn)}>
        Different on the first page
      </Check>
      <Check isOn={hasEvenPages} onChange={(isOn) => editor.setDifferent('evenPages', isOn)}>
        Different on odd and even pages
      </Check>
      <h2>Properties of the PDF</h2>
      <DetailFields editor={editor} snapshot={snapshot} />
      <h2>Attached files</h2>
      <AttachedFiles editor={editor} attachments={settings.attachments} />
    </div>
  )
}

/** What PDF programs show about a document, apart from its pages. */
function DetailFields({ editor, snapshot }: ToolProps): ReactElement {
  const { inputs, title, details, bookmarks } = snapshot.settings
  const names = useMemo(() => namesForText(inputs, []), [inputs])
  const field = (name: keyof Details, label: string, placeholder?: string) => (
    <WordsField
      editor={editor}
      label={label}
      placeholder={placeholder}
      names={names}
      value={details[name]}
      onCommit={(words) => editor.run(setDetail(name, words))}
    />
  )
  return (
    <>
      {field('title', 'Title of each PDF', title)}
      {field('author', 'Author')}
      {field('subject', 'Subject')}
      {field('keywords', 'Keywords', 'With commas between them')}
      <Choice
        label="Bookmarks"
        title="They lead to the parts of a long document."
        value={bookmarks}
        options={bookmarkChoices}
        onPick={(bookmarks) => editor.run(changeSettings(() => ({ bookmarks })))}
      />
    </>
  )
}
