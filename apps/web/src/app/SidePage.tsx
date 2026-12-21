import { useEffect, useRef, type ReactNode } from 'react'
import { ArrowLeftIcon, PlusIcon } from '@phosphor-icons/react'
import { RailButton } from '../domains/workspace/sidebarShared'
import { Button } from '../ui/Button'
import { Sidebar } from '../ui/Sidebar'
import './sidePage.css'

/** What SpaceApp gives every page: the header with the space switcher, and whether this is a phone. */
export type PageFrame = {
  head: (trail?: ReactNode) => ReactNode
  compact: boolean
}

/** A page with a list on the left and the chosen thing on the right. */
export function SidePage({
  frame,
  label,
  trail,
  create,
  list,
  foot,
  empty,
  showDetail,
  children,
}: {
  frame: PageFrame
  /** Names the list for a screen reader. */
  label: string
  /** The list's actions, in the header row beside the space switcher. */
  trail?: ReactNode
  /** Makes a new thing of the list. In the header, or a round button near the thumb on a phone. */
  create?: { title: string; label: string; click: () => void }
  list: ReactNode
  foot?: ReactNode
  /** Shown while there is nothing to list: in the detail, or on a phone in the list. */
  empty?: ReactNode
  /** On a phone, the detail fills the screen instead of the list. */
  showDetail: boolean
  /** The detail: one or more `<section>` columns, each starting with a DetailBar. */
  children: ReactNode
}) {
  const main = useRef<HTMLDivElement>(null)
  // On a phone the row that was tapped hides, so the focus goes to Back, and to the row again after it.
  const covered = frame.compact && showDetail
  useEffect(() => {
    if (!covered || main.current?.contains(document.activeElement)) return
    const row = document.activeElement as HTMLElement | null
    main.current?.querySelector<HTMLButtonElement>('.detail-bar button')?.focus()
    return () => row?.focus()
  }, [covered])
  return (
    <div className="side-page">
      <Sidebar
        name={label.toLowerCase()}
        width={300}
        min={200}
        className="side side-list"
        aria-label={label}
        hidden={covered}
      >
        {frame.head(
          <>
            {trail}
            {create && !frame.compact && (
              <RailButton title={create.title} label={create.label} click={create.click}>
                <PlusIcon />
              </RailButton>
            )}
          </>,
        )}
        <div className="side-scroll">
          {list}
          {frame.compact && empty}
        </div>
        {/* An empty page has the same button in the middle. */}
        {create && frame.compact && !empty && (
          <div className="fab-spot">
            <Button variant="primary" className="fab" aria-label={create.title} onClick={create.click}>
              <PlusIcon />
            </Button>
          </div>
        )}
        {foot}
      </Sidebar>
      <div ref={main} className="side-page-main" hidden={frame.compact && !showDetail}>
        {empty && (
          <section>
            <DetailBar>
              <strong>{label}</strong>
            </DetailBar>
            {empty}
          </section>
        )}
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

/** An empty page or a missing thing: an icon or illustration, a title, a line of words, the way forward. */
export function PageEmpty({
  icon,
  title,
  children,
  actions,
}: {
  icon: ReactNode
  title: string
  children?: ReactNode
  /** One or two buttons, the first thing to make first. */
  actions?: ReactNode
}) {
  return (
    <div className="page-empty">
      {icon}
      <strong>{title}</strong>
      {children}
      {actions && <div className="page-empty-actions">{actions}</div>}
    </div>
  )
}
