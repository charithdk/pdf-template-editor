import { redoDepth, undoDepth } from 'prosemirror-history'
import type { EditorState } from 'prosemirror-state'
import { isInTable, selectedRect } from 'prosemirror-tables'
import type { Barcode, FormFieldBlock, Image, ObjectPlace, Shape, Table, VerticalAlign } from '../types.js'
import { describePdfPage, type PdfPageInfo } from './blocks.js'
import { conditionTargets, type Target } from './conditions.js'
import { descriptionsOf, groupsOf, type Description } from './descriptions.js'
import type { FontChoice } from './files.js'
import type { Query } from './find.js'
import { sharedLook, type TextLook } from './format.js'
import { canNumberEntries } from './insert.js'
import { canMakeInput, canMakeList } from './new-inputs.js'
import { currentObject, wrapOf, type Wrap } from './objects.js'
import type { Zoom } from './pages.js'
import { sharedFormat, type SharedFormat } from './paragraphs.js'
import { describeNumbers, type PageNumbers } from './page-numbers.js'
import { canHaveFields, hasEvenPages, hasFirstPage, hasOwnPages, storyAt, type Story } from './places.js'
import { repeatTargets, type RepeatTarget } from './repeating.js'
import { isBarcode, isField, isSame, type Settings } from './schema.js'
import { currentPdfPage, settingsOf } from './select.js'
import { canMergeCells, canSplitCell, canToggleHeadingRow, isFromPdf } from './tables.js'
import { alignFromTabs } from './tabs.js'
import { canHavePageBreak, canHaveTable } from './typing.js'
import { describeVariable, type VariableInfo } from './variables.js'

/** The table with the cursor. */
export interface TableInfo {
  /** Its columns and lines can't be changed then. */
  isFromPdf: boolean
  look: Required<Omit<Table, 'type' | 'rows'>>
  /** Where the table is in the document. */
  pos: number
  /** The number of the column with the cursor. If several are selected, there's none. */
  column: number | undefined
  /** What the selected cells have in common. */
  background: string | null | undefined
  verticalAlign: VerticalAlign | undefined
  hasHeading: boolean
  /** Whether the rows can become a list. */
  canMakeList: boolean
  canMerge: boolean
  canSplit: boolean
  canToggleHeading: boolean
}

/** The selected image, barcode, field or shape, or the text box with the cursor. */
export interface ObjectLook {
  type: 'image' | 'barcode' | 'field' | 'shape'
  /** Its attributes. Those of a shape or a field can be null. */
  look: ObjectPlace &
    Partial<Omit<Image, 'alt'> & Omit<Barcode, 'alt' | 'kind'>> & { [name in keyof Omit<Shape, 'content'>]?: Shape[name] | null }
  field: FieldInfo | undefined
  /** Whether a shape has text in it. */
  hasText: boolean
  wrap: Wrap
  isSelected: boolean
  /** Whether it lies on a page of a PDF. There it can't have text around it. */
  isOnPdf: boolean
}

/** What isn't set is null. */
export type FieldLook = { [name in keyof Required<Omit<FormFieldBlock, 'type'>>]: FormFieldBlock[name] | null } &
  Pick<FormFieldBlock, 'kind' | 'name' | 'width' | 'height'>

/** The selected field. */
export interface FieldInfo {
  look: FieldLook
  /** What the text around it says about it, for what it doesn't say itself. */
  around: Description
  /** How many places or radio buttons have the same name. */
  count: number
}

/** What the toolbar and the panel show about the text. */
export interface TextSnapshot {
  settings: Settings
  /** Whether the first page has a header and footer of its own. */
  hasFirstPage: boolean
  /** Whether the pages with an even number have one. */
  hasEvenPages: boolean
  /** Whether there are pages that can have a header and footer. */
  hasOwnPages: boolean
  /** What the page numbers in the headers and footers are like, if there are any. */
  pageNumbers: PageNumbers | undefined
  story: Story
  /** What all of the selected text has in common. */
  look: Partial<TextLook>
  format: SharedFormat
  /** What can go where the cursor is. */
  canInsert: { table: boolean; shape: boolean; pageBreak: boolean; entryNumber: boolean; formField: boolean }
  /** What is selected that can become an input. */
  canMakeInput: 'text' | 'image' | undefined
  /** The selected values that can have a format. */
  variable: VariableInfo | undefined
  /** What can repeat for a list, and which of these people most likely mean. */
  repeats: { targets: RepeatTarget[]; likely: number }
  /** The same for conditions. */
  conditions: { targets: Target[]; likely: number }
  table: TableInfo | undefined
  object: ObjectLook | undefined
  /** The page of a PDF with the cursor. */
  pdf: PdfPageInfo | undefined
  canUndo: boolean
  canRedo: boolean
}

/** What the keyboard, a double-click on a barcode or field, or a click on a mark beside the text asks for. */
export type Question = 'find' | 'replace' | 'link' | 'barcode' | 'field' | 'repeat' | 'condition'

