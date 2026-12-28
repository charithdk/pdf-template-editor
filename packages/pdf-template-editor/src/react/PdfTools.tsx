import type { ReactElement } from 'react'
import { addPage, joinBlocks, removeBlocks, removePage, setRepeated, splitBlock, type PdfPageInfo } from '../editor/blocks.js'
import { insertField } from '../editor/insert.js'
import { partNames } from '../editor/names.js'
import { Dropdown, Menu, MenuItem, Separator } from './parts.js'
import { runner, type ToolProps } from './tools.js'

/** What can be done with a page of a PDF, and with the text blocks, lines and pictures on it. */
export function PdfTools({ editor, snapshot, pdf }: ToolProps & { pdf: PdfPageInfo }): ReactElement {
  const run = runner(editor)
  const { blocks, part, isRepeated } = pdf
  const name = part ? partNames[part] : blocks > 1 ? 'Text blocks' : 'Text block'
  const remove = () => {
    editor.removeSelected()
    editor.focus()
  }
  return (
    <div className="pte-page-tools" role="group" aria-label="Page of a PDF">
      <Separator />
      {(part || blocks > 0) && (
        <Dropdown isMenu text={name}>
          <Menu label={name}>
            {!part && (
              <>
                <MenuItem disabled={!pdf.canJoin} title="Text then runs from one to the next." onPick={run(joinBlocks)}>
                  {blocks > 1 ? 'Join these' : 'Join with the one below'}
                </MenuItem>
                <MenuItem disabled={!pdf.canSplit} title="Makes two text blocks, one above the cursor and one below." onPick={run(splitBlock)}>
                  Split here
                </MenuItem>
              </>
            )}
            <MenuItem
              role="menuitemcheckbox"
              isOn={isRepeated}
              disabled={!isRepeated && !pdf.canRepeat}
              title={
                isRepeated || pdf.canRepeat
                  ? 'If this page becomes longer, it’s also on the pages after it, like a header or footer.'
                  : 'Fields to fill in can only be in one place.'
              }
              onPick={run(setRepeated(!isRepeated, [snapshot.page + 1, snapshot.pageCount]))}
            >
              Repeat on every page
            </MenuItem>
            {!part && isRepeated && (
              <>
                <MenuItem onPick={run(insertField('page-number'))}>Insert the page number</MenuItem>
                <MenuItem onPick={run(insertField('page-count'))}>Insert the number of pages</MenuItem>
              </>
            )}
            <MenuItem onPick={part ? remove : run(removeBlocks)}>Delete</MenuItem>
          </Menu>
        </Dropdown>
      )}
      <Dropdown isMenu text="Page">
        <Menu label="Page">
          {pdf.isFirst && <MenuItem onPick={run(addPage(-1, true))}>Add an empty page before all entries</MenuItem>}
          <MenuItem onPick={run(addPage(-1))}>Add an empty page before</MenuItem>
          <MenuItem onPick={run(addPage(1))}>Add an empty page after</MenuItem>
          {pdf.isLast && <MenuItem onPick={run(addPage(1, true))}>Add an empty page after all entries</MenuItem>}
          <MenuItem onPick={run(removePage)}>Delete this page</MenuItem>
        </Menu>
      </Dropdown>
    </div>
  )
}
