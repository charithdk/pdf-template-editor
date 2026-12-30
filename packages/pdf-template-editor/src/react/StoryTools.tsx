import { useLayoutEffect, useRef, type ReactElement } from 'react'
import { setPage, type OwnPages } from '../editor/document.js'
import { insertField } from '../editor/insert.js'
import { pagesName, storyName } from '../editor/names.js'
import {
  BODY,
  EVEN_FOOTER,
  EVEN_HEADER,
  FIRST_FOOTER,
  FIRST_HEADER,
  FOOTER,
  footerOn,
  hasStory,
  HEADER,
  headerOn,
  isHeader,
  storyNode,
  type Story,
} from '../editor/places.js'
import { isUnused } from '../editor/schema.js'
import { lengthUnit } from '../editor/units.js'
import { PageNumbers } from './PageNumbers.js'
import { Button, Dropdown, Menu, MenuItem, Separator, ValueInput, type ButtonProps } from './parts.js'
import { ToolRow } from './ToolRow.js'
import { runner, type ToolProps } from './tools.js'

type Kind = 'header' | 'footer'

/** All that a document can have, in the order in which its pages show them. */
const kinds: Record<Kind, { stories: Story[]; storyOn: typeof headerOn }> = {
  header: { stories: [FIRST_HEADER, HEADER, EVEN_HEADER], storyOn: headerOn },
  footer: { stories: [FIRST_FOOTER, FOOTER, EVEN_FOOTER], storyOn: footerOn },
}

/** The pages that can have a header and footer of their own, and what says in the snapshot whether they do. */
const differences: { pages: OwnPages; has: 'hasFirstPage' | 'hasEvenPages'; label: string; name: string }[] = [
  { pages: 'firstPage', has: 'hasFirstPage', label: 'Different first page', name: 'the first page' },
  { pages: 'evenPages', has: 'hasEvenPages', label: 'Different odd and even pages', name: 'odd and even pages' },
]

/** Opens the header and the footer, takes them away, and puts page numbers there. */
export function StoryMenus({ editor, snapshot }: ToolProps): ReactElement | null {
  if (!snapshot.hasOwnPages) return null
  return (
    <>
      <div className="pte-places" role="group" aria-label="Header and footer">
        <StoryMenu editor={editor} snapshot={snapshot} kind="header" />
        <StoryMenu editor={editor} snapshot={snapshot} kind="footer" />
        <Dropdown
          icon="number"
          label="Page numbers"
          text={<span className="pte-place-name pte-text">Page numbers</span>}
          {...unusable(snapshot, 'header or footer')}
        >
          <PageNumbers editor={editor} snapshot={snapshot} />
        </Dropdown>
      </div>
      <Separator />
    </>
  )
}

/** The tools stay where they are while people scroll over pages that they aren't for. */
function unusable({ story, isPdfPage }: ToolProps['snapshot'], name: string): Partial<ButtonProps> {
  if (story !== BODY || !isPdfPage) return {}
  return { disabled: true, title: `Pages of an existing PDF have no ${name} of their own` }
}

function StoryMenu({ editor, snapshot, kind }: ToolProps & { kind: Kind }): ReactElement {
  const { story } = snapshot
  const isOpen = story !== BODY && isHeader(story) === (kind === 'header')
  const looks = unusable(snapshot, kind)
  const open = () => {
    const page = editor.pageInView
    editor.enter(isOpen ? BODY : kinds[kind].storyOn(editor.state.doc, page), page)
  }
  return (
    <span className="pte-joined">
      <Button icon={kind} label={kind === 'header' ? 'Header' : 'Footer'} isOn={isOpen} onClick={open} {...looks}>
        <span className="pte-place-name">{kind === 'header' ? 'Header' : 'Footer'}</span>
      </Button>
      <Dropdown isMenu label={`Options for the ${kind}`} className="pte-narrow" {...looks}>
        <StoryOptions editor={editor} snapshot={snapshot} kind={kind} />
      </Dropdown>
    </span>
  )
}

