import { isHistoryTransaction } from 'prosemirror-history'
import type { Node } from 'prosemirror-model'
import { NodeSelection, Plugin, TextSelection, type EditorState, type Selection, type Transaction } from 'prosemirror-state'
import { CellSelection, fixTables } from 'prosemirror-tables'
import type { EditorView } from 'prosemirror-view'
import { roomOn } from './blocks.js'
import { repairFields } from './fields.js'
import { linkTyped, marksAfterLink, marksBeside } from './format.js'
import { startList } from './paragraphs.js'
import { pdfPages } from './pdf-pages.js'
import { listsFor } from './inputs.js'
import {
  blocksOf,
  BODY,
  cursorNear,
  hasStory,
  isFloating,
  isSection,
  storiesOf,
  storyAt,
  storyNode,
  storyStart,
  type Story,
} from './places.js'
import { isPartOfPdf, isSame, nodes, type Settings } from './schema.js'
import { cursorAt, isObjectSelected, plainText, selectBetween, selectedNode, selectedPart } from './select.js'
import { straysIn, type Stray } from './strays.js'
import { repairTable } from './tables.js'
import { hasInside, makeRoomForText, needLine } from './typing.js'
import { alone } from './undo.js'

const { paragraph, table, shape, pdf_page, pdf_frame } = nodes

/**
 * Paragraphs, tables and others that are known to be fine inside of what repeats for certain lists. Nodes never change, so
 * each has to be checked only once as long as it stays there.
 */
const checked = new WeakMap<Node, string>()

/** `story` is where the cursor has to stay. */
interface Edit {
  story?: Story | undefined
  isUndo?: boolean
}

/** Puts right what an edit left behind, so that the engine and other libraries can always read the result. */
export function repair(state: EditorState, old?: EditorState, { story, isUndo }: Edit = {}): Transaction | undefined {
  const tr = fixTables(state, old) ?? state.tr
  const { inputs } = tr.doc.attrs.settings as Settings
  const strays: Stray[] = []
  const check = (block: Node, pos: number, lists: readonly string[]) => {
    const place = lists.join('\n')
    if (checked.get(block) === place) return
    const [steps, found] = [tr.steps.length, strays.length]
    if (block.type === table) repairTable(tr, block, pos)
    // Lists that already repeat around it can't be repeated again.
    const isUsable = isSection(block) && listsFor(inputs, block.attrs.repeat).length > 0 && !lists.includes(block.attrs.repeat)
    const around = isUsable ? [...new Set([...lists, ...listsFor(inputs, block.attrs.repeat)])] : lists
    const isAround = isSection(block) || block.type === pdf_page || block.type === pdf_frame
    strays.push(...straysIn(isAround ? block.copy() : tr.doc.nodeAt(pos)!, pos, inputs, lists))
    if (isAround) block.forEach((child, offset) => check(child, pos + 1 + offset, around))
    // Objects belong to the block below them, which would be the first one of the next entry.
    if (isSection(block) && isFloating(block.lastChild!)) {
      strays.push({ pos: pos + block.nodeSize - 1, list: undefined, fix: (tr, pos) => tr.insert(pos, paragraph.create()) })
    }
    // The same block can come back as it was, because commands try things out before they do them.
    if (tr.steps.length === steps && strays.length === found) checked.set(block, place)
  }
  tr.doc.forEach((story, start) => story.forEach((block, offset) => check(block, start + 1 + offset, [])))
  // From the end on, so that everything else is still where it was.
  for (const { pos, fix } of strays.sort((a, b) => b.pos - a.pos)) fix(tr, pos)
  repairFields(tr, old?.doc)
  // As in Word, the text always ends with a paragraph, so that there's a place to go on below a table. After a page of a
  // PDF, also after one that repeats, it would be on an empty page.
  const body = storyNode(tr.doc, BODY)
  const end = storyStart(tr.doc, BODY) + body.content.size
  const isPageLast = blocksOf(body).at(-1)?.node.type === pdf_page
  if (body.lastChild!.type !== paragraph && !isPageLast) tr.insert(end, paragraph.create())
  for (const story of storiesOf(tr.doc)) if (story !== BODY) needLine(tr, story)
  if (old && !isUndo) adaptRooms(tr, old.doc)
  // Its header or footer may be gone, if some pages don't have their own any more.
  if (story !== undefined && hasStory(tr.doc, story)) keepCursor(tr, story)
  return tr.steps.length > 0 || tr.selectionSet ? tr : undefined
}

/** If other things are repeated on a page of a PDF than before, text starts or ends somewhere else on further pages. */
function adaptRooms(tr: Transaction, old: Node): void {
  const pages = [...pdfPages(old).values()].map(({ node }) => node)
  const known = new Set(pages)
  const repeated = (page: Node) => page.children.flatMap(({ attrs }) => (attrs.repeat ? [[attrs.x, attrs.y, attrs.height]] : []))
  for (const { node, pos } of pdfPages(tr.doc).values()) {
    if (known.has(node) || !node.children.some(isPartOfPdf)) continue
    const { source, page, isOpen } = node.attrs
    const before = pages.find(({ attrs }) => attrs.source === source && attrs.page === page && attrs.isOpen === isOpen)
    if (!before || isSame(repeated(before), repeated(node))) continue
    const { top, bottom } = roomOn(node)
    tr.setNodeAttribute(pos, 'top', top).setNodeAttribute(pos, 'bottom', bottom)
  }
}

