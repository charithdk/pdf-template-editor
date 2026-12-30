/**
 * Everything a template contains, as plain JSON. A `.pdftemplate` file holds the same JSON together with its fonts and
 * images, and the pages of existing PDFs. All sizes are in points: 72 points are one inch, or 2.54 cm.
 */
export interface TemplateDocument {
  format: 'pdf-template'
  version: 1 | 2 | 3 | 4 | 5 | 6
  /** The name of the template. It becomes the title of the PDF, too, if `details` has no other one. */
  title?: string
  details?: Details
  /** The language of the text, such as `en-US`. */
  language?: string
  page?: PageSetup
  /** Named looks for paragraphs, like the styles in Word. */
  styles: Record<string, Style>
  /** Font families to try for letters that the chosen font doesn't have. */
  fallbackFonts?: string[]
  /**
   * Fonts of existing PDFs often only have the letters that the PDF needs. This says which family is closest to each of
   * them, for words with other letters.
   */
  fontSubstitutes?: Record<string, string>
  inputs?: Input[]
  /** A complete example of the data. */
  sample?: Record<string, unknown>
  header?: Block[]
  body: Block[]
  footer?: Block[]
  /** The header and footer of the first page, if they are different there. */
  firstPage?: HeaderAndFooter
  /** Those of the pages with an even number, if they are different there. */
  evenPages?: HeaderAndFooter
  pageNumbers?: PageNumbering
  /**
   * PDF programs can show a list of the headings that leads to them. `shown` makes them show it when they open the file.
   * Without it, that's up to them.
   */
  bookmarks?: Bookmarks
  /** Files that every PDF gets, without showing them on its pages. */
  attachments?: TemplateAttachment[]
}

export interface HeaderAndFooter {
  header?: Block[]
  footer?: Block[]
}

/** How the pages are counted. That goes for all fields with the number of a page, but not for the number of all pages. */
export interface PageNumbering {
  /** Without it, `1`. */
  format?: NumberKind
  /** The number of the first page. Without it, 1. */
  start?: number
}

/** What the first number looks like: a digit, a letter or a Roman numeral. */
export type NumberKind = '1' | 'a' | 'A' | 'i' | 'I'

export type Bookmarks = 'headings' | 'shown' | 'none'

/** What PDF programs show about the document, and what searches find. */
export interface Details {
  title?: Words
  author?: Words
  subject?: Words
  /** Words to find the document by, with commas between them. */
  keywords?: Words
}

/** A file that comes with the template. */
export interface TemplateAttachment extends AboutAttachment {
  /** The name of the file, such as `attachments/terms.pdf`. */
  file: string
  /** What it's called in the PDF. Without it, the last part of `file`. */
  name?: string
}

/** What PDF programs get to know about an attached file. */
export interface AboutAttachment {
  description?: string
  /** What the file has to do with the document. Without it, `unspecified`. */
  relationship?: Relationship
  /** Such as `application/pdf`. Without it, the ending of the name decides. */
  type?: string
}

/**
 * - `source`: the document was made from the file
 * - `data`: the file has the data that the document shows
 * - `alternative`: the file says the same in another form, such as an electronic invoice
 * - `supplement`: the file adds something
 */
export type Relationship = 'unspecified' | 'source' | 'data' | 'alternative' | 'supplement'

export interface PageSetup {
  width: number
  height: number
  margins: { top: number; right: number; bottom: number; left: number }
  /** From the top edge of the page to the header. */
  headerDistance: number
  /** From the footer to the bottom edge of the page. */
  footerDistance: number
}

export interface Style {
  name: string
  /** What such a paragraph is, for people using a screen reader. */
  role?: Role
  font: string
  size: number
  /** `#RRGGBB` */
  color: string
  /** Multiples of the font's own line height. 1 is single spacing. */
  lineSpacing: number
  bold?: boolean
  italic?: boolean
  underline?: boolean
  strike?: boolean
  align?: Align
  indent?: Indent
  /**
   * The space above and below. Between two paragraphs, the larger one counts, and between entries of a list only what
   * the entries set themselves. Where text goes on at the top of the next page, there is none.
   */
  spaceBefore?: number
  spaceAfter?: number
  keepWithNext?: boolean
}

