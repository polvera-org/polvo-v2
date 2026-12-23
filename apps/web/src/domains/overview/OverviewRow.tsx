import { CaretRightIcon } from '@phosphor-icons/react'
import type { ReactNode } from 'react'
import { Button } from '../../ui/Button'

export const Dot = () => <span className="overview-dot">·</span>

/**
 * One thing in a list: a picture, its name, words about it, and a time. Without `open` it leads nowhere.
 * `action` is a button of its own beside the row.
 */
export function OverviewRow({
  picture,
  title,
  meta,
  open,
  action,
  children,
}: {
  picture: ReactNode
  title: ReactNode
  meta?: string
  open?: () => void
  action?: ReactNode
  /** Each one is a line. */
  children?: ReactNode
}) {
  const content = (
    <>
      <span className="overview-picture">{picture}</span>
      <span className="overview-words">
        <span className="overview-name">{title}</span>
        {children}
      </span>
      {meta && <span className="overview-meta">{meta}</span>}
      {open && <CaretRightIcon className="overview-caret" weight="bold" />}
    </>
  )
  return (
    <li>
      {open ? (
        <Button className="overview-row" onClick={open}>
          {content}
        </Button>
      ) : (
        <div className="overview-row">{content}</div>
      )}
      {action}
    </li>
  )
}
