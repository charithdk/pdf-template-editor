import { keydownHandler, keymap } from 'prosemirror-keymap'
import { Fragment, type Node } from 'prosemirror-model'
import { EditorState, NodeSelection, type Command, type Transaction } from 'prosemirror-state'
import { cellAround, CellSelection, isInTable } from 'prosemirror-tables'
import { DecorationSet, EditorView } from 'prosemirror-view'
import { Engine } from '../engine.js'
import { fontsIn, SYMBOLS } from '../fonts.js'
import type { PageParts } from '../pdfs.js'
import { makeTemplate, workshopOf, type PdfTemplate, type Workshop } from '../template.js'
import type { BarcodeKind } from '../types.js'
import { barcodeKinds } from './barcodes.js'
import { Checks } from './checks.js'
import { conditionTargetOf } from './conditions.js'
import { releaseLabels } from './descriptions.js'
import { attachFiles, changeFile } from './details.js'
import { clearStory, setFirstPage } from './document.js'
import { currentField, introduce, introduceCopies, newField, type NewField } from './fields.js'
import { Files, type ImageInfo } from './files.js'
import { replaceMatches, Search, type Match, type Query } from './find.js'
import { setLook } from './format.js'
import type { Print } from './formats.js'
import { imagesFromRtf, loadImage } from './images.js'
import { setSample } from './input-commands.js'
import { findInput } from './inputs.js'
import { insertFormField, insertInline, insertVariable, usualFormat } from './insert.js'
import { commandKeys, deletesBack, historyKeys, moveFor, searchKeys, type Helpers } from './keys.js'
import { Layout, type Box, type Caret } from './layout.js'
import { describeStories, showLines } from './lines.js'
import { listenToMouse } from './mouse.js'
import { headOf, moveCursor, selectNext } from './moves.js'
import { storyName } from './names.js'
import {
  changeObject,
  currentObject,
  imageFor,
  IMAGE_ROOM,
  newBarcode,
  newImage,
  onItsOwn,
  selectBox,
  textWidth,
  type Size,
} from './objects.js'
import { numbersIn, placeNumbers, type NumberLook, type NumberPlace } from './page-numbers.js'
import { div, Pages, type Frame, type Point, type Zoom } from './pages.js'
import { clipboard } from './paste.js'
import type { Span } from './paths.js'
import { fillPages, FILLS, openPdfs, pdfPages, templateFrom } from './pdf-pages.js'
import * as places from './places.js'
import {
  boxOf,
  findNode,
  frameOf,
  insertOnPdf,
  isInBox,
  MOST_ON_PDF,
  NEW_LINE,
  newTextBox,
  textBeside,
} from './placing.js'
import { repeatTargetOf } from './repeating.js'
import { repair, rules } from './rules.js'
import { fromNode, nodes, toNode } from './schema.js'
import { cursorAt, currentPdfPage, isOnPdf, selectBetween, selectedPart, selectPart, settingsOf } from './select.js'
import { freeSlots } from './slots.js'
import { describeText, mergeSnapshots, type Question, type Snapshot, type TextSnapshot } from './snapshot.js'
import { readPart, Speaker, type Topic } from './speaker.js'
import { dropUnusedTabs } from './tabs.js'
import { targetAt } from './targets.js'
import { cursorBehind, deleteSelected, needLine } from './typing.js'
import { alone, apart, applyChange, undoPlugins, unnoticed } from './undo.js'

const { BODY, FIRST_HEADER, FOOTER, HEADER, isHeader, paragraphAt, storyAt, storyNode, storyStart, toPlace, toPosition } = places
type Story = places.Story

const undoOrRedo = keydownHandler(historyKeys)

/** How long pages of PDFs are taken apart at once while the editor searches, in milliseconds. */
const SLICE = 40

/** How large all attached files can be together, in bytes. Larger templates couldn't be opened again. */
const MOST_ATTACHED = 100_000_000

/** What ProseMirror doesn't know about the cursor. */
interface Cursor {
  /** Headers and footers are on every page. This is the one where they are being edited. */
  page: number
  /** At a wrapped line: whether the cursor is at its end, not at the start of the next one. */
  trailing: boolean
  /** Where on the line the cursor started when it moves up or down. */
  goal?: number
  /** Where somebody has clicked on a page of a PDF, if a part without text is selected there. */
  spot?: Point
}

/** What is shown while something is dragged, in the place of the cursor and the frame. */
interface Preview {
  /** A place in the text. */
  caret?: number
  frame?: Frame
  guide?: Parameters<Pages['setGuide']>[0]
}

interface FoundBoxes {
  page: ReturnType<Layout['page']>
  matches: Match[]
  boxes: Box[]
}

/**
 * One open document. ProseMirror looks after the text, the selection, undo and the clipboard in a hidden text field. The
 * engine works out where everything is on the pages, and `Pages` draws it.
 */
export class Editor {
  readonly scroller: HTMLElement
  readonly pages: Pages
  readonly files: Files
  readonly checks: Checks = new Checks(this)
  layout: Layout
  cursor: Cursor = { page: 0, trailing: false }
  caret: Caret | null = null
  readonly #workshop: Workshop
  readonly #onChange: (template: PdfTemplate) => void
  readonly #view: EditorView
  readonly #speaker: Speaker
  readonly #searchKeys: typeof undoOrRedo
  readonly #stop: (() => void)[] = []
  readonly #listeners = new Set<() => void>()
  /** What is added to the text for screen readers: its language, and the lines of the paragraph with the cursor. */
  #decorations = DecorationSet.empty
  #preview: Preview | undefined
  #isFocusing = false
  /** Where the cursor was in the text before it went to a header or footer. */
  #left: { page: number; pos: number } | undefined
  /** Whether a mouse button is held down on the pages. */
  #isPressed = false
  /** Whether the pages had to be scrolled for the last change to be seen. */
  #hasScrolled = false
  #search: Search | undefined
  #matches: { doc: Node; search: Search; pageCount: number; list: Match[] } | undefined
  readonly #found = new Map<number, FoundBoxes>()
  #showNames = false
  #question: Snapshot['question']
  /** Pages of PDFs that are being taken apart, and when the last of them are ready. */
  readonly #opening = new Set<Node>()
  #opened: Promise<void> | undefined
  /** Until the text of all pages is known, so that it can be searched. */
  #openedAll: Promise<void> | undefined
  /** How many things are being loaded. */
  #loading = 0
  #notice: string | undefined
  #failure: unknown
  #snapshot: Snapshot
  /** What is known about the text, so that scrolling doesn't have to find it out again. */
  #described: { state: EditorState; text: TextSnapshot } | undefined

  /** Opens a template in an element, which has to be a scroll container. */
  static async open(
    template: PdfTemplate,
    scroller: HTMLElement,
    onChange: (template: PdfTemplate) => void,
  ): Promise<Editor> {
    const { assets } = workshopOf(template)
    const { document } = template
    // The one for symbols is there also if the template says nothing about fonts for letters that the others don't have.
    await assets.need([...fontsIn(document), SYMBOLS])
    const engine = await Engine.start(assets, { withPdfs: false })
    await openPdfs(assets, engine, document)
    const editor = new Editor(engine, template, scroller, onChange)
    await editor.#opened
    return editor
  }

