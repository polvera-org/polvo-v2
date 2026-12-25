import { CheckCircleIcon, XIcon } from '@phosphor-icons/react'
import { useEffect, useRef, useState } from 'react'
import type { Agent } from '../../shared/model'
import { Avatar } from '../../shared/Avatar'
import { Button } from '../../ui/Button'
import { StatusIcon } from '../tasks/TaskStatusMenu'
import type { ChatInfo } from '../chat/chatInfo'
import type { Need } from './needs'
import { Dot, OverviewRow } from './OverviewRow'
import { when } from './words'

/** How many rows show before the owner asks for all. */
export const FIRST = 5

/** What stopped or waits for a yes, and the tasks that do not move. */
export function NeedsYou({
  needs,
  agents,
  now,
  chatOf,
  dismiss,
  openChat,
  openTask,
}: {
  needs: Need[]
  agents: Agent[]
  now: number
  chatOf: (thread?: string) => ChatInfo
  /** Takes a stopped turn off the list for good. It fails when that was not stored. */
  dismiss: (run: string) => Promise<void>
  openChat: (agent: string, thread?: string) => void
  openTask: (id: string) => void
}) {
  const [all, setAll] = useState(false)
  const list = useRef<HTMLUListElement>(null)
  // The button that was pressed is gone, so the focus goes to the first row that it added.
  useEffect(() => {
    if (all) list.current?.querySelectorAll<HTMLElement>('.overview-row')[FIRST]?.focus({ preventScroll: true })
  }, [all])

  const heading = useRef<HTMLHeadingElement>(null)
  const [dismissing, setDismissing] = useState<string>()
  const [notDismissed, setNotDismissed] = useState(false)
  /** The place of the row that was dismissed, until the focus has a new home. */
  const gone = useRef<number>(null)
  async function dismissRow(run: string, place: number) {
    setDismissing(run)
    setNotDismissed(false)
    try {
      await dismiss(run)
      gone.current = place
    } catch {
      setNotDismissed(true)
    }
    setDismissing(undefined)
  }
  // Its button is gone too: the focus goes to the row that took its place, the one before it, or the heading.
  useEffect(() => {
    if (gone.current === null) return
    const rows = list.current?.querySelectorAll<HTMLElement>('.overview-row') ?? []
    const next = rows[Math.min(gone.current, rows.length - 1)] ?? heading.current
    next?.focus({ preventScroll: true })
    gone.current = null
  }, [needs])

  if (!needs.length)
    return (
      <section className="overview-wide" aria-labelledby="overview-needs">
        <h2 id="overview-needs" className="overview-hidden" ref={heading} tabIndex={-1}>
          Needs you
        </h2>
        <p className="overview-calm">
          <CheckCircleIcon /> Nothing stopped. Nothing to approve.
        </p>
      </section>
    )
  return (
    <section
      className="overview-wide overview-needs"
      aria-labelledby="overview-needs"
      data-unfolded={all && needs.length > FIRST}
    >
      <h2 id="overview-needs" ref={heading} tabIndex={-1}>
        Needs you <span className="overview-count">{needs.length}</span>
      </h2>
      <ul ref={list}>
        {(all ? needs : needs.slice(0, FIRST)).map((need, place) => {
          const meta = when(need.at, now)
          if (need.kind === 'task')
            return (
              <OverviewRow
                key={need.key}
                picture={<StatusIcon status={need.why ? 'doing' : 'todo'} />}
                title={
                  <>
                    {need.title}
                    <Dot />
                    <span>{need.state}</span>
                  </>
                }
                meta={meta}
                open={() => openTask(need.task)}
              >
                {need.why && <span className="overview-line">{need.why}</span>}
              </OverviewRow>
            )
          const agent = agents.find(({ id }) => id === need.agent)
          const chat = chatOf(need.thread)
          const name = agent?.name ?? need.agent
          return (
            <OverviewRow
              key={need.key}
              picture={agent && <Avatar agent={agent} size={28} />}
              title={
                need.kind === 'stopped' ? (
                  <>
                    {name} <span className="overview-stopped">stopped</span>
                    <Dot />
                    <span>{chat.title}</span>
                  </>
                ) : (
                  <>
                    {name} proposes a change
                    <Dot />
                    <span>{need.what}</span>
                  </>
                )
              }
              meta={meta}
              open={() => openChat(need.agent, chat.thread)}
              action={
                need.kind === 'stopped' && (
                  <Button
                    variant="tool"
                    className="overview-dismiss"
                    title="Dismiss"
                    aria-label={`Dismiss: ${name} stopped, ${chat.title}`}
                    disabled={dismissing === need.key}
                    onClick={() => void dismissRow(need.key, place)}
                  >
                    <XIcon />
                  </Button>
                )
              }
            >
              <span className="overview-line">
                {need.kind === 'stopped' ? need.why : 'Waits for your yes or no.'}
              </span>
            </OverviewRow>
          )
        })}
      </ul>
      {notDismissed && (
        <p className="overview-not-dismissed" role="alert">
          That was not saved, so it is still here. Try again.
        </p>
      )}
      {!all && needs.length > FIRST && (
        <Button variant="quiet" className="overview-show-all" onClick={() => setAll(true)}>
          Show all {needs.length}
        </Button>
      )}
    </section>
  )
}
