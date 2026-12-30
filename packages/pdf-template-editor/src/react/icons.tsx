import type { ReactElement } from 'react'

/** Paths on a grid of 16 by 16. A second path is drawn faintly. */
const icons = {
  undo: 'M5.5 3l-3 3 3 3M2.5 6H10a3.5 3.5 0 0 1 0 7H6',
  redo: 'M10.5 3l3 3-3 3M13.5 6H6a3.5 3.5 0 0 0 0 7h4',
  find: 'M7 2.5a4.5 4.5 0 1 1 0 9 4.5 4.5 0 0 1 0-9M10.4 10.4l3.1 3.1',
  matchCase: 'M1.2 12l3.2-8.3L7.6 12M2.3 9.3h4.2M14.2 6.8V12M14.2 9.4a2.4 2.6 0 1 1-4.8 0 2.4 2.6 0 0 1 4.8 0',
  wholeWords: 'M6.4 4.6v5M6.4 7.1a2 2.5 0 1 1-4 0 2 2.5 0 0 1 4 0M9.3 2.2v7.4M9.3 7.1a2 2.5 0 1 1 4 0 2 2.5 0 0 1-4 0M1.8 11.6v1.6h12.4v-1.6',
  close: 'M4 4l8 8M12 4l-8 8',
  previous: 'M4 10l4-4 4 4',
  next: 'M4 6l4 4 4-4',
  chevron: 'M6 4l4 4-4 4',
  plus: 'M8 3v10M3 8h10',
  minus: 'M3 8h10',
  trash: 'M3 4.5h10M6.5 4.5v-2h3v2M4.5 4.5l.6 9h5.8l.6-9M6.8 7v4M9.2 7v4',
  edit: 'M3 13l.6-2.8L10.8 3l2.2 2.2-7.2 7.2zM9.3 4.5l2.2 2.2',
  done: 'M3 8.6l3.2 3.2L13 5',
  error: 'M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M8 5.2v3.3M8 10.8h.01',
  warning: 'M8 2.7l6 10.6H2zM8 6.6v2.9M8 11.4h.01',
  keyboard: 'M1.8 4h12.4v8H1.8zM4.3 6.6h.01M6.2 6.6h.01M8 6.6h.01M9.8 6.6h.01M11.7 6.6h.01M5.5 9.5h5',

  link: 'M6.4 9.6l3.2-3.2M7.4 4.9l1.3-1.3a2.6 2.6 0 0 1 3.7 3.7l-1.3 1.3M8.6 11.1l-1.3 1.3a2.6 2.6 0 0 1-3.7-3.7l1.3-1.3',
  clear: 'M3 3h8.5M7.4 3L5.6 10M3.5 13h4M10.3 9.3l3.7 3.7M14 9.3L10.3 13',
  color: 'M4 11l4-8.5L12 11M5.4 8h5.2',
  subscript: 'M2.6 4.2l5.6 6.8M8.2 4.2l-5.6 6.8M10.7 11.2c.2-1.1 2.2-1.1 2.2.1 0 .9-2.2 1.7-2.2 2.7h2.3',
  superscript: 'M2.6 5.2l5.6 6.8M8.2 5.2l-5.6 6.8M10.7 3.2c.2-1.1 2.2-1.1 2.2.1 0 .9-2.2 1.7-2.2 2.7h2.3',
  highlight: 'M5 9.5l5.5-6.8 2.8 2.3-5.4 6.7-2.7.4zM3 11h2',

  heading: 'M4 3.2v9.6M12 3.2v9.6M4 8h8',
  bullets: 'M6 4h7.5M6 8h7.5M6 12h7.5M2.8 4h.01M2.8 8h.01M2.8 12h.01',
  numbers: 'M7 4h6.5M7 8h6.5M7 12h6.5M2.6 3.2l1-.7V6M2.4 9.6c.2-1 1.9-1 1.9.1 0 .8-1.9 1.6-1.9 2.6h2',
  indentMore: 'M2.5 3h11M7.5 6.3h6M7.5 9.7h6M2.5 13h11M2.5 6l2.2 2-2.2 2',
  indentLess: 'M2.5 3h11M7.5 6.3h6M7.5 9.7h6M2.5 13h11M4.7 6L2.5 8l2.2 2',
  start: 'M2.5 3.5h11M2.5 6.5h7M2.5 9.5h11M2.5 12.5h7',
  center: 'M2.5 3.5h11M4.5 6.5h7M2.5 9.5h11M4.5 12.5h7',
  end: 'M2.5 3.5h11M6.5 6.5h7M2.5 9.5h11M6.5 12.5h7',
  justify: 'M2.5 3.5h11M2.5 6.5h11M2.5 9.5h11M2.5 12.5h11',
  spacing: 'M7.5 3.5h6M7.5 8h6M7.5 12.5h6M3.5 3v10M2 4.5L3.5 3 5 4.5M2 11.5L3.5 13 5 11.5',

  table: 'M2.5 3.5h11v9h-11zM2.5 6.5h11M2.5 9.5h11M6.2 3.5v9M9.8 3.5v9',
  image: 'M2.5 3.5h11v9h-11zM2.5 10.5l3-3 2.6 2.6 1.9-1.9 3.5 3.3M10.3 6h.01',
  shapes: 'M2.5 7h6.2v6.2H2.5zM6 5a3.7 3.7 0 1 1 4.8 4.9',
  textBox: 'M2.5 3.5h11v9h-11zM5.5 6.2h5M8 6.2v4.3',
  barcode: 'M2.5 3.5v9M4.8 3.5v9M5.6 3.5v9M8 3.5v9M10.2 3.5v9M11 3.5v9M13.5 3.5v9',
  attachment: 'M12.6 7.3l-4.9 4.9a2.9 2.9 0 0 1-4.1-4.1l5.3-5.3a1.9 1.9 0 0 1 2.7 2.7l-5.2 5.2a.9.9 0 0 1-1.3-1.3l4.6-4.6',
  field: 'M1.8 4.5h12.4v7H1.8zM4.6 6.6v2.8',
  fieldWithLines: 'M2.5 2.8h11v10.4h-11zM5 5.8h6M5 8.2h3',
  radio: 'M8 2.5a5.5 5.5 0 1 1 0 11 5.5 5.5 0 0 1 0-11M8 6.8a1.2 1.2 0 1 1 0 2.4 1.2 1.2 0 0 1 0-2.4',
  dropdown: 'M1.8 4.5h12.4v7H1.8zM9.3 7.2l1.4 1.6 1.4-1.6',
  signature: 'M2.5 13h11M3 10.4c1.8-3.4 3.7-7.6 5-7 1.3.7-2.6 5.6-1.8 6.5.7.7 1.8-2.2 2.7-2 .8.2.1 1.9 1 2.1.8.2 1.4-1 3.1-1',
  pageBreak: 'M3.5 1.5V5h9V1.5M3.5 14.5V11h9v3.5M1.5 8h2M5 8h2M9 8h2M12.5 8h2',
  header: ['M3.5 5V2h9v3z', 'M3.5 5v9h9V5'],
  footer: ['M3.5 11v3h9v-3z', 'M3.5 11V2h9v9'],
  pageCount: 'M2 13L4.6 3M8.6 4.6l-1.1 7.6M12.3 4.6l-1.1 7.6M6.6 7h7.6M6.2 9.8h7.6',
  firstPage: ['M7 8l1.4-1v4.8', 'M3.5 4.6V2h9v2.6zM3.5 4.6V14h9V4.6'],
  evenPages: ['M3.4 5.4h2M10.6 5.4h2', 'M8 3v10H1.5V3zM8 3v10h6.5V3z'],

  rowAbove: 'M2.5 9.5h11v4h-11zM8 1.5v5M5.5 4h5',
  rowBelow: 'M2.5 2.5h11v4h-11zM8 9.5v5M5.5 12h5',
  columnLeft: 'M9.5 2.5h4v11h-4zM4 5.5v5M1.5 8h5',
  columnRight: 'M2.5 2.5h4v11h-4zM12 5.5v5M9.5 8h5',
  merge: 'M2.5 4h11v8h-11zM4.5 8h2.4M11.5 8H9.1M5.9 6.7L7.1 8 5.9 9.3M10.1 6.7L8.9 8l1.2 1.3',
  split: 'M2.5 4h11v8h-11zM8 4v2M8 7.2v1.6M8 10v2',
  shading: 'M3 8.3l4.8-4.8 4.7 4.7-4.1 4.1a1 1 0 0 1-1.4 0zM6 1.8l2 1.9M3 8.3h9.4M13.7 10.8c.6.9.8 1.3.8 1.7a.8.8 0 0 1-1.6 0c0-.4.2-.8.8-1.7',
  all: 'M2.5 2.5h11v11h-11zM8 2.5v11M2.5 8h11',
  outside: ['M2.5 2.5h11v11h-11z', 'M8 2.5v11M2.5 8h11'],
  inside: ['M8 2.5v11M2.5 8h11', 'M2.5 2.5h11v11h-11z'],
  top: ['M2.5 2.5h11', 'M2.5 2.5v11h11v-11M8 2.5v11M2.5 8h11'],
  bottom: ['M2.5 13.5h11', 'M2.5 13.5v-11h11v11M8 2.5v11M2.5 8h11'],
  left: ['M2.5 2.5v11', 'M2.5 2.5h11v11h-11M8 2.5v11M2.5 8h11'],
  right: ['M13.5 2.5v11', 'M13.5 2.5h-11v11h11M8 2.5v11M2.5 8h11'],
  none: ['', 'M2.5 2.5h11v11h-11zM8 2.5v11M2.5 8h11'],
  alignTop: 'M2.5 2.5h11M5 5.5h6M5 8h6',
  alignMiddle: 'M2.5 2.5h11M2.5 13.5h11M5 6.8h6M5 9.2h6',
  alignBottom: 'M2.5 13.5h11M5 8h6M5 10.5h6',

  inline: 'M2.5 3h11M2.5 13h11M2.5 9.5H5M11 9.5h2.5M6.2 6h3.6v3.5H6.2z',
  block: 'M2.5 2.5h11M2.5 13.5h11M5 5h6v6H5z',
  square: 'M2.5 2.5h11M2.5 13.5h11M2.5 6.2h2M2.5 9.8h2M11.5 6.2h2M11.5 9.8h2M6.2 5.2h3.6v5.6H6.2z',
  'top-bottom': 'M2.5 2h11M2.5 4h11M2.5 12h11M2.5 14h11M5.8 6h4.4v4H5.8z',
  behind: ['M2.5 2.5h11M2.5 6.2h11M2.5 9.8h11M2.5 13.5h11', 'M5 4.3h6v7.4H5z'],
  front: ['M5 4.3h6v7.4H5z', 'M2.5 2.5h11M2.5 6.2H5M11 6.2h2.5M2.5 9.8H5M11 9.8h2.5M2.5 13.5h11'],
  forward: ['M6 6h7.5v7.5H6z', 'M4 10H2.5V2.5H10V4'],
  backward: ['M12 6h1.5v7.5H6V12', 'M2.5 2.5H10V10H2.5z'],
  size: 'M6.5 2.5h-4v4M2.5 2.5L7 7M9.5 13.5h4v-4M13.5 13.5L9 9',
  outline: 'M2.5 4h11M2.5 7.5h11M2.5 7.8h11M2.5 11.4h11M2.5 11.8h11M2.5 12.2h11',
  description: 'M2.5 3h11v7.5H8L5.2 13v-2.5H2.5zM5 5.6h6M5 8h4',

  rectangle: 'M2 4h12v8H2z',
  'rounded-rectangle': 'M4.5 4h7A2.5 2.5 0 0 1 14 6.5v3a2.5 2.5 0 0 1-2.5 2.5h-7A2.5 2.5 0 0 1 2 9.5v-3A2.5 2.5 0 0 1 4.5 4z',
  ellipse: 'M8 4c3.3 0 6 1.8 6 4s-2.7 4-6 4-6-1.8-6-4 2.7-4 6-4z',
  triangle: 'M8 3l5.5 10h-11z',
  diamond: 'M8 2.5L13.5 8 8 13.5 2.5 8z',
  line: 'M2.5 12.5l11-9',
  arrow: 'M2.5 12.5l11-9M9 3.5h4.5V8',

  text: 'M3.5 4.5v-1h9v1M8 3.5v9M6.5 12.5h3',
  number: 'M6.5 2.5l-1.5 11M11 2.5l-1.5 11M3 6h10.5M2.5 10H13',
  list: 'M5.5 4h8M5.5 8h8M5.5 12h8M2.5 4h.01M2.5 8h.01M2.5 12h.01',
  date: 'M2.5 4h11v9.5h-11zM2.5 7.2h11M5.5 2.3v3M10.5 2.3v3',
  boolean: 'M3 3h10v10H3zM5.4 8.2l1.8 1.8 3.5-3.9',

  repeat: 'M3 7.2v-.7A2.5 2.5 0 0 1 5.5 4h7M10.6 2l2 2-2 2M13 8.8v.7a2.5 2.5 0 0 1-2.5 2.5h-7M5.4 14l-2-2 2-2',
  condition: 'M1.7 8S4 3.9 8 3.9 14.3 8 14.3 8 12 12.1 8 12.1 1.7 8 1.7 8zM8 6.2a1.8 1.8 0 1 1 0 3.6 1.8 1.8 0 0 1 0-3.6',
  format:
    'M4.6 4.5c1.2 0 2.1 1.5 2.1 3.5s-.9 3.5-2.1 3.5S2.5 10 2.5 8s.9-3.5 2.1-3.5M8.4 11.4h.01M11.5 4.5c1.2 0 2.1 1.5 2.1 3.5s-.9 3.5-2.1 3.5S9.4 10 9.4 8s.9-3.5 2.1-3.5',
} as const

export type IconName = keyof typeof icons

export function Icon({ name, className = '' }: { name: IconName; className?: string }): ReactElement {
  const icon = icons[name]
  const [path, faint] = typeof icon === 'string' ? [icon] : icon
  return (
    <svg className={`pte-icon ${className}`} viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
      {faint && <path className="pte-faint" d={faint} />}
      <path d={path} />
    </svg>
  )
}
