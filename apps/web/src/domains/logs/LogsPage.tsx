import { useContext, useMemo } from 'react'
import { flushSync } from 'react-dom'
import { LogsArt } from '../../app/emptyArt'
import { PageEmpty, SidePage } from '../../app/SidePage'
import type { Agent, Open } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { useListedThreads } from '../backend/useListedThreads'
import { chatInfo } from '../chat/chatInfo'
import { TraceView } from './TraceView'
import { TurnList } from './TurnList'
import { useTurns } from './useTurns'
import './logs.css'

/** The row of a turn that is on screen. The one in a trace comes after the one in the list. */
const rowOf = (runId: string) =>
  [...document.querySelectorAll<HTMLElement>(`[data-turn="${CSS.escape(runId)}"]`)].findLast((row) => row.offsetParent)

/** The part of Settings with the turns of a space, and one of them as a trace. It reads what is stored anyway and records nothing. */
export function LogsPage({
  narrow,
  spaceId,
  agents,
  trail,
  setTrail,
  open,
}: {
  /** There is room for the list or for a turn, not for both. */
  narrow: boolean
  spaceId: string
  agents: Agent[]
  /** The turn on screen, after the ones that led to it. */
  trail: string[]
  setTrail: (trail: string[]) => void
  open: Open
}) {
  const { space } = useContext(BackendContext)
  const list = useTurns(spaceId)
  const { turns } = list
  useListedThreads(useMemo(() => (turns ?? []).map(({ thread_id }) => thread_id), [turns]))
  const chatOf = (thread: string) => chatInfo(space?.threads, thread)

  /** Goes to the turn before this one or to the list, and gives the focus to the row that led here. */
  const back = () => {
    const left = trail.at(-1)
    flushSync(() => setTrail(trail.slice(0, -1)))
    if (left) rowOf(left)?.focus()
  }

  const empty = turns?.length === 0 && !trail.length && (
    <PageEmpty icon={<LogsArt />} title="No turns yet">
      <p>Each time an agent answers or works, it is one turn. Here you will see what it did, step by step.</p>
    </PageEmpty>
  )
  return (
    <SidePage
      frame={{ compact: narrow, head: () => <h1 className="logs-title">Logs</h1> }}
      label="Turns"
      showDetail={trail.length > 0}
      list={
        narrow && empty ? (
          empty
        ) : (
          <TurnList {...list} agents={agents} chatOf={chatOf} current={trail.at(-1)} show={(id) => setTrail([id])} />
        )
      }
      foot={
        <p className="page-note logs-kept">
          Polvo keeps every turn: its messages, tool calls, tokens and cost. Long tool texts are saved shortened.
          Deleting a chat deletes its turns but keeps their tokens and cost. An agent’s main chat cannot be deleted.
        </p>
      }
    >
      {/* The turns that led here stay as they were left, for the way back. */}
      {trail.map((id, at) => (
        <TraceView
          key={id}
          spaceId={spaceId}
          runId={id}
          hidden={at < trail.length - 1}
          agents={agents}
          threads={space?.threads}
          back={(narrow || at > 0) && { label: at ? 'Back to the turn before' : 'Back to turns', click: back }}
          close={back}
          show={(next) => setTrail([...trail, next])}
          open={open}
        />
      ))}
      {!trail.length &&
        (empty || (
          <PageEmpty icon={<LogsArt />} title="Pick a turn">
            <p>See what was said, which tools ran and for how long, and what it used.</p>
          </PageEmpty>
        ))}
    </SidePage>
  )
}