/** Keeps the cursor in the part of the document that is being edited. */
function keepCursor(tr: Transaction, story: Story): void {
  const { $from, $head } = tr.selection
  const isWhole = tr.selection instanceof NodeSelection || tr.selection instanceof CellSelection
  const isCursor = isWhole || $head.parent.isTextblock
  if (isCursor && storyAt($head) === story && storyAt($from) === story) return
  const start = storyStart(tr.doc, story)
  const end = start + storyNode(tr.doc, story).content.size
  tr.setSelection(cursorAt(tr.doc, Math.max(start, Math.min(end, $head.pos)), -1))
}

/**
 * Makes room for text with a page of a PDF selected, or a line, area or picture there, and moves the cursor there. If there
 * can't be any, it says why.
 */
type MakeRoom = () => boolean

/** Whether typing has to delete more than letters from one paragraph. The browser would only do that right for one. */
function spansParagraphs(selection: Selection): boolean {
  return !(selection instanceof TextSelection) || !selection.$from.sameParent(selection.$to)
}

function type(view: EditorView, text: string, makeRoomOnPdf: MakeRoom): void {
  if (selectedPart(view.state) && !makeRoomOnPdf()) return
  const { state } = view
  if (isObjectSelected(state)) {
    // There's no line to type in, except in shapes.
    const { node } = selectedNode(state)!
    if (node.type !== shape || !hasInside(node.attrs.shape)) return
  }
  const tr = makeRoomForText(state)
  if (tr) view.dispatch(tr.insertText(text).scrollIntoView())
}

/**
 * Text can come without a key, for example from the window with emojis, and the menus of browsers can delete. Over several
 * paragraphs, the browser would tear the pages of PDFs apart.
 */
function replaceSelected(view: EditorView, event: InputEvent, makeRoomOnPdf: MakeRoom): boolean {
  if (view.composing || !spansParagraphs(view.state.selection)) return false
  const { inputType, data } = event
  const isDeleting = inputType.startsWith('deleteContent')
  if (!isDeleting && !(inputType === 'insertText' && data)) return false
  event.preventDefault()
  if (!isDeleting) type(view, data!, makeRoomOnPdf)
  else view.someProp('handleKeyDown', (handle) => handle(view, new KeyboardEvent('keydown', { key: 'Backspace' })))
  return true
}

/** What Word does by itself after a space: `- ` or `1. ` starts a list, and web addresses become links. */
function formatTyped(view: EditorView): void {
  const { $from } = view.state.selection
  const before = plainText($from.parent).slice(0, $from.parentOffset - 1)
  const command = startList(view.state, before) ?? linkTyped(view.state, $from.pos - 1)
  // It can be undone without the space.
  if (command) alone(command)(view.state, (tr) => view.dispatch(tr))
}

/** The browser's own commands, such as "Select all" in its menu, know nothing of headers and footers. */
function withinStory({ doc, selection }: EditorState, story: Story): Selection {
  const start = storyStart(doc, story)
  const end = start + storyNode(doc, story).content.size
  const [anchor, head] = [selection.anchor, selection.head].map((pos) => {
    return pos < start ? cursorNear(doc, start).pos : pos > end ? cursorNear(doc, end, -1).pos : pos
  })
  return selectBetween(doc, anchor!, head!)
}

export function rules(makeRoomOnPdf: MakeRoom = () => false): Plugin {
  return new Plugin({
    // The browser puts what an input method writes in the place of anything that is selected, also of a whole page.
    filterTransaction: (tr, state) => !(tr.getMeta('composition') !== undefined && tr.docChanged && selectedPart(state)),
    appendTransaction: (transactions, old, state) => {
      const { $anchor, $head } = state.selection
      const story = storyAt(old.selection.$head)
      if (transactions.some((tr) => tr.docChanged)) {
        // Undo brings everything back as it was. Apart from that, only our own moves take the cursor from the text to a
        // header or footer, or back.
        const isUndo = transactions.some(isHistoryTransaction)
        const mayLeave = isUndo || transactions.some((tr) => tr.getMeta('cursor'))
        const repaired = repair(state, old, { story: mayLeave ? undefined : story, isUndo })
        if (repaired) return repaired
      } else if (storyAt($anchor) !== storyAt($head)) {
        return state.tr.setSelection(withinStory(state, story))
      }
      const marks = state.storedMarks ? undefined : (marksAfterLink(state) ?? marksBeside(state, old))
      return marks && state.tr.setStoredMarks(marks)
    },
    props: {
      handleTextInput: (view, from, to, text) => {
        // Safari has a letter for Escape too. It comes here if the same key has just closed a small window.
        if (/^[\0-\x1f]$/.test(text)) return true
        if (spansParagraphs(view.state.selection)) {
          type(view, text, makeRoomOnPdf)
          return true
        }
        if (text !== ' ' || view.composing) return false
        view.dispatch(view.state.tr.insertText(text, from, to).scrollIntoView())
        formatTyped(view)
        return true
      },
      // Over such a selection, ProseMirror types what the number of a key stands for, but only knows small numbers. Emojis
      // have large ones or come in two halves. In Firefox, only the first of those says what the whole letter is.
      handleKeyPress: (view, { charCode, key }) => {
        const isHalf = charCode >= 0xd800 && charCode < 0xe000
        if (!(isHalf || charCode > 0xffff) || !spansParagraphs(view.state.selection)) return false
        if (key) type(view, key, makeRoomOnPdf)
        return true
      },
      handleDOMEvents: {
        beforeinput: (view, event) => replaceSelected(view, event, makeRoomOnPdf),
        compositionstart: (view) => {
          if (selectedPart(view.state)) makeRoomOnPdf()
          const tr = spansParagraphs(view.state.selection) ? makeRoomForText(view.state) : undefined
          if (tr) view.dispatch(tr)
          return false
        },
      },
      createSelectionBetween: (_view, $anchor, $head) => selectBetween($anchor.doc, $anchor.pos, $head.pos),
    },
  })
}