export type Role = 'paragraph' | 'heading1' | 'heading2' | 'heading3' | 'heading4' | 'heading5' | 'heading6'

/** `start` is the side where lines start: left in English, right in Arabic. */
export type Align = 'start' | 'center' | 'end' | 'justify'

/** How far text stays away from the edges. */
export interface Indent {
  start?: number
  end?: number
  /** Added to the first line only. Below zero, the other lines are further in than the first. */
  firstLine?: number
}

/** Something the template needs from the data. */
export interface Input {
  /** Dots group values: `customer.name` is `{ customer: { name: … } }` in the data. */
  name: string
  type: InputType
  required?: boolean
  /** What each entry of a list contains. Lists can have other lists in them. */
  fields?: Input[]
}

/**
 * What the data have to contain:
 * - `text`: any text or number
 * - `number`: a number, or a text such as `"1234.50"`, which keeps every digit
 * - `date`: a day such as `"2026-12-24"`, or with a time, as in `"2026-12-24T18:30"`
 * - `boolean`: `true` or `false`
 * - `image`: the content of a PNG, JPEG or SVG file as Base64, the text of an SVG file, or the name of an image in the
 *   template
 * - `list`: an array of objects
 */
export type InputType = 'text' | 'number' | 'date' | 'boolean' | 'image' | 'list'

/**
 * How a number, a date or yes and no are printed. A format says everything itself, whatever the language of the document
 * is, so that nothing ever looks different after an update.
 */
export type Format = NumberFormat | DateFormat | BooleanFormat

export interface NumberFormat {
  type: 'number'
  /** How many digits come after the decimal mark. Without it, there are as many as in the data. */
  decimals?: number
  /** Leaves out zeros at the end, which makes `decimals` the largest number of digits. */
  dropZeros?: boolean
  /** Without it, a point. */
  decimalMark?: string
  /** What stands between groups of digits, such as the comma in 1,000. Without it, nothing does. */
  groupMark?: string
  /** `thousands`: 1,234,567. `indian`: 12,34,567. */
  grouping?: 'thousands' | 'indian'
  /** Moves the decimal mark to the right by this many places. With 2, a value of 0.2 becomes 20, as for percentages. */
  shift?: number
  /** What stands in front of the digits and after them, such as a currency. */
  prefix?: string
  suffix?: string
  /** The same for numbers below 0. Without them, these have a minus in front of everything. */
  negativePrefix?: string
  negativeSuffix?: string
  /** The digit for 0, if they aren't those from 0 to 9. The others follow it. */
  zeroDigit?: string
}

export interface DateFormat {
  type: 'date'
  /**
   * What is printed. These letters stand for parts of the date, and everything else is printed as it is, best in single
   * quotes if it has letters in it.
   * - Year: `yyyy` 2026, `yy` 26
   * - Month: `M` 3, `MM` 03, `MMM` Mar, `MMMM` March. `LLL` and `LLLL` are the names for a month without a day, which are
   *   others in some languages.
   * - Day: `d` 5, `dd` 05
   * - Day of the week: `EEE` Thu, `EEEE` Thursday
   * - Time: `H` 9, `HH` 09, `h` and `hh` with `a` for AM and PM, `mm` minutes, `ss` seconds
   */
  pattern: string
  /** The language of the names in it. Without it, that of the document. */
  language?: string
  /** The digit for 0, if they aren't those from 0 to 9. The others follow it. */
  zeroDigit?: string
}

/** What is printed for yes and no. */
export interface BooleanFormat {
  type: 'boolean'
  yes: string
  no: string
}

/** When something is shown: if all of these are true, or if one of them is. */
export type Condition = { all: Test[] } | { any: Test[] }

export interface Test {
  /** The name of an input. Fields of a list are written `items.price`, and only work in what repeats for this list. */
  input: string
  is: Comparison
  /** What the input is compared with. A date is written `2026-12-24`. */
  value?: string | number
}

/**
 * - `given` and `missing`: for all types. Without any entries, a list is missing.
 * - `yes` and `no`: for `boolean`. A missing value is `no`.
 * - `equal-to` and `not-equal-to`: for text, numbers and dates. In texts, capital letters make no difference.
 * - `more-than`, `less-than`, `at-least` and `at-most`: for numbers and dates.
 */
