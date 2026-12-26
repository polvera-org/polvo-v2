import { useEffect, useMemo, useRef } from 'react'
import { ChatCircleIcon } from '@phosphor-icons/react'
import type { RunRecord, RunTrace, ThreadInfo } from '../../api'
import { DetailBar, PageEmpty } from '../../app/SidePage'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Open } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { chatInfo } from '../chat/chatInfo'
import { holdsOutsideText } from '../chat/ChatMarkdown'
import { took } from '../chat/toolWords'
import { useNow } from '../overview/useNow'
import { RailButton } from '../workspace/sidebarShared'
import { LongText, Names } from './text'
import { entriesOf, traceTime } from './timeline'
import { TraceEntry } from './TraceEntry'
import { TurnState } from './TurnState'
import { useTrace } from './useTrace'
import { costWords, dayAndClock, leftOutWords, tokens, whyStopped } from './words'

/** One turn: how it ended and what it used, then all that happened in it, in the order of time. */
export function TraceView({
  spaceId,
  runId,
  hidden,
  agents,
  threads,
  back,
  close,
  show,
  open,
}: {
  spaceId: string
  runId: string
  /** Another turn, which this one led to, is on screen. */
  hidden: boolean
  agents: Agent[]
  threads?: ThreadInfo[]
  back: { label: string; click: () => void } | false
  /** What Escape does. */
  close: () => void
  /** Shows a turn that this one gave to a teammate. */
  show: (runId: string) => void
  open: Open
}) {
  const { trace, failed, reload } = useTrace(spaceId, runId)
  const found = trace && trace !== 'gone' ? trace : null
  const agent = agents.find(({ id }) => id === found?.turn.agent_id)
  const chat = chatInfo(threads, found?.turn.thread_id)
  // What was pressed is out of sight or far away, so the reader starts here.
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => heading.current?.focus({ preventScroll: true }), [])

  return (
    <section
      className="trace-view"
      hidden={hidden}
      aria-label="Turn"
      onKeyDown={(event) => {
        // Escape in a dialog, such as a large picture, closes that only.
        if (event.key === 'Escape' && !(event.target as Element).closest('dialog')) close()
      }}
    >
      <DetailBar
        back={back}
        actions={
          agent && (
            <RailButton
              title="Open chat"
              label="Open chat"
              click={() => open({ kind: 'chat', id: agent.id, thread: chat.thread })}
            >
              <ChatCircleIcon />
            </RailButton>
          )
        }
      >
        {found && (
          <>
            {agent && <Avatar agent={agent} size={22} />}
            <strong>
              <bdi>{agent?.name ?? found.turn.agent_id}</bdi>
            </strong>
            <small>
              <bdi>{chat.title}</bdi>
            </small>
          </>
        )}
      </DetailBar>
      <div className="trace">
        <div className="trace-page">
          {/* Always the same element, so that it keeps the focus while the turn loads. */}
          <h1 ref={heading} tabIndex={-1} className={found ? 'trace-title' : 'logs-hidden'}>
            {found ? <Title trace={found} /> : trace ? 'This turn is gone' : failed ? 'Not loaded' : 'Loading the turn…'}
          </h1>
          {found ? (
            <Trace spaceId={spaceId} trace={found} agents={agents} threads={threads} show={show} open={open} />
          ) : trace ? (
            <PageEmpty icon={null} title="This turn is gone">
              <span>It was deleted with its chat.</span>
            </PageEmpty>
          ) : failed ? (
            <div className="page-empty" role="alert">
              <strong>This turn did not load</strong>
              <Button variant="quiet" onClick={reload}>
                Try again
              </Button>
            </div>
          ) : (
            <TraceBones />
          )}
        </div>
      </div>
    </section>
  )
}

function Title({ trace }: { trace: RunTrace }) {
  const time = traceTime(trace)
  return (
    <>
      <TurnState turn={trace.turn} />
      {time !== undefined && ` ${trace.turn.outcome === 'succeeded' ? 'in' : 'after'} ${took(time)}`}
    </>
  )
}

