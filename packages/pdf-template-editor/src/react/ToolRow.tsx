import { useLayoutEffect, useRef, type ReactElement, type ReactNode, type RefObject } from 'react'
import { goThroughTools, keepOneStop } from './focus.js'

/** What a row of tools can do without if there's too little room, in this order. The stylesheet says what that is. */
const dispensable = ['known', 'clear', 'words', 'unusable', 'long', 'all'] as const

/** Leaves out as little of a row as possible for all of its tools to be seen. */
export function fitTools(row: HTMLElement): void {
  for (let count = 0; count <= dispensable.length; count++) {
    row.dataset.without = dispensable.slice(0, count).join(' ')
    if (row.scrollWidth <= row.clientWidth) break
  }
  // The one that Tab leads to may be left out now.
  keepOneStop(row)
}

export interface ToolRowProps {
  label: string
  className?: string
  /** Gets the element of the row. */
  row?: RefObject<HTMLDivElement | null>
  children: ReactNode
}

/** A row of tools. Tab only stops there once, and the arrow keys go from one tool to the next. */
export function ToolRow({ label, className = '', row: outer, children }: ToolRowProps): ReactElement {
  const inner = useRef<HTMLDivElement>(null)
  const ref = outer ?? inner
  // Its tools change with what is selected, and the room for them with the size of the window.
  useLayoutEffect(() => {
    const row = ref.current!
    const changes = new MutationObserver((records) => {
      // What is in the windows that open below the tools needs no room in the row.
      const isInRow = ({ target }: MutationRecord) =>
        !(target instanceof Element ? target : target.parentElement)?.closest('.pte-popover')
      if (records.some(isInRow)) fitTools(row)
    })
    changes.observe(row, { subtree: true, childList: true, characterData: true, attributeFilter: ['class', 'disabled'] })
    const size = new ResizeObserver(() => fitTools(row))
    size.observe(row)
    fitTools(row)
    return () => {
      changes.disconnect()
      size.disconnect()
    }
  }, [ref])
  return (
    <div
      ref={ref}
      className={`pte-tools ${className}`}
      role="toolbar"
      aria-label={label}
      onFocus={({ currentTarget, target }) => keepOneStop(currentTarget, target)}
      onKeyDown={goThroughTools}
    >
      {children}
    </div>
  )
}
