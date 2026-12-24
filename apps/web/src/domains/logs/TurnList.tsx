import { useLayoutEffect, useRef } from 'react'
import type { Turn } from '../../api'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import type { ChatInfo } from '../chat/chatInfo'
import { took } from '../chat/toolWords'
import { groupBy } from '../overview/turns'
import { useNow } from '../overview/useNow'
import { clock } from '../overview/words'
import { TurnState } from './TurnState'
import type { useTurns } from './useTurns'
import { dayOf, tokens } from './words'

/** When a turn began, or ended if it never began. One that waits has no time yet. */
const timeOf = ({ started_at, ended_at }: Turn) => {
  const at = started_at ?? ended_at
  return at ? Date.parse(at) : undefined
}

/** The turns of the space by day, the newest first. */
export function TurnList({
  turns,
  more,
  loadingOlder,
  failed,
  reload,
  showOlder,
  agents,
  chatOf,
  current,
  show,
}: ReturnType<typeof useTurns> & {
  agents: Agent[]
  chatOf: (thread: string) => ChatInfo
  /** The turn on screen. */
  current?: string
  show: (runId: string) => void
}) {
  const now = useNow()
  const list = useRef<HTMLDivElement>(null)
  /** The last turn that showed when older ones were asked for. */
  const lastBefore = useRef<string>(undefined)
  useLayoutEffect(() => {
    if (!lastBefore.current || loadingOlder) return
    const rows = [...(list.current?.querySelectorAll<HTMLElement>('[data-turn]') ?? [])]
    const last = rows.findIndex((row) => row.dataset.turn === lastBefore.current)
    lastBefore.current = undefined
    // Who scrolled away meanwhile stays there: the last row, right above the new ones, is out of view.
    const bottom = list.current?.closest('.side-scroll')?.getBoundingClientRect().bottom ?? 0
    if (last < 0 || rows[last].getBoundingClientRect().bottom > bottom) return
    // The button is further down now, or gone. Who went elsewhere meanwhile stays there.
    const at = document.activeElement
    if (!at || at === document.body || at.closest('.logs-older')) rows[last + 1]?.focus({ preventScroll: true })
  }, [loadingOlder])
  if (!turns)
    return failed ? (
      <div className="logs-failed" role="alert">
        <strong>The turns did not load</strong>
        <Button variant="quiet" onClick={reload}>
          Try again
        </Button>
      </div>
    ) : (
      <ListBones />
    )
  if (!turns.length) return <p className="page-note">No turns yet.</p>
  const days = groupBy(turns, (turn) => dayOf(timeOf(turn) ?? now, now))
  return (
    <div className="logs-list" ref={list}>
      {[...days].map(([day, turns]) => (
        <section key={day} aria-label={day}>
          <h2>{day}</h2>
          <ul>
            {turns.map((turn) => {
              const agent = agents.find(({ id }) => id === turn.agent_id)
              const at = timeOf(turn)
              const time = turn.started_at && turn.ended_at && Date.parse(turn.ended_at) - Date.parse(turn.started_at)
              return (
                <li key={turn.run_id}>
                  <Button
                    className="logs-row"
                    data-turn={turn.run_id}
                    aria-current={turn.run_id === current || undefined}
                    onClick={() => show(turn.run_id)}
                  >
                    <span className="logs-picture">{agent && <Avatar agent={agent} size={26} />}</span>
                    <span className="logs-words">
                      <span className="logs-first">
                        <span className="logs-name">
                          <b>
                            <bdi>{agent?.name ?? turn.agent_id}</bdi>
                          </b>{' '}
                          <bdi>{chatOf(turn.thread_id).title}</bdi>
                        </span>
                        {at !== undefined && <time dateTime={new Date(at).toISOString()}>{clock(new Date(at))}</time>}
                      </span>
                      <span className="logs-line">
                        <TurnState turn={turn} />
                        {typeof time === 'number' && <span>{took(time)}</span>}
                        {turn.tokens !== undefined && <span>{tokens(turn.tokens)} tokens</span>}
                      </span>
                    </span>
                  </Button>
                </li>
              )
            })}
          </ul>
        </section>
      ))}
      {more && (
        <div className="logs-older" role="status">
          {failed && loadingOlder && 'Older turns did not load. '}
          <Button
            variant="link"
            // Not `disabled`, which would take the focus away.
            aria-disabled={(loadingOlder && !failed) || undefined}
            onClick={() => {
              if (!loadingOlder) {
                lastBefore.current = turns.at(-1)?.run_id
                showOlder()
              } else if (failed) reload()
            }}
          >
            {!loadingOlder ? 'Show older turns' : failed ? 'Try again' : 'Loading older turns…'}
          </Button>
        </div>
      )}
    </div>
  )
}

function ListBones() {
  return (
    <>
      <span className="logs-hidden" role="status">
        Loading the turns…
      </span>
      <div className="logs-list bones" aria-hidden>
        <h2>
          <Bone width="3rem" />
        </h2>
        {[9, 7, 8, 6, 9, 7].map((width, n) => (
          <div key={n} className="logs-row">
            <Bone width={26} height={26} />
            <span className="logs-words">
              <span className="logs-name">
                <Bone width={`${width}rem`} at={0.08} />
              </span>
              <span className="logs-line">
                <Bone width={`${width - 2}rem`} at={0.12} />
              </span>
            </span>
          </div>
        ))}
      </div>
    </>
  )
}
