import type { ReactElement } from 'react'
import { insertField } from '../editor/insert.js'
import { BODY, FIRST_FOOTER, FIRST_HEADER, FOOTER, footerOn, HEADER, headerOn } from '../editor/places.js'
import { Button, Separator } from './parts.js'
import { runner, type ToolProps } from './tools.js'

/** Where people are, in the text or in the header or footer of a page, and what they see there of the data. */
export function ViewTools({ editor, snapshot }: ToolProps): ReactElement {
  const run = runner(editor)
  const { story, isPdfPage, hasFirstPage, showNames } = snapshot
  const isHeader = story === HEADER || story === FIRST_HEADER
  const isFooter = story === FOOTER || story === FIRST_FOOTER
  const isInText = story === BODY
  /** Goes to the header or footer of the page, or back to the text. */
  const enter = (isOpen: boolean, storyOn: typeof headerOn) => {
    const page = editor.pageInView
    editor.enter(isOpen ? BODY : storyOn(editor.state.doc, page), page)
  }
  return (
    <>
      {!(isInText && isPdfPage) && (
        <div className="pte-places" role="group" aria-label="Header and footer">
          {/* On the left, so that the buttons below stay where they are when somebody clicks on them. */}
          {!isInText && (
            <div className="pte-place-tools">
              <Button icon="number" label="Page number" onClick={run(insertField('page-number'))}>
                <span className="pte-text">Page number</span>
              </Button>
              <Button icon="pageCount" label="Number of pages" onClick={run(insertField('page-count'))}>
                <span className="pte-text">Number of pages</span>
              </Button>
              <Button
                icon="firstPage"
                label="Different first page"
                isOn={hasFirstPage}
                onClick={() => editor.setDifferentFirstPage(!hasFirstPage)}
              >
                <span className="pte-text">Different first page</span>
              </Button>
              <Separator />
            </div>
          )}
          <Button icon="header" label="Header" isOn={isHeader} onClick={() => enter(isHeader, headerOn)}>
            <span className="pte-text">Header</span>
          </Button>
          <Button icon="footer" label="Footer" isOn={isFooter} onClick={() => enter(isFooter, footerOn)}>
            <span className="pte-text">Footer</span>
          </Button>
        </div>
      )}
      <div className="pte-switch" role="group" aria-label="Show in the text">
        <Button isOn={!showNames} onClick={() => editor.setShowNames(false)}>
          Sample data
        </Button>
        <Button isOn={showNames} onClick={() => editor.setShowNames(true)}>
          Input names
        </Button>
      </div>
    </>
  )
}