/** Everything that the toolbar, the panel and the status bar show. */
export interface Snapshot extends TextSnapshot {
  showNames: boolean
  /** The page with the cursor, or the one in the middle of the window if the cursor can't be seen. */
  page: number
  /** Whether that page comes from a PDF. Those have no header or footer. */
  isPdfPage: boolean
  /** The part of the page that there are tools for. It's the one with the cursor, but only changes when no mouse button is held down. */
  toolsFor: Story
  pageCount: number
  /** 1 is 100%. */
  zoom: number
  zoomChoice: Zoom
  fonts: FontChoice[]
  /** `current` is the number of the selected match. */
  find: { query: Query; count: number; current: number | undefined } | undefined
  /** What was asked for last. Each time, it's another object. It can say which of the targets for this it's about. */
  question: { about: Question; target?: number | undefined } | undefined
  isBusy: boolean
  /** Something that didn't work, but doesn't get in the way of going on. */
  notice: string | undefined
  failure: unknown
}

export function describeText(state: EditorState): TextSnapshot {
  const { doc, selection } = state
  return {
    settings: settingsOf(state),
    hasFirstPage: hasFirstPage(doc),
    hasEvenPages: hasEvenPages(doc),
    hasOwnPages: hasOwnPages(doc),
    pageNumbers: describeNumbers(doc),
    story: storyAt(selection.$head),
    look: sharedLook(state),
    format: describeFormat(state),
    canInsert: {
      table: canHaveTable(state),
      shape: canHaveTable(state) || currentPdfPage(state) !== undefined,
      pageBreak: canHavePageBreak(state),
      entryNumber: canNumberEntries(state),
      formField: canHaveFields(selection.$from),
    },
    canMakeInput: canMakeInput(state),
    variable: describeVariable(state),
    repeats: repeatTargets(state),
    conditions: conditionTargets(state),
    table: describeTable(state),
    object: describeObject(state),
    pdf: describePdfPage(state),
    canUndo: undoDepth(state) > 0,
    canRedo: redoDepth(state) > 0,
  }
}

/** On a line of a header or footer with tabs, they say where the text is, and not its alignment. */
function describeFormat(state: EditorState): SharedFormat {
  const format = sharedFormat(state)
  const align = alignFromTabs(state)
  if (!align) return format
  const { align: _align, ...others } = format
  return align === 'mixed' ? others : { ...others, align }
}

function describeTable(state: EditorState): TableInfo | undefined {
  if (!isInTable(state)) return undefined
  const { table, tableStart, map, ...rect } = selectedRect(state)
  const cells = map.cellsInRect(rect).map((pos) => table.nodeAt(pos)!.attrs)
  const shared = (name: string) => (cells.every((cell) => cell[name] === cells[0]![name]) ? cells[0]![name] : undefined)
  return {
    isFromPdf: isFromPdf(table),
    look: table.attrs as TableInfo['look'],
    pos: tableStart - 1,
    column: rect.right - rect.left === 1 ? rect.left : undefined,
    background: shared('background'),
    verticalAlign: shared('verticalAlign'),
    hasHeading: table.attrs.headerRows > 0,
    canMakeList: canMakeList(state),
    canMerge: canMergeCells(state),
    canSplit: canSplitCell(state),
    canToggleHeading: canToggleHeadingRow(state),
  }
}

function describeObject(state: EditorState): ObjectLook | undefined {
  const object = currentObject(state)
  if (!object) return undefined
  const { node, pos, isSelected } = object
  const isShape = node.attrs.shape !== undefined
  const type = isShape ? 'shape' : isBarcode(node.type) ? 'barcode' : isField(node.type) ? 'field' : 'image'
  // An empty paragraph has a size of 2.
  const hasText = node.content.size > 2
  const look = node.attrs as ObjectLook['look']
  const field = type === 'field' && {
    look: node.attrs as FieldLook,
    around: descriptionsOf(state.doc).get(pos)!,
    count: groupsOf(state.doc).get(node.attrs.name)!.length,
  }
  const isOnPdf = currentPdfPage(state) !== undefined
  return { type, look, field: field || undefined, hasText, wrap: wrapOf(node), isSelected, isOnPdf }
}

/** The old snapshot if nothing has changed. Otherwise a new one, in which the parts that are the same stay the same. */
export function mergeSnapshots(old: Snapshot, next: Snapshot): Snapshot {
  let hasChanged = false
  const merged = { ...next } as Record<string, unknown>
  for (const [name, value] of Object.entries(old)) {
    const isPlain = !['settings', 'failure', 'fonts', 'question'].includes(name)
    if (value === merged[name] || (isPlain && isSame(value, merged[name]))) merged[name] = value
    else hasChanged = true
  }
  return hasChanged ? (merged as unknown as Snapshot) : old
}