function StoryOptions({ editor, snapshot, kind }: ToolProps & { kind: Kind }): ReactElement {
  const { doc } = editor.state
  const stories = kinds[kind].stories.filter((story) => hasStory(doc, story))
  const nameOf = (story: Story) => `the ${storyName(doc, story).toLowerCase()}`
  return (
    <Menu label={`Options for the ${kind}`}>
      {stories.map((story, i) => (
        <MenuItem
          key={story}
          icon="edit"
          data-autofocus={i === 0 || undefined}
          disabled={!editor.canShow(story)}
          onPick={() => editor.enter(story, editor.pageInView)}
        >
          Edit {nameOf(story)}
        </MenuItem>
      ))}
      {stories.map((story) => (
        <MenuItem
          key={story}
          icon="trash"
          disabled={isUnused(storyNode(doc, story), snapshot.settings)}
          onPick={() => {
            editor.clearStory(story)
            editor.focus()
          }}
        >
          Remove {nameOf(story)}
        </MenuItem>
      ))}
      {differences.map(({ pages, has, name }) => (
        <MenuItem
          key={pages}
          role="menuitemcheckbox"
          icon={pages}
          isOn={snapshot[has]}
          onPick={() => {
            editor.setDifferent(pages, !snapshot[has])
            editor.focus()
          }}
        >
          Different on {name}
        </MenuItem>
      ))}
    </Menu>
  )
}

/** A row of tools that is only there while people edit a header or footer. */
export function StoryTools({ editor, snapshot }: ToolProps): ReactElement {
  const run = runner(editor)
  const { toolsFor: current } = snapshot
  const { doc } = editor.state
  const kind = isHeader(current) ? 'header' : 'footer'
  const stories = kinds[kind].stories.filter((story) => hasStory(doc, story))
  const row = useRef<HTMLDivElement>(null)
  // The pages stay where they are on the screen when this row comes or goes.
  useLayoutEffect(() => {
    const { offsetHeight } = row.current!
    editor.shift(offsetHeight)
    return () => editor.shift(-offsetHeight)
  }, [editor])
  return (
    <ToolRow label="Tools for the header and footer" className="pte-story-tools" row={row}>
      <Button icon="number" label="Page number" onClick={run(insertField('page-number'))}>
        <span className="pte-text">Page number</span>
      </Button>
      <Button icon="pageCount" label="Number of pages" onClick={run(insertField('page-count'))}>
        <span className="pte-text">Number of pages</span>
      </Button>
      <Separator />
      {differences.map(({ pages, has, label }) => (
        <Button key={pages} icon={pages} label={label} isOn={snapshot[has]} onClick={() => editor.setDifferent(pages, !snapshot[has])}>
          <span className="pte-text">{label}</span>
        </Button>
      ))}
      {/* After the buttons that it comes with, so that they stay where they are. */}
      {stories.length > 1 && (
        <div className="pte-switch" role="group" aria-label="Pages with this">
          {stories.map((story) => (
            <Button
              key={story}
              isOn={story === current}
              disabled={!editor.canShow(story)}
              onClick={() => editor.enter(story, editor.cursor.page)}
            >
              {pagesName(doc, story)!.replace(/^./, (letter) => letter.toUpperCase())}
            </Button>
          ))}
        </div>
      )}
      <Distance editor={editor} snapshot={snapshot} kind={kind} />
      <Button icon="close" label="Close header and footer" className="pte-close" onClick={() => editor.enter(BODY, editor.cursor.page)}>
        <span className="pte-text">
          Close<span className="pte-clear"> header and footer</span>
        </span>
      </Button>
    </ToolRow>
  )
}

/** How far the header is from the top of the page, or the footer from its bottom. */
function Distance({ editor, snapshot, kind }: ToolProps & { kind: Kind }): ReactElement {
  const { page } = snapshot.settings
  const [name, label] = kind === 'header' ? (['headerDistance', 'Header from top'] as const) : (['footerDistance', 'Footer from bottom'] as const)
  return (
    <div className="pte-distance pte-known">
      <Separator />
      <label>
        {label}
        <ValueInput
          label={label}
          value={page[name]}
          unit={lengthUnit(page)}
          most={page.height / 2}
          onCommit={(distance) => editor.run(setPage({ [name]: distance }))}
          onEnter={() => editor.focus()}
        />
      </label>
    </div>
  )
}