  private constructor(
    engine: Engine,
    template: PdfTemplate,
    scroller: HTMLElement,
    onChange: (template: PdfTemplate) => void,
  ) {
    const given = EditorState.create({ doc: toNode(template.document) })
    const { doc } = releaseLabels(repair(given) ?? given.tr)
    this.#workshop = workshopOf(template)
    this.files = new Files(this.#workshop.assets, engine)
    this.layout = new Layout(engine, doc, false)
    this.scroller = scroller
    this.#onChange = onChange
    this.pages = new Pages(scroller, this.layout, this.files)
    this.#speaker = new Speaker(scroller)
    const helpers: Helpers = {
      ask: (about) => () => {
        this.ask(about)
        return true
      },
      selectNext: (direction) => () => {
        selectNext(this, direction)
        return true
      },
    }
    this.#searchKeys = keydownHandler(searchKeys(helpers))
    this.#view = new EditorView(div('pte-input', this.pages.sheet), {
      state: EditorState.create({
        doc,
        selection: cursorAt(doc, storyStart(doc, BODY)),
        plugins: [
          rules(() => this.#makeRoomOnPdf()),
          clipboard({
            settings: () => settingsOf(this.state),
            pasteTarget: () => {
              return { styles: settingsOf(this.state).styles, fontFor: this.files.fontFor, room: textWidth(this.state) }
            },
            imageAddress: this.files.dataOf,
            insertImages: (files) => void this.insertImages(files),
            insertOnPdf: (object) => insertOnPdf(this, object, { finish: (tr) => introduceCopies(tr, this.state.doc) }),
            makeRoomOnPdf: () => this.#makeRoomOnPdf(),
            adoptImages: (images, rtf) => this.#adoptImages(images, rtf),
            notify: (notice) => this.notify(notice),
          }),
          keymap(commandKeys(helpers)),
          ...undoPlugins(),
        ],
      }),
      attributes: {
        role: 'textbox',
        'aria-multiline': 'true',
        'aria-label': 'Document',
        'aria-description': 'Press F1 for a list of keyboard shortcuts.',
        tabindex: '0',
        spellcheck: 'false',
        autocorrect: 'off',
      },
      decorations: () => this.#decorations,
      dispatchTransaction: (tr) => this.#apply(tr),
      handleKeyDown: (_view, event) => this.#handleKey(event),
      handleScrollToSelection: () => true,
      handleDOMEvents: {
        focus: () => this.#showFocus(true),
        blur: () => this.#showFocus(false),
      },
    })
    // Before each of its updates, React goes through everything in an editable element to remember the selection there.
    // That takes longer than anything else in a long document, and this editor looks after its selection itself.
    Object.defineProperty(this.#view.dom, 'contentEditable', { value: 'inherit' })
    this.#snapshot = this.#describe()
    this.#show(this.state)

    const paint = () => {
      this.#paint()
      this.#announce()
    }
    scroller.addEventListener('scroll', paint, { passive: true })
    const observer = new ResizeObserver(paint)
    observer.observe(scroller)
    this.#stop.push(
      () => scroller.removeEventListener('scroll', paint),
      () => observer.disconnect(),
      listenToMouse(this),
      () => this.#speaker.stop(),
      () => this.#view.destroy(),
      () => this.pages.destroy(),
      () => this.files.destroy(),
    )
    paint()
  }

