import type { ReactNode } from 'react'
import { ArrowLeftIcon } from '@phosphor-icons/react'
import { RailButton } from '../domains/workspace/sidebarShared'
import './sidePage.css'

/** What SpaceApp gives every page: the header with the space switcher, and whether this is a phone. */
export type PageFrame = { head: (trail?: ReactNode) => ReactNode; compact: boolean }

/** A page with a list on the left and the chosen thing on the right. */
export function SidePage({
  frame,
  label,
  trail,
  list,
  foot,
  showDetail,
  children,
}: {
  frame: PageFrame
  /** Names the list for a screen reader. */
  label: string
  /** The list's actions, in the header row beside the space switcher. */
  trail?: ReactNode
  list: ReactNode
  foot?: ReactNode
  /** On a phone, the detail fills the screen instead of the list. */
  showDetail: boolean
  /** The detail: one or more `<section>` columns, each starting with a DetailBar. */
  children: ReactNode
}) {
  return (
    <div className="side-page">
      <aside className="side side-list" aria-label={label} hidden={frame.compact && showDetail}>
        {frame.head(trail)}
        <div className="side-scroll">{list}</div>
        {foot}
      </aside>
      <div className="side-page-main" hidden={frame.compact && !showDetail}>
        {children}
      </div>
    </div>
  )
}

/** The header of a detail column, on the same row as the head of the list. */
export function DetailBar({
  back,
  children,
  actions,
}: {
  /** On phones: the way back to the list. */
  back?: { label: string; click: () => void } | false
  children: ReactNode
  actions?: ReactNode
}) {
  return (
    <header className="bar detail-bar">
      {back && (
        <RailButton title={back.label} click={back.click}>
          <ArrowLeftIcon />
        </RailButton>
      )}
      <div className="detail-title">{children}</div>
      <span className="spacer" />
      {actions}
    </header>
  )
}

export function PageEmpty({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="page-empty">
      {icon}
      <strong>{title}</strong>
      {children}
    </div>
  )
}