export type Comparison =
  | 'given'
  | 'missing'
  | 'yes'
  | 'no'
  | 'equal-to'
  | 'not-equal-to'
  | 'more-than'
  | 'less-than'
  | 'at-least'
  | 'at-most'

/** A part of the document that can have a condition. */
export interface Conditional {
  /** Without it, the part is always there. */
  when?: Condition
}

export type Block = Paragraph | Table | ImageBlock | BarcodeBlock | FormFieldBlock | Shape | PageBreak | PdfPage | Section

/** Several blocks that appear once for each entry of a list. In them, the fields of the list can be used. */
export interface Section extends Conditional {
  type: 'section'
  /** The name of a list. For a list inside another one, it's written `orders.items`. */
  repeat: string
  /** Starts every entry but the first one on a new page. */
  newPage?: boolean
  content?: Block[]
}

/** What is set here goes before what the style says. */
export interface Paragraph extends Conditional {
  type: 'paragraph'
  /** The key of a style. Without it, `normal`. */
  style?: string
  align?: Align
  lineSpacing?: number
  /** On pages of an existing PDF, the exact distance between lines, instead of `lineSpacing`. */
  lineHeight?: number
  /** On pages of an existing PDF, it can be negative. */
  spaceBefore?: number
  spaceAfter?: number
  indent?: Indent
  list?: ListItem
  content?: Inline[]
  original?: Original
}

/** How a paragraph looks in the PDF that it comes from. Lines that haven't changed are taken from there. */
export interface Original {
  /**
   * Where the paragraph is, from the top of the page. What belongs next to it or below it moves along. Without a height,
   * it's unknown.
   */
  y?: number
  height?: number
  /** The number or bullet in front of the first line. */
  label?: string
  lines?: OriginalLine[]
}

export interface OriginalLine {
  /**
   * The text of the line, with the space at its end. Positions count UTF-16 units, and a variable, page number, image,
   * barcode or field as one.
   */
  from: number
  to: number
  /** Where the line starts, from the left edge of the frame or table cell, and how wide it is without that space. */
  x: number
  width: number
  /** Where the letters stand, from the top of the page. */
  y: number
  /** The parts of the page that show this line. Without any, only the end of the line stays where it was. */
  pieces?: number[]
  /**
   * The page number and the number of pages that these parts show, if there are any in the line. Where they are others, the
   * line is written again.
   */
  numbers?: [page: number, count: number]
}

/** Makes a paragraph an entry of a list. Entries that follow each other are one list. */
export interface ListItem {
  /** `plain` is a further paragraph of the entry above, without a label. */
  type: 'bullet' | 'number' | 'plain'
  /** From 0, the outermost list, to 8. */
  level?: number
  /**
   * The character of a bullet, or a number in the wanted notation: `1.`, `a)`, `(i)`, `A.`, or `1.1.` for numbers that
   * include those of the levels above.
   */
  label?: string
  /** Where the numbers start, if not at 1. `continue` goes on from the last list, after other text in between. */
  start?: number | 'continue'
}

/** A piece of text, a variable, a page number, an object or a field, and how it differs from the paragraph's style. */
export type Inline = Look &
  Conditional &
  (
    | { text: string }
    | { variable: string; format?: Format }
    | { field: PageField | EntryField }
    | { image: Image }
    | { barcode: Barcode }
    | { formField: FormField }
  )

export interface Look {
  bold?: boolean
  italic?: boolean
  underline?: boolean
  strike?: boolean
  size?: number
  color?: string
  highlight?: string
  font?: string
  position?: 'superscript' | 'subscript'
  link?: string
}

export type PageField = 'page-number' | 'page-count'

/** The number of an entry in what repeats, counted from 1. Entries that aren't shown don't count. */
export type EntryField = 'entry-number'

/** A text, or several texts and variables that follow each other. */
export type Words = string | WordsPart[]

export type WordsPart = { text: string } | { variable: string; format?: Format }