  destroy(): void {
    this.checks.stop()
    for (const stop of this.#stop.splice(0)) stop()
    this.#listeners.clear()
    this.#showFocus(false)
  }

  get state(): EditorState {
    return this.#view.state
  }

  /** Whether the template comes from a PDF that somebody has signed. */
  get isSigned(): boolean {
    return this.#workshop.assets.isSigned
  }

  /** Whether something is still on its way, such as a font. */
  get isBusy(): boolean {
    return this.#loading > 0
  }

  /** Prints a value like in the PDF. */
  readonly print: Print = (value, format) => this.files.printerFor(settingsOf(this.state).language)(value, format)

  /** Whether the body, a header or a footer is being edited. */
  get story(): Story {
    return storyAt(this.state.selection.$head)
  }

  focus(): void {
    this.#isFocusing = true
    this.#view.focus()
    this.#isFocusing = false
  }

  /**
   * Does what a key also does outside of the text, such as "Undo". In a field, that's only for what is in the field. Gives
   * false if the key does nothing.
   */
  pressOutside(event: KeyboardEvent, isInField: boolean): boolean {
    return this.#searchKeys(this.#view, event) || (!isInField && undoOrRedo(this.#view, event))
  }

  /** Runs a command. People take it back on its own, unless it only goes on with the one before. */
  run(command: Command, goesOn: boolean = false): void {
    const change = goesOn ? command : alone(command)
    change(this.state, (tr) => this.#apply(tr), this.#view)
  }

  setShowNames(showNames: boolean): void {
    this.#showNames = showNames
    this.#layOut(() => this.layout.update(this.state.doc, showNames))
  }

  /** Lays out the same text in another way. The cursor may have to go to another page then. */
  #layOut(run: () => void): void {
    if (!this.#view.isDestroyed && this.#attempt(run)) this.#apply(this.state.tr)
  }

  /** Changes how large the pages are. The point under the mouse stays where it is, if there's one. */
  setZoom(zoom: Zoom, center?: { clientX: number; clientY: number }): void {
    this.pages.setZoom(zoom, center)
    this.#paint()
    this.#announce()
    this.#speaker.say('zoom', `Zoom ${Math.round(this.pages.zoom * 100)}%`)
  }

  /** Starts a new engine after a failure. The text, the selection and the undo history are still there. */
  async restart(): Promise<void> {
    const engine = await Engine.start(this.#workshop.assets, { withPdfs: false })
    this.files.setEngine(engine)
    this.layout = new Layout(engine, this.state.doc, this.#showNames)
    this.layout.setExtraPages(this.#missingPages(this.state.doc, this.story))
    this.#failure = undefined
    this.#show(this.state)
    this.#paint()
    this.#announce()
    this.focus()
  }

  // For React's `useSyncExternalStore`.

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener)
    return () => this.#listeners.delete(listener)
  }

  readonly getSnapshot = (): Snapshot => this.#snapshot

  #announce(): void {
    const next = mergeSnapshots(this.#snapshot, this.#describe())
    if (next === this.#snapshot) return
    this.#snapshot = next
    for (const listener of this.#listeners) listener()
  }

  #describe(): Snapshot {
    const { state, layout, pages } = this
    const { from, to } = state.selection
    const matches = this.#findMatches()
    const current = matches.findIndex((match) => match.from === from && match.to === to)
    const page = Math.min(this.pageInView, layout.pageCount - 1)
    if (this.#described?.state !== state) this.#described = { state, text: describeText(state) }
    return {
      ...this.#described.text,
      showNames: this.#showNames,
      page,
      isPdfPage: this.#failure === undefined && layout.page(page).pdf !== undefined,
      // The tools for a header move the pages. While somebody drags the mouse over them, that would select something else.
      toolsFor: this.#isPressed ? this.#snapshot.toolsFor : this.story,
      pageCount: layout.pageCount,
      zoom: pages.zoom,
      zoomChoice: pages.zoomChoice,
      fonts: this.files.fonts,
      find: this.#search && {
        query: this.#search.query,
        count: matches.length,
        current: current < 0 ? undefined : current,
      },
      question: this.#question,
      isBusy: this.isBusy,
      notice: this.#notice,
      failure: this.#failure,
    }
  }

  /** Opens the small window or the search bar that goes with a question. If several things could be meant, `target` says which. */
  ask(about: Question, target?: number): void {
    this.#question = { about, target }
    this.#announce()
  }

  /** Says that something didn't work. Without a text, the last message goes away. */
  notify(notice: string | undefined): void {
    this.#notice = notice
    if (notice) this.say('notice', notice)
    this.#announce()
  }

  /** Tells screen readers something that others see. */
  say(about: Topic, words: string): void {
    this.#speaker.say(about, words)
  }

  /** Whether a mouse button is held down on the pages. */
  setPressed(isPressed: boolean): void {
    if (isPressed === this.#isPressed) return
    this.#isPressed = isPressed
    if (isPressed) return
    // What people see now has to stay where it is when the tools change.
    this.#hasScrolled = false
    this.#announce()
  }

  /** Shows that something is going on until it's done. */
  async #during<T>(work: Promise<T>): Promise<T> {
    this.#loading++
    this.#announce()
    try {
      return await work
    } finally {
      this.#loading--
      this.#announce()
    }
  }

  // Changing and drawing

  #apply(transaction: Transaction): void {
    if (this.#view.isDestroyed) return
    const before = this.state
    const oldPage = this.#pageOfCursor
    this.#hasScrolled = false
    // ProseMirror only knows how to cut text, not whole tables.
    const tr = transaction.getMeta('uiEvent') === 'cut' ? apart(deleteSelected(before).scrollIntoView()) : transaction
    const { state: next, transactions } = applyChange(before, tr)
    const { doc } = next
    const wanted = storyAt(next.selection.$head)
    if ((doc !== before.doc || wanted !== BODY || this.layout.extraPages > 0) && !this.#attempt(() => this.#layOutFor(doc, wanted))) return
    const cursor = tr.getMeta('cursor') as Partial<Cursor> | undefined
    const { page, trailing } = this.cursor
    const oldStory = storyAt(before.selection.$head)
    if (oldStory === BODY) this.#left = { page, pos: before.selection.head }
    for (const { mapping } of transactions) if (this.#left) this.#left.pos = mapping.map(this.#left.pos)
    // The first page can become one of a PDF, which doesn't have its header. Then the cursor goes back to the text.
    const isVisible = this.#pageWith(doc, wanted) !== undefined
    const state = isVisible ? next : next.apply(next.tr.setSelection(cursorAt(doc, this.#left?.pos ?? storyStart(doc, BODY))))
    const { selection } = state
    const story = storyAt(selection.$head)
    if (story === BODY) this.#left = undefined
    const hasMoved = !selection.eq(before.selection)
    if (hasMoved) this.#question = undefined
    this.cursor = {
      page: this.#pageWith(doc, story, cursor?.page ?? (story === oldStory ? page : this.pages.current))!,
      // The cursor stays with the letter that was just typed.
      trailing: cursor?.trailing ?? (hasMoved ? tr.docChanged : trailing),
      goal: cursor?.goal,
      spot: cursor ? cursor.spot : hasMoved || tr.docChanged ? undefined : this.cursor.spot,
    }
    this.#show(state, transactions)
    this.checks.follow(transactions)
    this.#paint()
    if (tr.scrolledIntoView) this.#scrollToSelection()
    if (doc !== before.doc && !tr.getMeta(FILLS)) {
      this.#onChange(makeTemplate(() => templateFrom(doc, this.files.pdfs), this.#workshop))
    }
    const old = this.#snapshot
    this.#announce()
    if (!tr.getMeta(FILLS)) {
      const pages = { oldPage, page: this.#pageOfCursor }
      this.#speaker.follow({ before, after: state, transactions, old, next: this.#snapshot, ...pages })
    }
    const mayNeedFonts = tr.getMeta('paste') || doc.attrs.settings !== before.doc.attrs.settings
    if (mayNeedFonts) void this.#loadFonts(fontsIn(fromNode(doc)))
  }

  /** Gives the text field another text or selection. The paragraph with the cursor has the same lines there as on the page. */
  #show(state: EditorState, transactions: readonly Transaction[] = []): void {
    const { $head, head } = state.selection
    if (this.#view.composing) {
      // Letters that are put together from several keys must not be disturbed.
      for (const { mapping, doc } of transactions) this.#decorations = this.#decorations.map(mapping, doc)
    } else {
      const { page, trailing } = this.cursor
      const lines = $head.parent.isTextblock ? this.layout.lines(storyAt($head), page, toPlace($head).paragraph) : null
      const lineEnd = trailing ? head : undefined
      const shown = lines ? showLines(state.doc, $head.before(), lines, lineEnd) : []
      this.#decorations = DecorationSet.create(state.doc, [...describeStories(state.doc), ...shown])
    }
    this.#view.updateState(state)
  }

  /** Takes the pages of PDFs apart that can be seen, so that they can be edited. */
  #openPages(): void {
    const { layout, pages } = this
    const { pdfs } = this.files
    if (pdfs.size === 0 || this.#failure) return
    const shown = pages.drawn.flatMap((page) => layout.page(page).pdf ?? [])
    for (const pdf of new Set(shown.map(({ source }) => pdfs.get(source)!))) {
      // A page that can't be read closes its PDF. The others go on.
      if (!pdf.isOpen) pdf.open().then(() => this.#paint(), (error: unknown) => console.error(error))
    }
    const blocks = new Set(shown.map(({ block }) => block))
    const found = this.#takeApart(this.#closedPages().filter(([block]) => blocks.has(block)))
    if (found.size > 0) this.#opened = this.#fillPages(found)
  }

  /** The pages of PDFs that weren't taken apart yet, but could be. */
  #closedPages(): [block: number, Node][] {
    const { pdfs } = this.files
    if (pdfs.size === 0) return []
    return [...pdfPages(this.state.doc)].flatMap(([block, { node }]) => {
      const { source, page, isOpen } = node.attrs
      return isOpen || this.#opening.has(node) || pdfs.get(source)!.isWhole(page) ? [] : [[block, node]]
    })
  }

  /** Finds out what is on some pages, but not on all of them if that takes longer than the time that is given. */
  #takeApart(pages: [block: number, Node][], time: number = Infinity): Map<Node, PageParts> {
    const found = new Map<Node, PageParts>()
    // Letters that are put together from several keys must not be disturbed.
    if (this.#view.composing) return found
    const start = performance.now()
    for (const [, node] of pages) {
      const pdf = this.files.pdfs.get(node.attrs.source)!
      const parts = pdf.isOpen ? pdf.takeApart(node.attrs.page) : undefined
      if (parts) found.set(node, parts)
      if (performance.now() - start > time) break
    }
    return found
  }

  async #fillPages(found: Map<Node, PageParts>): Promise<void> {
    const { files } = this
    for (const node of found.keys()) this.#opening.add(node)
    files.updateFonts()
    const substitutes = Object.assign({}, ...[...files.pdfs.values()].map((pdf) => pdf.substitutes)) as Record<string, string>
    // PDFs don't have to contain the fonts that every program knows, such as Helvetica.
    const fonts = [...Object.values(substitutes), ...fontsIn([...found.values()])]
    await (files.hasFonts(fonts) ? undefined : this.#loadFonts(fonts))
    for (const node of found.keys()) this.#opening.delete(node)
    if (this.#view.isDestroyed) return
    const selected = selectedPart(this.state)?.node
    const { spot } = this.cursor
    this.#apply(fillPages(this.state.tr, found, substitutes))
    // Now it's known what somebody has clicked on in the meantime.
    if (spot && selected && found.has(selected)) this.#goTo(spot)
  }

  #goTo(spot: Point): void {
    const target = targetAt(this, spot)
    if (target.kind === 'part' || target.kind === 'object') return this.selectObject(target.pos, { spot })
    const place = this.placeAt(spot)
    if (place) this.select(place.pos, place.pos, { trailing: place.trailing })
  }

  /** Takes all pages apart, little by little. Until then, nobody knows the text on those that weren't shown yet. */
  #openAll(): Promise<void> {
    const open = async () => {
      while (!this.#view.isDestroyed && !this.#failure && this.#closedPages().length > 0) {
        await Promise.all([...this.files.pdfs.values()].map((pdf) => pdf.open()))
        const found = this.#takeApart(this.#closedPages(), SLICE)
        if (found.size > 0) await this.#fillPages(found)
        await new Promise((resolve) => setTimeout(resolve))
      }
    }
    this.#openedAll ??= this.#during(open()).finally(() => (this.#openedAll = undefined))
    return this.#openedAll
  }

  /** Lays out what has changed. One more page than there are shows a header or footer that would be on none of them. */
  #layOutFor(doc: Node, story: Story): void {
    const { layout } = this
    layout.update(doc, this.#showNames)
    layout.setExtraPages(this.#missingPages(doc, story))
  }

  /** How many pages a document would need more until one of them shows a header or footer. If none ever does, that's 0 too. */
  #missingPages(doc: Node, story: Story): number {
    // Only those of the other pages can be missing, if there's just the first one.
    if (story === BODY || story >= FIRST_HEADER || !places.hasFirstPage(doc)) return 0
    const isOwn = places.blocksOf(storyNode(doc, BODY)).map(({ node }) => node.type !== nodes.pdf_page)
    // What comes after a page of a PDF starts a new one. So only text at the start needs a look at its pages.
    const next = isOwn.indexOf(false)
    if (!isOwn[0] || (next >= 0 && isOwn.indexOf(true, next) >= 0)) return 0
    const { layout } = this
    const hasMore = layout.pageCount - layout.extraPages > 1 && !layout.page(1).pdf
    return hasMore ? 0 : 1
  }

  /** Whether there are pages that show a header or footer, or would be if the text were longer. */
  canShow(story: Story, doc: Node = this.state.doc): boolean {
    return this.#pageWith(doc, story) !== undefined || this.#missingPages(doc, story) > 0
  }

  /** The page that is closest to the wanted one among those that show a story, if there's any. */
  #pageWith(doc: Node, story: Story, wanted: number = 0): number | undefined {
    const { layout } = this
    const last = layout.pageCount - 1
    const page = Math.min(wanted, last)
    if (story === BODY) return page
    // Pages of PDFs have no header or footer.
    if (!places.hasOwnPages(doc)) return undefined
    const [start, end] = !places.hasFirstPage(doc) ? [0, last] : story >= FIRST_HEADER ? [0, 0] : [1, last]
    const hasStory = (page: number) => page >= start && page <= end && !layout.page(page).pdf
    for (let distance = 0; distance <= last; distance++) {
      const found = [page + distance, page - distance].find(hasStory)
      if (found !== undefined) return found
    }
    return undefined
  }

  /** Runs something that needs the engine. If that fails, the text stays as it was, and the user can try again. */
  #attempt(run: () => void): boolean {
    if (this.#failure) return false
    try {
      run()
      return true
    } catch (error) {
      console.error(error)
      this.#failure = error
      this.#announce()
      return false
    }
  }

  #paint(): void {
    this.#attempt(() => {
      const { doc } = this.state
      const { story, layout, pages, cursor } = this
      pages.paint(layout, doc)
      this.scroller.dataset.editing = story === BODY ? 'body' : isHeader(story) ? 'header' : 'footer'
      pages.mark(this.#selectedBoxes(), (page) => this.#foundBoxes(page))
      const $head = headOf(this)
      // There are pages of PDFs without any text.
      this.caret = $head.parent.isTextblock ? layout.caret(story, cursor.page, toPlace($head, cursor.trailing)) : null
      this.#paintOverlay()
      this.#alignInput()
    })
    this.#openPages()
  }

  /** Shows the cursor and what is around the current object, or where something would go that is being dragged. */
  #paintOverlay(): void {
    const { state, story, layout, pages, cursor } = this
    const { caret, frame, guide } = this.#preview ?? {}
    const target = caret === undefined ? undefined : toPlace(state.doc.resolve(caret))
    const usual = state.selection.empty ? this.caret : (this.spot ?? null)
    pages.setCaret(target ? layout.caret(story, cursor.page, target) : usual)
    pages.setFrame(frame ?? this.#frame())
    pages.setGuide(guide ?? null)
    pages.setSlots(this.#preview ? [] : freeSlots(this))
    this.scroller.toggleAttribute('data-dragging', this.#preview !== undefined)
  }

  setPreview(preview: Preview | undefined): void {
    if (!preview && !this.#preview) return
    this.#preview = preview
    this.#attempt(() => this.#paintOverlay())
  }

  /** The frame around what is selected apart from text, or around the text box or the text of a PDF with the cursor. */
  #frame(): Frame | null {
    const { state, caret, pages } = this
    const part = selectedPart(state)
    const object = part ? { ...part, isSelected: true } : currentObject(state)
    const block = object ? undefined : places.frameAround(state.selection.$head)
    const { node, pos } = object ?? block ?? {}
    if (!node || pos === undefined) return null
    const place = boxOf(this, pos, block && caret ? [caret.page] : pages.drawn)
    const frame = place && frameOf(node, place.page, place.box)
    return frame ? { ...frame, ...(object && !object.isSelected && { kind: 'text' }) } : null
  }

  #selectedBoxes(): (page: number) => Box[] {
    const { layout, story } = this
    const { selection, doc } = this.state
    const isHere = (page: number) => story === BODY || page === this.cursor.page
    const layersOf = (page: number) => (isHere(page) ? layout.page(page).layers : [])
    if (selection instanceof CellSelection) {
      const selected = new Set<number>()
      selection.forEachCell((_cell, pos) => selected.add(paragraphAt(doc, story, pos + 2)))
      return (page) =>
        layersOf(page).flatMap(({ cells }) =>
          cells.flatMap(({ x, y, width, height, ...cell }): Box[] => {
            return cell.story === story && selected.has(cell.paragraph) ? [[x, y, width, height]] : []
          }),
        )
    }
    if (selection.empty || selection instanceof NodeSelection) return () => []
    const [from, to] = [toPlace(selection.$from), toPlace(selection.$to)]
    return (page) => {
      if (!isHere(page)) return []
      const objects = layersOf(page).flatMap((layer) =>
        layer.objects.flatMap((view): Box[] => {
          const pos = view.story === story ? places.objectPosition(doc, story, view.object)! : -1
          // Those on pages of PDFs stay if the text is deleted.
          const isInside = pos > selection.from && pos < selection.to && !places.pdfPageAround(doc.resolve(pos))
          return isInside ? [[view.x, view.y, view.width, view.height]] : []
        }),
      )
      return [...layout.selection(story, page, from, to), ...objects]
    }
  }

  #scrollToSelection(hasContext: boolean = false): void {
    const { selection } = this.state
    const object = selection instanceof NodeSelection ? findNode(this, selection.from) : undefined
    const [x, y, , height] = object?.box ?? [0, 0, 0, 0]
    const target = object ? { page: object.page, x, y, height } : this.caret
    if (!target || !this.pages.scrollTo(target, { hasContext, isAtEdge: this.story !== BODY })) return
    this.#hasScrolled = true
    this.#paint()
  }

  /** Keeps the pages where they are on the screen when their window has become this much lower at the top. */
  shift(distance: number): void {
    if (this.#view.isDestroyed) return
    // Otherwise, they have just come to another place anyway.
    if (!this.#hasScrolled) this.scroller.scrollTop += distance
    if (this.story !== BODY) this.#scrollToSelection()
  }

  /** Keeps the browser's own cursor, which is invisible, under ours. Input-method windows open there. */
  #alignInput(): void {
    const caret = this.caret ?? this.spot
    if (!caret || !this.#view.hasFocus()) return
    const wanted = this.pages.onScreen(caret)
    const current = this.#view.coordsAtPos(this.state.selection.head, this.cursor.trailing ? -1 : 1)
    const { style } = this.#view.dom
    style.left = `${(parseFloat(style.left) || 0) + wanted.left - current.left}px`
    style.top = `${(parseFloat(style.top) || 0) + wanted.top - current.top}px`
  }

  #showFocus(hasFocus: boolean): boolean {
    this.scroller.toggleAttribute('data-focused', hasFocus)
    if (!hasFocus) return false
    // Browsers scroll to the text field when the Tab key leads there. But it's invisible, and can be far away.
    const place = this.#isFocusing ? undefined : this.pages.scrolled
    requestAnimationFrame(() => {
      if (this.#stop.length === 0) return
      if (place) {
        this.scroller.scrollTo(place)
        this.#paint()
      }
      this.#alignInput()
    })
    return false
  }

  // Selecting

  select(anchor: number, head: number, cursor: Partial<Cursor> = {}): void {
    const { state } = this
    const selection = selectBetween(state.doc, anchor, head)
    this.#apply(state.tr.setSelection(selection).setMeta('cursor', { trailing: false, ...cursor }).scrollIntoView())
  }

  /** `spot` is where somebody has clicked. If it says on which page the object is instead, that comes into view. */
  selectObject(pos: number, { spot, page }: Partial<Pick<Cursor, 'spot' | 'page'>> = {}): void {
    const { tr, doc } = this.state
    tr.setSelection(NodeSelection.create(doc, pos)).setMeta('cursor', { spot, page })
    this.#apply(page === undefined ? tr : tr.scrollIntoView())
  }

  /** Says where the selected object is, for people who can't see it. */
  sayPosition(): void {
    const found = findNode(this, this.state.selection.from)
    if (found) this.#speaker.sayPosition(found.box[0], found.box[1], settingsOf(this.state))
  }

  /** Selects a part of the document and scrolls there. The focus stays where it is. */
  show({ from, to }: Span): void {
    const { tr, doc } = this.state
    const story = storyAt(doc.resolve(from))
    if (!this.canShow(story)) return
    const page = this.pageInView
    this.#leave(tr, story)
    const selection = selectPart(tr.doc, tr.mapping.map(from), tr.mapping.map(to))
    this.#apply(unnoticed(tr.setSelection(selection).setMeta('cursor', { page, trailing: false }), this.state))
    this.#scrollToSelection(true)
  }

  /** The cursor where somebody has clicked on a page of a PDF, and there's no text but room for some. */
  get spot(): Caret | undefined {
    const { spot } = this.cursor
    const { type, attrs } = selectedPart(this.state)?.node ?? {}
    if (!spot || !attrs || (type === nodes.pdf_shape && Math.min(attrs.width, attrs.height) < NEW_LINE)) return undefined
    return { page: spot.page, x: spot.x, y: spot.y - NEW_LINE / 2, height: NEW_LINE, rtl: false }
  }

  /** Where the mouse is on a page. Headers and footers are only edited on one page at a time. */
  pointAt({ clientX, clientY }: { clientX: number; clientY: number }, page?: number): Point {
    return this.pages.pointAt(clientX, clientY, page)
  }

  /** The place in the text that is closest to a point. `beside` is a paragraph in the same text box. */
  placeAt({ page, x, y }: Point, beside?: number): { pos: number; trailing: boolean; onText: boolean } | undefined {
    const { story, cursor, layout, state, pages } = this
    const isElsewhere = story !== BODY && page !== cursor.page
    // On another page, a header is searched from the closest edge of its own page.
    const { height } = pages.sizeOf(cursor.page)
    const at = isElsewhere ? { page: cursor.page, y: page < cursor.page ? 0 : height } : { page, y }
    const hit = layout.hit(story, at.page, x, at.y, beside)
    if (!hit) return undefined
    return { pos: toPosition(state.doc, story, hit.place), trailing: hit.place.trailing, onText: hit.onText }
  }

  /** The page with the cursor if that can be seen, or else the one in the middle of the window. */
  get pageInView(): number {
    const { caret, pages } = this
    return caret && pages.shows(caret) ? caret.page : pages.current
  }

  get #pageOfCursor(): number {
    return (this.caret ?? this.cursor).page
  }

  /** The number of the paragraph around a position, as the engine counts. */
  paragraphAt(pos: number): number {
    return toPlace(this.state.doc.resolve(pos)).paragraph
  }

  /** The header or footer of another page, if the one of this page is being edited. */
  storyOn(page: number): Story {
    const { story, state } = this
    if (story === BODY) return BODY
    return isHeader(story) ? places.headerOn(state.doc, page) : places.footerOn(state.doc, page)
  }

  /** Goes to the header or footer of a page, or back to the body. If there's text around a point, the cursor goes there. */
  enter(story: Story, page: number, point?: Point): void {
    const isThere = !point && story !== BODY && story === this.story && page === this.cursor.page
    if (!isThere) this.#apply(unnoticed(this.#goToStory(this.state.tr, story, page, point), this.state))
    this.focus()
  }

  /** Does the same as a part of another change. */
  #goToStory(tr: Transaction, story: Story, page: number, point?: Point): Transaction {
    this.#leave(tr, story)
    const place = point && this.layout.hit(story, page, point.x, point.y)?.place
    let pos = storyStart(tr.doc, story)
    if (place) pos = toPosition(tr.doc, story, place)
    else if (story === BODY) pos = this.#placeOnPage(tr, page)
    else if (storyNode(tr.doc, story).childCount === 0) needLine(tr, story)
    tr.setSelection(cursorAt(tr.doc, pos)).setMeta('cursor', { page, trailing: place?.trailing ?? false })
    // The point is where somebody has just clicked, so it can be seen.
    return place ? tr : tr.scrollIntoView()
  }

  /** Where the cursor goes on a page when it comes from a header or footer: where it was before, or to the start. */
  #placeOnPage(tr: Transaction, page: number): number {
    const { layout } = this
    const left = this.#left && tr.mapping.map(this.#left.pos)
    if (left !== undefined && (this.#left?.page === page || layout.isExtra(page))) return left
    const { top, pdf } = layout.page(page)
    const hit = layout.hit(BODY, page, 0, top)
    if (hit) return toPosition(tr.doc, BODY, hit.place)
    return pdf ? pdfPages(tr.doc).get(pdf.block)!.pos + 1 : storyStart(tr.doc, BODY)
  }

  /**
   * When the cursor goes somewhere else, tabs that lead to no text don't stay behind in a header or footer, and no empty
   * lines in one that wasn't used.
   */
  #leave(tr: Transaction, next: Story): void {
    const old = this.story
    const isThere = places.stories.indexOf(old) < tr.doc.childCount
    if (old === next || old === BODY || !isThere) return
    dropUnusedTabs(tr, old)
    if (!places.isEmpty(tr.doc, old)) return
    const start = storyStart(tr.doc, old)
    tr.delete(start, start + storyNode(tr.doc, old).content.size)
  }

  /** Opens a link on a page. In a PDF, it can lead to another page. */
  follow(link: string, page: number): void {
    const { layout, state } = this
    const wanted = /^#page=(\d+)$/.exec(link)?.[1]
    if (wanted === undefined) return void window.open(link, '_blank', 'noopener')
    const blocks = pdfPages(state.doc)
    const { source } = blocks.get(layout.page(page).pdf?.block ?? -1)?.node.attrs ?? {}
    const isTarget = ({ attrs }: Node) => attrs.source === source && attrs.page === Number(wanted) - 1
    const [block] = [...blocks].find(([, { node }]) => isTarget(node)) ?? []
    for (let i = 0; block !== undefined && i < layout.pageCount; i++) {
      if (layout.page(i).pdf?.block === block) return this.pages.scrollToPage(i)
    }
  }

  /**
   * Goes to something that repeats or has a condition, and opens the window for that. `mark` is what its mark on the page
   * says: the story, and which parts of it.
   */
  openMark(mark: string, about: Question, page: number): void {
    const [story, first, last] = mark.split(' ').map(Number) as [Story, number, number]
    if (story !== this.story || (story !== BODY && page !== this.cursor.page)) this.enter(story, page)
    const { doc, selection } = this.state
    const parts = places.partsOf(doc, story)
    const [from, to] = [parts[first], parts[last]]
    if (!from || !to) return
    const start = storyStart(doc, story)
    const [anchor, head] = [start + from.pos, start + to.pos + to.node.nodeSize]
    const isInside = selection.from >= anchor && selection.to <= head
    this.focus()
    if (from.node.isInline) this.select(anchor, head)
    else if (first !== last) this.select(places.cursorNear(doc, anchor, 1).pos, places.cursorNear(doc, head, -1).pos)
    else if (places.isObject(from.node)) this.selectObject(anchor)
    else if (!isInside) this.#apply(this.state.tr.setSelection(cursorAt(doc, anchor + 1)))
    this.ask(about, about === 'condition' ? conditionTargetOf(this.state, from) : repeatTargetOf(this.state, from))
  }

  /** Runs a command that can change which header and footer a page has. The cursor stays in the header or footer of its page. */
  runForPages(command: Command): void {
    const { story, cursor } = this
    const follow = (tr: Transaction): Transaction => {
      if (story === BODY) return tr
      const { doc, selection } = tr
      const next = isHeader(story) ? places.headerOn(doc, cursor.page) : places.footerOn(doc, cursor.page)
      // If it's the same one, the page can still be another one: the one that was only there to show it may be gone.
      return next === storyAt(selection.$head) ? tr.scrollIntoView() : this.#goToStory(tr, next, cursor.page)
    }
    this.run((state, dispatch) => command(state, (tr) => dispatch?.(follow(tr))))
  }

  /** Gives the first page a header and footer of its own, or not. */
  setDifferentFirstPage(isDifferent: boolean): void {
    this.runForPages(setFirstPage(isDifferent))
    if (this.story !== BODY) this.focus()
  }

  /** Moves the page numbers to a place, or adds some there, and goes to the one on the page in view. */
  placeNumbers(place: NumberPlace, look: NumberLook, isOnFirst: boolean): void {
    const page = this.pageInView
    const { place: old, isOnFirst: wasOnFirst } = this.#snapshot.pageNumbers ?? {}
    const isThere = old?.kind === place.kind && old.side === place.side && wasOnFirst === isOnFirst
    const goThere = (tr: Transaction): Transaction => {
      const { doc } = tr
      const wanted: Story[] = place.kind === 'header' ? [places.headerOn(doc, page), HEADER] : [places.footerOn(doc, page), FOOTER]
      const story = wanted.find((story) => numbersIn(doc, story).length > 0 && this.canShow(story, doc))
      if (story !== undefined) {
        this.#leave(tr, story)
        const { to } = numbersIn(tr.doc, story)[0]!
        tr.setSelection(cursorAt(tr.doc, to)).setMeta('cursor', { page, trailing: true })
      }
      return tr.scrollIntoView()
    }
    if (isThere) this.#apply(goThere(this.state.tr))
    else this.run((state, dispatch) => placeNumbers(place, look, isOnFirst)(state, (tr) => dispatch?.(goThere(tr))))
    this.focus()
  }

  /** Takes everything out of a header or footer. */
  clearStory(story: Story): void {
    const name = storyName(this.state.doc, story)
    this.run(clearStory(story))
    // It can be on another page.
    this.notify(`${name} removed.`)
  }

  #handleKey(event: KeyboardEvent): boolean {
    const { key } = event
    if (key === 'Escape') return this.#stepOut()
    if ((key === 'Backspace' || key === 'Delete') && this.removeSelected()) return true
    if (key === 'Tab' && this.state.selection instanceof NodeSelection && !isInTable(this.state)) {
      selectNext(this, event.shiftKey ? -1 : 1)
      return true
    }
    if (deletesBack(event) && this.state.selection.empty && !this.cursor.trailing) {
      // At the start of a line, browsers would only delete the line break of the text field.
      this.cursor = { ...this.cursor, trailing: true }
      this.#show(this.state)
    }
    const move = moveFor(event)
    if (move === undefined) return false
    this.#attempt(() => moveCursor(this, move, event.shiftKey))
    return true
  }

  /** Deletes the selected object. On a page of a PDF, the cursor goes to the text next to it. */
  removeSelected(): boolean {
    if (!(this.state.selection instanceof NodeSelection)) return false
    if (this.state.selection.node.type === nodes.pdf_page) {
      this.notify('To delete this page, choose “Delete this page” in the menu “Page”.')
      return true
    }
    const beside = textBeside(this)
    this.run((state, dispatch) => {
      const tr = deleteSelected(state)
      if (beside !== undefined) tr.setSelection(cursorAt(tr.doc, tr.mapping.map(beside)))
      dispatch?.(tr.scrollIntoView())
      return true
    })
    return true
  }

  /** Goes from the text in a shape to the shape, from there to the text around it, and from a header to the page. */
  #stepOut(): boolean {
    const { selection } = this.state
    if (selection instanceof NodeSelection) {
      const next = textBeside(this) ?? cursorBehind(selection).anchor
      this.select(next, next)
    } else if (places.boxAround(selection.$head) !== undefined) {
      this.run(selectBox)
    } else if (this.story !== BODY) {
      this.enter(BODY, this.cursor.page)
    } else {
      return false
    }
    return true
  }

  // Searching

  /** What was found where people can see it. */
  #findMatches(): Match[] {
    const { doc } = this.state
    const { pageCount } = this.layout
    const search = this.#search
    if (!search) return []
    const known = this.#matches
    if (known?.doc === doc && known.search === search && known.pageCount === pageCount) return known.list
    const list = search.find(doc, (story) => this.canShow(story))
    this.#matches = { doc, search, pageCount, list }
    return list
  }

  /** Marks a text everywhere and goes to the first one from the cursor on. Without a query, the marks go away. */
  find(query: Query | undefined): void {
    const search = query && new Search(query)
    this.#search = search
    const isFound = this.#goToMatch()
    this.#sayMatch()
    if (!query?.text || this.#closedPages().length === 0) return
    const finish = () => {
      if (this.#search !== search) return
      if (!isFound) this.#goToMatch()
      this.#sayMatch()
    }
    this.#openAll().then(finish, (error: unknown) => console.error(error))
  }

  #goToMatch(): boolean {
    const { from } = this.state.selection
    const matches = this.#findMatches()
    const next = matches.find((match) => match.from >= from) ?? matches[0]
    if (next) this.select(next.from, next.to)
    else {
      this.#paint()
      this.#announce()
    }
    return next !== undefined
  }

  findNext(direction: 1 | -1): void {
    const { from, to } = this.state.selection
    const matches = this.#findMatches()
    const next = matches.find((match) => match.from >= to) ?? matches[0]
    const last = matches.filter((match) => match.to <= from).at(-1) ?? matches.at(-1)
    const match = direction > 0 ? next : last
    if (match) this.select(match.from, match.to)
    this.#sayMatch()
  }

  /** Says which of the found places is selected, with the line it is in. */
  #sayMatch(): void {
    const { find } = this.#snapshot
    if (!find?.query.text) return
    if (find.current === undefined) return this.#speaker.say('found', find.count === 0 ? 'Not found' : `${find.count} found`)
    const { $from } = this.state.selection
    const { parent, parentOffset } = $from
    const { starts = [] } = this.layout.lines(storyAt($from), this.cursor.page, toPlace($from).paragraph) ?? {}
    const from = starts.filter((start) => start <= parentOffset).at(-1) ?? 0
    const to = starts.find((start) => start > parentOffset) ?? parent.content.size
    this.#speaker.say('found', `${find.current + 1} of ${find.count}`, readPart(parent, from, to))
  }

  /** Replaces what was found and is selected, and goes on to the next. */
  replace(text: string): void {
    const { from, to } = this.state.selection
    const match = this.#findMatches().find((match) => match.from === from && match.to === to)
    if (match) this.run(replaceMatches([match], text))
    const { head } = this.state.selection
    if (match) this.select(head, head)
    this.findNext(1)
  }

  /** Replaces the text everywhere, also in the header of other pages if the sample data only fill one. */
  async replaceAll(text: string): Promise<void> {
    if (this.#closedPages().length > 0) await this.#openAll()
    const matches = this.#search?.find(this.state.doc) ?? []
    this.run(replaceMatches(matches, text))
    this.notify(`${matches.length} replaced.`)
  }

  #foundBoxes(page: number): Box[] {
    const { layout } = this
    const { doc } = this.state
    const matches = this.#findMatches()
    if (matches.length === 0) return []
    const view = layout.page(page)
    const known = this.#found.get(page)
    if (known?.page === view && known.matches === matches) return known.boxes
    const shown = new Set(view.layers.flatMap(({ text }) => text.map((line) => `${line.story} ${line.paragraph}`)))
    const boxes = matches.flatMap(({ from, to }) => {
      const $from = doc.resolve(from)
      const story = storyAt($from)
      const start = toPlace($from)
      if (!shown.has(`${story} ${start.paragraph}`)) return []
      return layout.selection(story, page, start, { ...start, offset: start.offset + to - from })
    })
    this.#found.set(page, { page: view, matches, boxes })
    return boxes
  }

  // Fonts and images

  /** Loads fonts that the text needs. Until they are there, it's shown in another one. */
  async #loadFonts(fonts: Iterable<string>): Promise<void> {
    try {
      const work = this.files.needFonts(fonts)
      if (await this.#during(work)) this.#layoutAgain()
    } catch (error) {
      console.error(error)
      this.notify('A font could not be loaded. Until that works, its text is shown in another one.')
    }
  }

  #layoutAgain(): void {
    this.#layOut(() => this.layout.open(this.state.doc, this.#showNames))
  }

  /** Gives the selected text another font. */
  async setFont(font: string): Promise<void> {
    await this.#loadFonts([font])
    this.run(setLook({ font }))
  }

  /** Adds font files and uses the font for the selected text. */
  async addFonts(files: Iterable<Blob>): Promise<void> {
    const font = (await this.addFontFiles(files)).at(-1)
    if (!font) return
    this.#layoutAgain()
    this.run(setLook({ font }))
  }

  /** Makes fonts available to the document and says what they are called. If that doesn't work, people hear about it. */
  async addFontFiles(files: Iterable<Blob>): Promise<string[]> {
    const families: string[] = []
    for (const file of files) {
      try {
        families.push(await this.#during(this.files.addFont(file)))
      } catch {
        this.notify(`${file instanceof File ? file.name : 'This file'} isn’t a TTF or OTF font that can be used.`)
      }
    }
    return families
  }

  /**
   * Inserts images at the cursor, at most as wide as there's room. On pages of PDFs, they go on top of the page, and there
   * also around a point. A single one is selected, ready to be changed.
   */
  async insertImages(files: Iterable<Blob>, point?: Point): Promise<void> {
    let count = 0
    for (const file of files) {
      const added = await this.addImage(file)
      if (!added) continue
      this.#insertPicture(newImage(added.name, this.#fit(added)), point)
      count += 1
    }
    const { from, $from } = this.state.selection
    if (count === 1 && $from.nodeBefore?.type === nodes.image) this.selectObject(from - 1)
  }

  /** Puts another image in the place of the selected one. It's as wide as that. */
  async replaceImage(file: Blob): Promise<void> {
    const added = await this.addImage(file)
    const object = currentObject(this.state)
    if (!added || !object) return
    const height = Math.max(1, Math.round((object.node.attrs.width * added.height * 100) / added.width) / 100)
    this.run(changeObject({ source: added.name, variable: undefined, fit: undefined, anchor: undefined, height }))
  }

  /** Makes an image the sample value of an input. */
  async setSampleImage(list: string | undefined, name: string, file: Blob): Promise<void> {
    const added = await this.addImage(file)
    if (added) this.run(setSample(list, name, added.name))
  }

  /** Lets every PDF bring files along. */
  async attachFiles(files: File[]): Promise<void> {
    const added = await this.#addAttachments(files)
    if (!added) return
    const known = new Set(settingsOf(this.state).attachments.map(({ file }) => file))
    if (added.every((file) => known.has(file))) this.notify(`${files.length > 1 ? 'These files are' : 'This file is'} already attached.`)
    else this.run(attachFiles(added))
  }

  /** Puts another file in the place of an attached one. */
  async replaceFile(index: number, file: File): Promise<void> {
    const [added] = (await this.#addAttachments([file])) ?? []
    if (added && settingsOf(this.state).attachments[index]) this.run(changeFile(index, { file: added }))
  }

  /** The names that the template has for these files. */
  async #addAttachments(files: File[]): Promise<string[] | undefined> {
    const { attachments } = settingsOf(this.state)
    const there = attachments.reduce((sum, { file }) => sum + this.files.sizeOfAttachment(file), 0)
    if (files.reduce((sum, { size }) => sum + size, there) > MOST_ATTACHED) {
      this.notify(`That’s too much. All attached files together can have up to ${MOST_ATTACHED / 1_000_000} MB.`)
      return undefined
    }
    try {
      return await this.#during(Promise.all(files.map((file) => this.files.addAttachment(file))))
    } catch (error) {
      console.error(error)
      if (this.files.hasFailed) await this.restart()
      this.notify(`${files.length > 1 ? 'These files' : files[0]!.name} can’t be read.`)
      return undefined
    }
  }

  /** Makes an image available to the document. If that doesn't work, people hear about it. */
  async addImage(file: Blob): Promise<ImageInfo | undefined> {
    const name = file instanceof File && file.name ? file.name : undefined
    try {
      const added = await this.#during(this.files.addImage(file))
      const lost = [...(added.lost ?? []), ...(added.missing ?? [])]
      if (lost.length > 0) {
        this.notify(`${name ?? 'This image'} can’t be shown completely. ${lost.join(' ').replaceAll("'", '’')}`)
      }
      return added
    } catch (error) {
      console.error(error)
      if (this.files.hasFailed) await this.restart()
      this.notify(`${name ?? 'This file'} isn’t an image that can be used.`)
      return undefined
    }
  }

  /**
   * Shows an input at the cursor. Images go on top of a page of a PDF, and where there's no text, everything else gets a
   * text box of its own.
   */
  insertVariable(name: string): void {
    const { state } = this
    const isImage = findInput(settingsOf(state).inputs, name)?.input.type === 'image'
    const room = this.#fit(IMAGE_ROOM)
    if (isImage && isOnPdf(state)) return insertOnPdf(this, onItsOwn(imageFor(name, room), {}))
    if (!selectedPart(state)) return this.run(insertVariable(name, room))
    const box = newTextBox(this)
    const line = box.firstChild!
    const text = nodes.variable.create({ name, format: usualFormat(state, name) })
    insertOnPdf(this, box.copy(Fragment.from(line.copy(Fragment.from(text)))))
  }

  /** Makes room for text where somebody has clicked on a page of a PDF. */
  #makeRoomOnPdf(): boolean {
    const { type, attrs } = selectedPart(this.state)!.node
    const isKnown = type !== nodes.pdf_page || attrs.isOpen || this.files.pdfs.get(attrs.source)!.isWhole(attrs.page)
    if (!isKnown) this.notify('This page isn’t ready yet. Please try again in a moment.')
    else if (this.spot) insertOnPdf(this, newTextBox(this), { goesOn: true })
    else this.notify('There’s no text here. Click where you want to write on this page.')
    return selectedPart(this.state) === undefined
  }

  /** Inserts a barcode at the cursor and asks what should be in it. */
  insertBarcode(kind: BarcodeKind): void {
    this.#insertPicture(newBarcode(kind, this.#fit(barcodeKinds[kind].size)))
    const { from, $from } = this.state.selection
    if ($from.nodeBefore?.type === nodes.barcode) this.selectObject(from - 1)
    if (currentObject(this.state)?.isSelected) this.ask('barcode')
  }

  /** Inserts a field to fill in at the cursor and asks what it's about. */
  insertFormField(kind: NewField): void {
    const field = newField(kind, this.#room().width)
    if (!isOnPdf(this.state)) this.run(insertFormField(field))
    else insertOnPdf(this, onItsOwn(field, {}), { finish: (tr) => introduce(tr, tr.selection.from) })
    if (currentField(this.state)) this.ask('field')
  }

  #insertPicture(picture: Node, point?: Point): void {
    const isInside = point && isInBox(this, point)
    const isOnTop = isOnPdf(this.state) || (currentPdfPage(this.state) && point && !isInside)
    if (isOnTop) insertOnPdf(this, onItsOwn(picture, {}), { center: point })
    else this.run(insertInline(picture))
  }

  /** The largest size that fits next to the cursor, but not more than the wanted one. */
  #fit({ width, height }: Size): Size {
    const room = this.#room()
    const scale = Math.min(1, room.width / width, room.height / height)
    return { width: Math.round(width * scale * 100) / 100, height: Math.round(height * scale * 100) / 100 }
  }

