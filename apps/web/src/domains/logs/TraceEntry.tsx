import { useState, type ReactNode } from 'react'
import { ArrowsSplitIcon, CaretRightIcon, PuzzlePieceIcon, SparkleIcon, UserIcon } from '@phosphor-icons/react'
import type { ThreadInfo, TraceMessage, TraceTeammateTurn, TraceToolCall } from '../../api'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { fadeIn } from '../../ui/enter'
import { splitAttachments } from '../chat/attachmentLinks'
import { TOOL_ICONS } from '../chat/ToolCalls'
import { inputLines, kindOf, took, toolTime, toolWords } from '../chat/toolWords'
import { count } from '../overview/words'
import { workedFor, type Entry } from './timeline'
import { TurnState } from './TurnState'
import { firstPart, priceWords, sinceStart, usageWords } from './words'

type Shared = {
  /** The turn has ended. */
  over: boolean
  /** Whose turn it is. */
  agentId: string
  agents: Agent[]
  threads?: ThreadInfo[]
  show: (runId: string) => void
}

/** One thing that happened: when, a mark of what it is, and what there is to read. */
export function TraceEntry({ entry, start, ...shared }: Shared & { entry: Entry; start: number }) {
  const { mark, body } = partsOf(entry, shared)
  const at = new Date(entry.at)
  return (
    <li className="trace-entry">
      <time className="trace-time" dateTime={at.toISOString()} title={at.toLocaleTimeString()}>
        {sinceStart(entry.at - start)}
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
      const { mark, name, what } = sender(entry.message, shared)
      return { mark, body: <Message message={entry.message} name={name} what={what} /> }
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
            <b>{entry.usage.model}</b> <span>{usageWords(entry.usage)}</span> <span>{priceWords(entry.usage)}</span>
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
    return { mark: agent && <Avatar agent={agent} size={20} />, name: agent?.name ?? agentId }
  }
  const from = message.from_thread_id
  const agent = by(threads?.find(({ id }) => id === from)?.agent_id)
  return {
    mark: agent ? <Avatar agent={agent} size={20} /> : <ArrowsSplitIcon size={15} />,
    name: agent?.name ?? (from ? 'A teammate' : 'Workflow'),
    what: message.step_outcome ? 'result' : 'task',
  }
}

function Message({ message, name, what }: { message: TraceMessage; name: string; what?: string }) {
  const { text, names } = splitAttachments(message.text)
  return (
    <>
      <p className="trace-who">
        <b>{name}</b> {what && <span>{what}</span>}
      </p>
      {text && <LongText text={text} />}
      {names.length > 0 && <p className="trace-hint">With {names.join(', ')}</p>}
      {message.cut && <Cut>The rest of this text is not shown: the turn is too long to load whole.</Cut>}
    </>
  )
}

function Tool({ tool, over }: { tool: TraceToolCall; over: boolean }) {
  const [open, setOpen] = useState(false)
  const time = tool.finished_at ? toolTime([tool]) : over ? 'Not finished' : 'Running'
  return (
    <>
      <Button className="pv-tool" aria-expanded={open} onClick={() => setOpen(!open)}>
        <span className="pv-tool-words">{toolWords(tool)}</span>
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
        <code>{tool.name}</code> at {new Date(tool.started_at).toLocaleTimeString()}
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
        <b>{name}</b> {turn.title}
      </span>
      <span className="pv-tool-meta trace-given">
        <TurnState turn={turn} />
        {time !== undefined && <span>{took(time)}</span>}
      </span>
      <CaretRightIcon className="pv-tool-caret" size={12} />
    </Button>
  )
}

/** Plain text, of which a long one shows its first lines and the rest when asked. */
function LongText({ text, code = false }: { text: string; code?: boolean }) {
  const [whole, setWhole] = useState(false)
  const first = firstPart(text)
  return (
    <>
      <div className={code ? 'trace-code' : 'trace-text'} data-folded={(first !== null && !whole) || undefined}>
        {whole ? text : (first ?? text)}
      </div>
      {first !== null && (
        <Button variant="link" className="trace-more" aria-expanded={whole} onClick={() => setWhole(!whole)}>
          {whole ? 'Show less' : 'Show all'}
        </Button>
      )}
    </>
  )
}