/** An image from the template or from the data. It has either a `source` or a `variable`. */
export interface Image {
  /** The name of the file, such as `images/logo.png`. */
  source?: string
  /** The name of an input of the type `image`. If the data have none, the room for it stays empty. */
  variable?: string
  width: number
  height: number
  /**
   * How the image fills its room if it has other proportions: `contain` shows all of it, `cover` cuts off what is too
   * much, and `stretch` changes its proportions. Without it, `stretch` for a `source` and `contain` for a `variable`.
   */
  fit?: 'contain' | 'cover' | 'stretch'
  /** Where the image is if it's smaller than its room, and what can be seen of it if it's larger. Without it, the middle. */
  anchor?: Anchor
  /** What the image shows, for people who can't see it. */
  alt?: Words
  /** Says that the image has no meaning, so screen readers skip it. */
  decorative?: boolean
}

export type Anchor =
  | 'top-left'
  | 'top'
  | 'top-right'
  | 'left'
  | 'center'
  | 'right'
  | 'bottom-left'
  | 'bottom'
  | 'bottom-right'

/** An image that isn't part of a line of text. */
export interface ImageBlock extends Image, ObjectPlace {
  type: 'image'
}

/** A QR code or barcode. It's as large as its bars, so it needs some white space around it. */
export interface Barcode {
  kind: BarcodeKind
  /** If there's nothing in it, nothing is drawn. */
  content: Words
  width: number
  height: number
  /** `#RRGGBB`. Without it, black. */
  color?: string
  /** Prints the content below the bars, for people. That makes the bars shorter, not the barcode higher. */
  showText?: boolean
  /** What the code is for, for people who can't see it. Without it, they get its content. */
  alt?: Words
}

/** What a barcode can hold depends on its kind. The number of a product has to end with the right check digit. */
export type BarcodeKind = 'qr' | 'code-128' | 'code-39' | 'ean-13' | 'ean-8' | 'upc-a' | 'itf-14'

/** A barcode that isn't part of a line of text. */
export interface BarcodeBlock extends Barcode, ObjectPlace {
  type: 'barcode'
}

/** Something in the finished PDF that somebody can fill in, tick or sign with a PDF program. */
export interface FormField {
  kind: FieldKind
  /**
   * The name under which programs find what somebody has filled in. Dots group names, as those of inputs. Fields with the
   * same name are one field that is there in several places. In what repeats, the number of the entry is added to it.
   */
  name: string
  /** What to fill in, for people who can't see the page. PDF programs also show it next to the mouse. */
  label?: Words
  width: number
  height: number
  required?: boolean
  /** Shows a value that nobody can change. */
  readOnly?: boolean
  fill?: string
  border?: Line
  /** For `text` and `dropdown`: what is in it at first. */
  value?: Words
  /** For `text` and `dropdown`. */
  textAlign?: 'start' | 'center' | 'end'
  /** For `text`: whether it can have several lines. */
  multiline?: boolean
  /** For `text`: the most letters that it can have. */
  maxLength?: number
  /** For `checkbox` and `radio`: whether it's on at first, always or if a condition is met. */
  checked?: boolean | Condition
  /** For `radio`: what the button stands for. Of the buttons with the same name, only one can be on. */
  option?: string
  /** For `dropdown`: what people can choose from. */
  options?: Choice[]
  /** For `dropdown`: whether people can also write something else. */
  editable?: boolean
}

export type FieldKind = 'text' | 'checkbox' | 'radio' | 'dropdown' | 'signature'

/** What people see in a dropdown, and the value that programs get if it's another one. */
export type Choice = string | { text: string; value: string }

/** A field that isn't part of a line of text. Without a font, its text looks like that of the style `normal`. */
export interface FormFieldBlock extends FormField, ObjectPlace, Pick<Look, 'font' | 'size' | 'color' | 'bold' | 'italic'> {
  type: 'form-field'
}

/** A line, a rectangle or another figure. With text in it, it's a text box. */
export interface Shape extends ObjectPlace {
  type: 'shape'
  shape: ShapeKind
  width: number
  /** If the text needs more room, the shape becomes higher. */
  height: number
  /** The corner where a line or an arrow starts. It ends in the opposite one. */
  from?: 'top-left' | 'top-right' | 'bottom-left' | 'bottom-right'
  fill?: string
  border?: Line
  padding?: { x: number; y: number }
  verticalAlign?: VerticalAlign
  content?: Paragraph[]
  /** What the shape shows, for people who can't see it. Without it, screen readers only get the text inside. */
  alt?: Words
}

export type ShapeKind = 'rectangle' | 'rounded-rectangle' | 'ellipse' | 'triangle' | 'diamond' | 'line' | 'arrow'

