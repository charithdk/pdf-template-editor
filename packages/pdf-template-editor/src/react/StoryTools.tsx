import { useLayoutEffect, useRef, type ReactElement } from 'react'
import { setPage } from '../editor/document.js'
import { insertField } from '../editor/insert.js'
import {
  BODY,
  FIRST_FOOTER,
  FIRST_HEADER,
  FOOTER,
  footerOn,
  HEADER,
  headerOn,
  isEmpty,
  isHeader,
  type Story,
} from '../editor/places.js'
import { lengthUnit } from '../editor/units.js'
import { PageNumbers } from './PageNumbers.js'
import { Button, Dropdown, Menu, MenuItem, Separator, ValueInput, type ButtonProps } from './parts.js'
import { ToolRow } from './ToolRow.js'
import { runner, type ToolProps } from './tools.js'

type Kind = 'header' | 'footer'

const kinds = {
  header: { usual: HEADER, first: FIRST_HEADER, storyOn: headerOn },
  footer: { usual: FOOTER, first: FIRST_FOOTER, storyOn: footerOn },
} as const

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
  const { hasFirstPage } = snapshot
  const { doc } = editor.state
  const { usual, first } = kinds[kind]
  const stories: [Story, name: string][] = hasFirstPage
    ? [
        [first, `the first page’s ${kind}`],
        [usual, `the ${kind} of the other pages`],
      ]
    : [[usual, `the ${kind}`]]
  return (
    <Menu label={`Options for the ${kind}`}>
      {stories.map(([story, name], i) => (
        <MenuItem
          key={story}
          icon="edit"
          data-autofocus={i === 0 || undefined}
          disabled={!editor.canShow(story)}
          onPick={() => editor.enter(story, editor.pageInView)}
        >
          Edit {name}
        </MenuItem>
      ))}
      {stories.map(([story, name]) => (
        <MenuItem
          key={story}
          icon="trash"
          disabled={isEmpty(doc, story)}
          onPick={() => {
            editor.clearStory(story)
            editor.focus()
          }}
        >
          Remove {name}
        </MenuItem>
      ))}
      <MenuItem
        role="menuitemcheckbox"
        icon="firstPage"
        isOn={hasFirstPage}
        onPick={() => {
          editor.setDifferentFirstPage(!hasFirstPage)
          editor.focus()
        }}
      >
        Different on the first page
      </MenuItem>
    </Menu>
  )
}

/** A row of tools that is only there while people edit a header or footer. */
export function StoryTools({ editor, snapshot }: ToolProps): ReactElement {
  const run = runner(editor)
  const { toolsFor: story, hasFirstPage } = snapshot
  const kind = isHeader(story) ? 'header' : 'footer'
  const isFirst = story === FIRST_HEADER || story === FIRST_FOOTER
  const goTo = (story: Story) => () => editor.enter(story, editor.cursor.page)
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
      {/* Before the switch that comes with it, so that it stays where it is. */}
      <Button icon="firstPage" label="Different first page" isOn={hasFirstPage} onClick={() => editor.setDifferentFirstPage(!hasFirstPage)}>
        <span className="pte-text">Different first page</span>
      </Button>
      {hasFirstPage && (
        <div className="pte-switch" role="group" aria-label="Pages with this">
          <Button isOn={isFirst} disabled={!editor.canShow(kinds[kind].first)} onClick={goTo(kinds[kind].first)}>
            First page
          </Button>
          <Button isOn={!isFirst} onClick={goTo(kinds[kind].usual)}>
            Other pages
          </Button>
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
