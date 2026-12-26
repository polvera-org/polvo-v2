import { useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { ArrowsSplitIcon, CaretRightIcon, PuzzlePieceIcon, SparkleIcon, UserIcon } from '@phosphor-icons/react'
import type { ThreadInfo, TraceMessage, TraceTeammateTurn, TraceToolCall } from '../../api'
import { Avatar } from '../../shared/Avatar'
import type { Agent, Open } from '../../shared/model'
import { Button } from '../../ui/Button'
import { fadeIn } from '../../ui/enter'
import { MessageFiles, MessageText, messageText } from '../chat/ChatMarkdown'
import { TOOL_ICONS } from '../chat/ToolCalls'
import { inputLines, kindOf, took, toolTime, toolWords } from '../chat/toolWords'
import { count } from '../overview/words'
import { LongText } from './text'
import { workedFor, type Entry } from './timeline'
import { TurnState } from './TurnState'
import { priceWords, sinceStart, usageWords } from './words'

type Shared = {
  /** The turn has ended. */
  over: boolean
  /** The turn's chat holds text from outside Polvo. */
  outside: boolean
  spaceId: string
  threadId: string
  /** Whose turn it is. */
  agentId: string
  agents: Agent[]
  threads?: ThreadInfo[]
  show: (runId: string) => void
  /** Opens a file that a message links to. */
  open: Open
}

/** One thing that happened: when, a mark of what it is, and what there is to read. */
export function TraceEntry({ entry, start, ...shared }: Shared & { entry: Entry; start: number }) {
  const { mark, body } = partsOf(entry, shared)
  const at = new Date(entry.at)
  const after = Math.max(0, entry.at - start)
  return (
    <li className="trace-entry">
      <time
        className="trace-time"
        dateTime={at.toISOString()}
        title={`${at.toLocaleTimeString()}, ${took(after)} after the start`}
      >
        {sinceStart(after)}
      </time>
      <span className="trace-mark" aria-hidden>
        {mark}
      </span>
      <div className="trace-body">{body}</div>
    </li>
  )
}

function partsOf(entry: Entry, shared: Shared): { mark: ReactNode; body: ReactNode } {
  switch (entry.kind) {
    case 'message': {
      const { mark, name, what, author } = sender(entry.message, shared)
      return { mark, body: <Message message={entry.message} name={name} what={what} author={author} {...shared} /> }
    }
    case 'tool': {
      const Icon = TOOL_ICONS[kindOf(entry.tool)]
      return { mark: <Icon size={15} />, body: <Tool tool={entry.tool} over={shared.over} /> }
    }
    case 'teammate': {
      const agent = shared.agents.find(({ id }) => id === entry.turn.agent_id)
      return {
        mark: agent ? <Avatar agent={agent} size={20} /> : <ArrowsSplitIcon size={15} />,
        body: <TeammateTurn turn={entry.turn} name={agent?.name ?? entry.turn.agent_id} show={shared.show} />,
      }
    }
    case 'usage':
      return {
        mark: <SparkleIcon size={15} />,
        body: (
          <p className="trace-usage">
            <b>
              <bdi>{entry.usage.model}</bdi>
            </b>{' '}
            <span>{usageWords(entry.usage)}</span> <span>{priceWords(entry.usage)}</span>
          </p>
        ),
      }
  }
}

/** Who said it. What came from another chat or from outside says so. */
function sender(message: TraceMessage, { agentId, agents, threads }: Shared) {
  const by = (id?: string) => agents.find((agent) => agent.id === id)
  if (message.role === 'user') return { mark: <UserIcon size={15} />, name: 'You' }
  if (message.role === 'outside')
    return {
      mark: <PuzzlePieceIcon size={15} />,
      name: message.source?.service ?? 'Outside',
      what: message.source?.sender,
    }
  if (message.role === 'assistant') {
    const agent = by(agentId)
    return { mark: agent && <Avatar agent={agent} size={20} />, name: agent?.name ?? agentId, author: agentId }
  }
  const from = message.from_thread_id
  const agent = by(threads?.find(({ id }) => id === from)?.agent_id)
  return {
    mark: agent ? <Avatar agent={agent} size={20} /> : <ArrowsSplitIcon size={15} />,
    name: agent?.name ?? (from ? 'A teammate' : 'Workflow'),
    what: message.step_outcome ? 'result' : 'task',
    author: agent?.id,
  }
}

function Message({
  message,
  name,
  what,
  author,
  open,
  outside,
  spaceId,
  threadId,
  over,
}: {
  message: TraceMessage
  name: string
  what?: string
  /** The agent who wrote it. */
  author?: string
} & Pick<Shared, 'open' | 'outside' | 'spaceId' | 'threadId' | 'over'>) {
  // As in the chat, only what the agent says while its turn runs may name a file that is still to come.
  const live = !over && message.role === 'assistant'
  return (
    <>
      <p className="trace-who">
        <b>
          <bdi>{name}</bdi>
        </b>{' '}
        {what && <bdi>{what}</bdi>}
      </p>
      {messageText(message) && <Said message={message} outside={outside} author={author} open={open} live={live} />}
      <MessageFiles message={message} spaceId={spaceId} threadId={threadId} />
      {message.cut && <Cut>The rest of this text is not shown: the turn is too long to load whole.</Cut>}
    </>
  )
}

/**
 * A message as the chat shows it. One that is higher than the cut in `logs.css` is folded until asked: all of
 * it is there, so what shows stays put.
 */
function Said({
  message,
  ...shown
}: {
  message: TraceMessage
  outside: boolean
  author?: string
  open: Open
  live: boolean
}) {
  const [whole, setWhole] = useState(false)
  const [long, setLong] = useState(false)
  const text = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    const content = text.current!
    // The stylesheet's cut, read while it applies: an opened text has none.
    let cut = Infinity
    const measure = () => {
      // Not on screen, as behind a turn that this one led to.
      if (!content.offsetHeight) return
      cut = parseFloat(getComputedStyle(content.parentElement!).maxHeight) || cut
      setLong(content.offsetHeight > cut)
    }
    measure()
    // For a window that is resized, and a picture that loads late.
    const resized = new ResizeObserver(measure)
    resized.observe(content)
    return () => resized.disconnect()
  }, [])
  return (
    <>
      <div
        className="trace-said"
        data-whole={whole || undefined}
        data-folded={(long && !whole) || undefined}
        // Who gets to a link by keyboard sees it.
        onFocus={(event) => long && event.target.matches(':focus-visible') && setWhole(true)}
      >
        <div ref={text} className="trace-said-text">
          <MessageText message={message} {...shown} />
        </div>
      </div>
      {long && (
        <Button variant="link" className="trace-more" aria-expanded={whole} onClick={() => setWhole(!whole)}>
          {whole ? 'Show less' : 'Show all'}
        </Button>
      )}
    </>
  )
}