export interface ObjectPlace extends Conditional {
  /** Only for objects without a `placement`: where they are between the edges of the text. */
  align?: Align
  spaceAfter?: number
  placement?: Placement
}

/**
 * Takes an image, barcode, field or shape out of the text. Without it, the object has a line of its own between the
 * paragraphs. The object belongs to the block after it, and moves along with it.
 */
export interface Placement {
  /** What the text does: flow around the object, only go on below it, or run over or under it without making room. */
  wrap: 'square' | 'top-bottom' | 'behind' | 'front'
  x?: number
  y?: number
  /**
   * Counts from the edge of the text and the top of the next block, or from the top left corner of the page. On a page of
   * an existing PDF it's always the corner. There, `text` moves down with what is above, and `page` stays in its place.
   */
  origin?: 'text' | 'page'
}

/** How a border is drawn. A width of 0 means that there is none. */
export interface Line {
  color?: string
  width: number
}

export type VerticalAlign = 'top' | 'middle' | 'bottom'

export interface Table extends Conditional {
  type: 'table'
  /** Relative column widths. */
  columns: number[]
  /** How much of the width of the text the table takes up. 1 is all of it. */
  width?: number
  /** Where a table is that is narrower than the text. */
  align?: Align
  /** How many rows at the top are headings. They are repeated on every page. */
  headerRows?: number
  /** How many columns at the start are headings, for people using a screen reader. */
  headerColumns?: number
  /**
   * Whether the table only puts things next to each other. Screen readers then read them one after the other. For a table
   * of one row or one column without headings they always do.
   */
  layout?: boolean
  borders?: 'none' | 'rows' | 'grid'
  borderColor?: string
  borderWidth?: number
  cellPadding?: { x: number; y: number }
  spaceAfter?: number
  rows: TableRow[]
  original?: OriginalTable
}

/** The condition of a row that repeats is checked for each entry. */
export interface TableRow extends Conditional {
  /**
   * The name of a list. The row then appears once for each of its entries. Rows next to each other that repeat for the
   * same list, or for a list inside it, repeat together.
   */
  repeat?: string
  /** The least height. */
  height?: number
  /** The cells that start in this row. Places that a cell further up reaches into are left out, as in HTML. */
  cells: TableCell[]
  original?: OriginalRow
  /** How every second entry looks, if the row repeats and the colours of the rows take turns. */
  alternate?: OriginalRow
}

/** Where a table was in the PDF that it comes from. */
export interface OriginalTable {
  y?: number
  height?: number
  /** What reaches over several rows, such as a line between two columns: all rows between the two heights. */
  spans?: OriginalRow[]
}

/** The lines, areas and pictures of one or more table rows in the PDF that they come from. */
export interface OriginalRow {
  y?: number
  height?: number
  /** Parts of the page that become longer with the row. */
  shapes?: number[]
  /** Parts of the page that keep their size. */
  pictures?: number[]
}

export interface TableCell {
  colspan?: number
  rowspan?: number
  background?: string
  /** Goes before the borders of the table. */
  borders?: { top?: Line; right?: Line; bottom?: Line; left?: Line }
  verticalAlign?: VerticalAlign
  content?: Paragraph[]
}

export interface PageBreak extends Conditional {
  type: 'page-break'
}

/**
 * A page of an existing PDF. The PDF is cut into pieces with numbers, and the template says what they belong to. What
 * nobody changes is taken from the PDF as it is.
 */
export interface PdfPage extends Conditional {
  type: 'pdf-page'
  /** The name of the PDF in the template file, such as `pdf/3f9a01c25b7d8e64.pdf`. */
  source: string
  /** Which page of it, counted from 0. */
  page: number
  width: number
  height: number
  /**
   * Where content starts and ends on the pages that follow if this one becomes too long. What is repeated and ends above
   * `top` is the header of the page. It moves what is below it, also on those pages if it becomes longer.
   */
  top?: number
  bottom?: number
  /** The pieces that stay where they are, also on the pages that follow. */
  background?: number[]
  shapes?: PdfShape[]
  /** The text. Without it, the whole page stays as it is. */
  frames?: PdfFrame[]
  /** Images, barcodes, fields, shapes and text boxes on top of everything else. Each needs a `placement`. */
  objects?: (ImageBlock | BarcodeBlock | FormFieldBlock | Shape)[]
}