function Trace({
  spaceId,
  trace,
  agents,
  threads,
  show,
  open,
}: {
  spaceId: string
  trace: RunTrace & { outside: boolean }
  agents: Agent[]
  threads?: ThreadInfo[]
  show: (runId: string) => void
  open: Open
}) {
  const now = useNow()
  const entries = useMemo(() => entriesOf(trace), [trace])
  const { turn, tools, used, left_out } = trace
  const outside = holdsOutsideText(trace.outside, trace.messages)
  const start = Date.parse(turn.started_at ?? turn.created_at)
  const waited = start - Date.parse(turn.created_at)
  const failedTools = tools.filter(({ is_error }) => is_error).length
  const leftOut = leftOutWords(left_out)
  const hours = (entries.at(-1)?.at ?? start) - start >= 3_600_000
  return (
    <>
      <dl className="trace-facts">
        <div>
          <dt>{turn.started_at ? 'Started' : 'Asked'}</dt>
          <dd>
            {dayAndClock(start, now)}
            {waited >= 1000 && <small> after waiting {took(waited)}</small>}
          </dd>
        </div>
        {tools.length > 0 && (
          <div>
            <dt>Tool calls</dt>
            <dd>
              {tools.length + left_out.tools}
              {failedTools > 0 && !left_out.tools && <small>, {failedTools} failed</small>}
            </dd>
          </div>
        )}
        {used && (
          <>
            <div>
              <dt>Tokens</dt>
              <dd>
                {tokens(used.input_tokens)} <small>in</small>
                {used.cache_read_tokens > 0 && (
                  <>
                    {' '}
                    <span>
                      <small>({tokens(used.cache_read_tokens)} from cache)</small>
                    </span>
                  </>
                )}
                <small>,</small>{' '}
                <span>
                  {tokens(used.output_tokens)} <small>out</small>
                </span>
              </dd>
            </div>
            <div>
              <dt>Cost</dt>
              <dd>{costWords(used)}</dd>
            </div>
            <div>
              <dt>{used.models.length > 1 ? 'Models' : 'Model'}</dt>
              <dd>
                <Names names={used.models} />
              </dd>
            </div>
          </>
        )}
      </dl>
      {turn.error && <WhyItStopped error={turn.error} />}
      {leftOut && (
        <p className="trace-note">
          This turn is long, so its log has the last 500 entries of each kind. Not shown from before: {leftOut}.
        </p>
      )}
      <ol className="trace-entries" data-hours={hours || undefined} aria-label="What happened">
        {entries.map((entry) => (
          <TraceEntry
            key={entry.key}
            entry={entry}
            start={start}
            outside={outside}
            spaceId={spaceId}
            threadId={turn.thread_id}
            over={!!turn.outcome}
            agentId={turn.agent_id}
            agents={agents}
            threads={threads}
            show={show}
            open={open}
          />
        ))}
      </ol>
    </>
  )
}

function WhyItStopped({ error }: { error: NonNullable<RunRecord['error']> }) {
  const { words, more } = whyStopped(error)
  return (
    <div className="pv-error trace-error">
      <div>
        <p>
          <strong>Why it stopped</strong>{' '}
          <code>
            <bdi>{error.code}</bdi>
          </code>
        </p>
        {words && <p>{words}</p>}
        {more && <LongText text={more} />}
      </div>
    </div>
  )
}

function TraceBones() {
  return (
    <div className="bones" aria-hidden>
      <p className="trace-title">
        <Bone width="9rem" />
      </p>
      <div className="trace-facts">
        {[5, 3, 6, 4].map((width, n) => (
          <div key={n}>
            <dt>
              <Bone width="3rem" at={n / 8} />
            </dt>
            <dd>
              <Bone width={`${width}rem`} at={n / 8} />
            </dd>
          </div>
        ))}
      </div>
      <div className="trace-entries">
        {[20, 14, 17, 11, 23].map((width, n) => (
          <div key={n} className="trace-entry">
            <span className="trace-time">
              <Bone width="1.6rem" />
            </span>
            <span className="trace-mark">
              <Bone width={20} height={20} at={0.05} />
            </span>
            <span className="trace-body">
              <Bone width={`${width}rem`} at={0.1} />
            </span>
          </div>
        ))}
      </div>
    </div>
  )
}