  /** How large something new can be at the cursor. */
  #room(): Size {
    const { state } = this
    const { page } = settingsOf(state)
    if (isOnPdf(state)) {
      const { width, height } = currentPdfPage(state)!.node.attrs
      return { width: width * MOST_ON_PDF, height: height * MOST_ON_PDF }
    }
    const height = page.height - page.margins.top - page.margins.bottom
    return { width: this.#cellWidth() ?? textWidth(state), height }
  }

  #cellWidth(): number | undefined {
    const { story, layout, state, cursor, caret } = this
    const $cell = cellAround(state.selection.$head)
    if (!$cell) return undefined
    const paragraph = paragraphAt(state.doc, story, $cell.pos + 1)
    const cells = layout.page(caret?.page ?? cursor.page).layers.flatMap((layer) => layer.cells)
    const cell = cells.find((cell) => cell.story === story && cell.paragraph === paragraph)
    return cell && Math.max(1, cell.width - 2 * $cell.node(-1).attrs.cellPadding.x)
  }

  /** Gets the images that pasted text refers to. */
  async #adoptImages(images: Node[], rtf: string): Promise<Map<Node, Node | undefined>> {
    const fromRtf = imagesFromRtf(rtf)
    const load = async (node: Node, blob: Blob | undefined | Promise<Blob>): Promise<Node | undefined> => {
      try {
        const file = await blob
        if (!file) return undefined
        const { name, ...natural } = await this.files.addImage(file)
        const { width, height, ...attrs } = node.attrs
        const ratio = natural.height / natural.width
        const wanted = width && height ? { width, height } : width ? { width, height: width * ratio } : height ? { width: height / ratio, height } : natural
        return node.type.create({ ...attrs, source: name, ...this.#fit(wanted) }, null, node.marks)
      } catch {
        return undefined
      }
    }
    const adopted = await this.#during(
      Promise.all(
        images.map(async (node) => {
          const { source } = node.attrs
          return [node, await load(node, /^file:/i.test(source) ? fromRtf.shift() : loadImage(source))] as const
        }),
      ),
    )
    const missing = adopted.filter(([, image]) => !image).length
    if (missing > 0) this.notify(`${missing === 1 ? 'An image' : `${missing} images`} could not be pasted. Insert the file instead.`)
    return new Map(adopted)
  }

  /** Takes files or text that were dropped on a page. */
  receive(data: DataTransfer, point: Point): void {
    if (data.files.length > 0) return void this.insertImages(data.files, point)
    const html = data.getData('text/html')
    if (html) this.#view.pasteHTML(html)
    else this.#view.pasteText(data.getData('text/plain'))
  }
}