/** Where text is on a page of an existing PDF. If it becomes longer, everything below it moves down. */
export interface PdfFrame {
  x: number
  y: number
  width: number
  height: number
  /** Whether it's on the pages that follow as well, in the same place. */
  repeat?: boolean
  content: (Paragraph | Table)[]
}

/** A line, an area or a picture on a page of an existing PDF. */
export interface PdfShape {
  pieces?: number[]
  x: number
  y: number
  width: number
  height: number
  /** Moves, but always keeps its height. */
  rigid?: boolean
  /** Whether it's on the pages that follow as well, in the same place. */
  repeat?: boolean
  /** A web address, or `#page=3` for a page of the same PDF, counted from 1. */
  link?: string
}

export interface RenderOptions {
  /**
   * When the PDF says it was made. Without it, that is now. Everything else being equal, the same date gives the same
   * file, byte for byte, unless it's locked.
   */
  date?: Date
  /** Standards that the PDF has to meet. Those for PDF 1.7 (PDF/A-3a, PDF/UA-1) and 2.0 (the others) can't be mixed. */
  standards?: Standard[]
  /** The PDF version. Without it, 1.7, or what the standards need. */
  version?: '1.7' | '2.0'
  /** Attaches the template file to the PDF. To change the template later, open the PDF in the editor. */
  includeTemplate?: boolean
  /** Files that only this PDF gets, such as the data of an invoice as XML. */
  attachments?: Attachment[]
  /**
   * People need this password to open the PDF, which is encrypted with AES-256. PDF/A doesn't allow passwords. If it's
   * there but `undefined`, no PDF is made, so that a forgotten setting doesn't lead to one that everybody can open.
   */
  password?: string
  /**
   * What people can do with the PDF. Without this option, that is everything. PDF programs follow it, but it's no
   * protection against somebody who writes a program of their own.
   */
  permissions?: Permission[]
  /**
   * People who open the PDF with this password can do everything with it, whatever `permissions` says. Without it, nobody
   * can.
   */
  ownerPassword?: string
}

/**
 * Something that people can do with a PDF, in the way that PDF programs offer these rights:
 *
 * - `print`, or `print-draft` for only in low quality
 * - `copy` text and images. Screen readers can always read the text.
 * - `change` everything: what is on the pages, and all that the following ones allow
 * - `comment`: add comments, fill in fields and sign
 * - `fill-in`: fill in fields and sign
 * - `arrange-pages`: add, remove and rotate pages
 */
export type Permission = 'print' | 'print-draft' | 'copy' | 'change' | 'comment' | 'fill-in' | 'arrange-pages'

/** A file that a PDF carries along, without showing it on its pages. */
export interface Attachment extends AboutAttachment {
  /** What it's called in the PDF, such as `invoice.xml`. */
  name: string
  /** The bytes of the file, or its text. */
  content: Uint8Array | ArrayBuffer | Blob | string
}

export type Standard = 'PDF/A-3a' | 'PDF/A-4' | 'PDF/A-4f' | 'PDF/UA-1' | 'PDF/UA-2'

/** One thing to fix. */
export interface Problem {
  /** Where it is: `items[2].price` in data, `body[4].rows[1]` in a template. */
  path: string
  code: string
  message: string
}

/** What the PDFs from a template are like. */
export interface Review {
  /** The standards that they can meet. For PDF/A-4f, they also need at least one attached file. */
  standards: Standard[]
  /** What stands in the way of the others, and what makes the PDFs hard to read for some people. The worst is first. */
  findings: Finding[]
}

/** Something in a template that should be better. */
export interface Finding extends Problem {
  /**
   * With an error, the template can't make a PDF that meets the `standards` of this finding, or none at all if there are
   * no `standards`. With a warning it can, but either not with all data, or some people have trouble with the PDF.
   */
  level: 'error' | 'warning'
  standards: Standard[]
  /** More places with the same problem. */
  alsoAt?: string[]
  /** For text that is hard to read: the nearest shade of its colour that is easy to read. */
  suggestedColor?: string
  /** The style that this colour comes from, if text in this style is hard to read everywhere. */
  style?: string
}