function Tool({ tool, over }: { tool: TraceToolCall; over: boolean }) {
  const [open, setOpen] = useState(false)
  const time = tool.finished_at ? toolTime([tool]) : over ? 'Not finished' : 'Running'
  return (
    <>
      <Button className="pv-tool" aria-expanded={open} onClick={() => setOpen(!open)}>
        <bdi className="pv-tool-words">{toolWords(tool)}</bdi>
        {tool.is_error && <span className="pv-tool-failed">Failed</span>}
        {tool.cut && <span className="trace-cut-tag">Cut</span>}
        <span className="pv-tool-meta">{time}</span>
        <CaretRightIcon className="pv-tool-caret" size={12} />
      </Button>
      {open && <ToolDetails tool={tool} over={over} />}
    </>
  )
}

/** All that a call was asked and answered, as plain text: it can come from anywhere, so nothing in it is drawn or loaded. */
function ToolDetails({ tool, over }: { tool: TraceToolCall; over: boolean }) {
  const input = inputLines(tool.input)
  const noInput = tool.cut && tool.input === null
  return (
    <div ref={fadeIn} className="trace-details">
      <p className="trace-hint">
        <code>
          <bdi>{tool.name}</bdi>
        </code>{' '}
        at {new Date(tool.started_at).toLocaleTimeString()}
      </p>
      <h2>Input</h2>
      {input ? <LongText text={input} code /> : <p className="trace-hint">{noInput ? 'Not shown.' : 'None.'}</p>}
      <h2>{tool.is_error ? 'Error' : 'Result'}</h2>
      {tool.output ? (
        <LongText text={tool.output} code />
      ) : (
        <p className="trace-hint">
          {tool.finished_at ? 'No text.' : over ? 'None: the turn ended first.' : 'Not there yet.'}
        </p>
      )}
      {!!tool.images?.length && (
        <p className="trace-hint">With {count(tool.images.length, 'picture')}, which the chat shows.</p>
      )}
      {tool.cut && (
        <Cut>
          {noInput
            ? 'The input is not shown, and the result may be cut: the turn is too long to load whole.'
            : 'The result is cut: the turn is too long to load whole.'}
        </Cut>
      )}
    </div>
  )
}

const Cut = ({ children }: { children: string }) => <p className="trace-cut">{children}</p>

function TeammateTurn({ turn, name, show }: { turn: TraceTeammateTurn; name: string; show: (runId: string) => void }) {
  const time = workedFor(turn)
  return (
    <Button className="pv-tool" data-turn={turn.id} onClick={() => show(turn.id)}>
      <span className="pv-tool-words">
        <b>
          <bdi>{name}</bdi>
        </b>{' '}
        <bdi>{turn.title}</bdi>
      </span>
      <span className="pv-tool-meta trace-given">
        <TurnState turn={turn} />
        {time !== undefined && <span>{took(time)}</span>}
      </span>
      <CaretRightIcon className="pv-tool-caret" size={12} />
    </Button>
  )
}
