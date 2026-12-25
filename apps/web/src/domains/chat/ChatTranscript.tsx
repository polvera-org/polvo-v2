import { CircleNotchIcon, PuzzlePieceIcon } from '@phosphor-icons/react'
import { Avatar } from '../../shared/Avatar'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import type { ThreadState } from '../../api/reducer'
import type { Delegation, MessageRecord, ToolRecord, WorkflowRun } from '../../api/types'
import { MessageText } from './ChatMarkdown'
import { pictureUrl, toolImageUrl } from '../../api/client'
import { FileChips, isPicture } from './FileChips'
import { splitAttachments } from './attachmentLinks'
import { stateOf, whyStopped } from '../logs/words'
import { FileRows, fileItemsForRun } from './FileSyncRows'
import { ToolCalls } from './ToolCalls'
import { DelegationCards, TeammateMessage, TeammatesWorking, type Team } from './Delegations'
import { WorkflowCards } from './Workflows'

export function ChatTranscript({
  agent,
  state,
  activeRun,
  activeRunId,
  team,
  delegations,
  workflowRuns,
}: {
  agent: Agent
  state: ThreadState
  activeRun: ThreadState['runs'][number] | undefined
  activeRunId: string | null | undefined
  team: Team
  /** What this chat gave to teammates. */
  delegations: Delegation[]
  /** The workflow runs this chat started. */
  workflowRuns: WorkflowRun[]
}) {
  if (!state.messages.length && !activeRunId) {
    return (
      <div className="pv-content-empty">
        <Avatar agent={agent} size={48} />
        <strong>Connected</strong>
        <span>Send a message to start a live run.</span>
      </div>
    )
  }
  // One can also come after the chat was loaded.
  const outside = state.outside || state.messages.some((m) => m.role === 'outside' || m.source)
  // The messages of a run stay together, also when the owner sent the next one meanwhile.
  const turns = new Map<string, MessageRecord[]>()
  for (const message of state.messages) {
    const key = message.run_id ?? message.id
    turns.set(key, [...(turns.get(key) ?? []), message])
  }
  return (
    <div className="pv-content-transcript" role="log" aria-label="Conversation">
      <div className="pv-content-date">Today</div>
      {[...turns].flatMap(([runId, messages]) =>
        partsOf(messages).map((part, i, parts) => {
          const next = parts[i + 1]?.[0].created_at
          const isHere = (at: string) => (!i || at >= part[0].created_at) && (!next || at < next)
          return (
            <Turn
              key={i ? part[0].id : runId}
              agent={agent}
              state={state}
              runId={runId}
              messages={part}
              tools={state.tools.filter((t) => t.run_id === runId && isHere(t.started_at))}
              ends={!next}
              live={runId === activeRun?.id}
              outside={outside}
              team={team}
              delegations={delegations.filter((d) => d.parent_run_id === runId && isHere(d.created_at))}
              workflowRuns={workflowRuns.filter((run) => run.parent_run_id === runId && isHere(run.created_at))}
            />
          )
        }),
      )}
      {activeRun && !isBusy(state, activeRun) && (
        <div className="pv-content-thinking">
          <CircleNotchIcon size={14} />{' '}
          {activeRun.status === 'cancelling' ? `Stopping ${agent.name}…` : `${agent.name} is thinking…`}
        </div>
      )}
      <TeammatesWorking delegations={delegations} team={team} />
    </div>
  )
}

/** The messages of a turn, cut before each one that the user sent while the agent worked. */
function partsOf(messages: MessageRecord[]): MessageRecord[][] {
  const parts: MessageRecord[][] = []
  for (const message of messages) {
    if (message.role === 'user' || !parts.length) parts.push([message])
    else parts[parts.length - 1].push(message)
  }
  return parts
}

/** Whether the transcript already shows the agent at work: it writes, or a tool runs. */
function isBusy(state: ThreadState, run: ThreadState['runs'][number]): boolean {
  if (run.status === 'cancelling') return false
  return (
    state.messages.some((m) => m.run_id === run.id && m.role === 'assistant' && m.status === 'streaming') ||
    state.tools.some((t) => t.run_id === run.id && !t.finished_at)
  )
}

/** What the owner said or a teammate brought, then what the agent said and did, in the order it happened. Or a
 *  part of a turn, when the owner said more in its middle: its last part shows how it ended and its files. */
function Turn({
  agent,
  state,
  runId,
  messages,
  tools,
  ends,
  live,
  outside,
  team,
  delegations,
  workflowRuns,
}: {
  agent: Agent
  state: ThreadState
  runId: string
  messages: MessageRecord[]
  tools: ToolRecord[]
  /** This is the last part of the turn. */
  ends: boolean
  live: boolean
  /** The chat holds text from outside Polvo. */
  outside: boolean
  team: Team
  delegations: Delegation[]
  workflowRuns: WorkflowRun[]
}) {
  const steps = stepsOf(
    messages.filter((m) => m.role === 'assistant'),
    tools,
  )
  const files = ends ? fileItemsForRun(state.fileSyncs, runId) : []
  const run = state.runs.find((r) => r.id === runId)
  const outcome = ends && run?.outcome
  const failure = outcome !== 'succeeded' && outcome
  const error = run?.error
  // The server's words for a restart are those of a program, so the page says it as Logs does.
  const why = error?.code === 'server_restarted' ? whyStopped(error) : { words: undefined, more: error?.message }
  return (
    <>
      {messages
        .filter((m) => m.role === 'user')
        .map((message) => {
          const { text, names } = splitAttachments(message.text)
          return (
            <div className="pv-content-user" key={message.id} data-message={message.id}>
              <div className="pv-content-user-label">You</div>
              <div className="pv-content-bubble">
                {text && <p>{text}</p>}
                {names.length > 0 && (
                  <FileChips
                    files={names.map((name) => ({
                      name,
                      src: isPicture(name) ? pictureUrl(state.spaceId, state.threadId, name) : undefined,
                    }))}
                  />
                )}
              </div>
            </div>
          )
        })}
      {messages
        .filter((m) => m.role === 'outside')
        .map((message) => (
          <OutsideMessage key={message.id} message={message} />
        ))}
      {messages
        .filter((m) => m.role === 'teammate')
        .map((message) => (
          <TeammateMessage key={message.id} message={message} team={team} outside={outside} />
        ))}
      {(steps.length > 0 || files.length > 0 || delegations.length > 0 || workflowRuns.length > 0 || failure) && (
        <div className="pv-content-agent-message">
          <Avatar agent={agent} size={28} />
          <div className="pv-content-agent-copy">
            <div className="pv-content-byline">
              {agent.name}
              {run && team.openLog && (
                <Button className="pv-turn-log" title="Show this turn in Logs" onClick={() => team.openLog?.(run.id)}>
                  Log<span> of this turn</span>
                </Button>
              )}
            </div>
            {steps.map((step) =>
              Array.isArray(step) ? (
                <ToolCalls
                  key={step[0].tool_call_id}
                  tools={step}
                  live={live}
                  imageSrc={(name) => toolImageUrl(state.spaceId, state.threadId, name)}
                />
              ) : (
                <MessageText key={step.id} message={step} outside={outside} />
              ),
            )}
            <DelegationCards delegations={delegations} team={team} />
            <WorkflowCards runs={workflowRuns} team={team} spaceId={state.spaceId} />
            <FileRows files={files} />
            {failure && (
              <span className="pv-run-outcome" data-outcome={failure}>
                {stateOf({ outcome: failure }).word}
              </span>
            )}
            {failure && why.words && <p className="pv-run-why">{why.words}</p>}
            {failure && why.more && <p className="pv-run-why">{why.more}</p>}
          </div>
        </div>
      )}
    </>
  )
}

/** What a person outside Polvo wrote, through an extension. It names the service and the sender,
 *  sits on the agent's side, and is shown as plain text: it is not the owner's, and not trusted. */
function OutsideMessage({ message }: { message: MessageRecord }) {
  const source = message.source
  return (
    <div className="pv-content-agent-message pv-outside" data-message={message.id}>
      <PuzzlePieceIcon size={24} />
      <div className="pv-content-agent-copy">
        <div className="pv-content-byline">
          <b>{source?.service ?? 'Outside'}</b> {source && <span>· {source.sender}</span>}
        </div>
        <div className="pv-content-bubble">
          <p>{message.text}</p>
        </div>
      </div>
    </div>
  )
}

/** Messages and tool calls by time. Calls with nothing said between them are one list. */
function stepsOf(messages: MessageRecord[], tools: ToolRecord[]): (MessageRecord | ToolRecord[])[] {
  const steps: (MessageRecord | ToolRecord[])[] = []
  let next = 0
  const addTools = (before?: string) => {
    const from = next
    while (next < tools.length && (!before || tools[next].started_at < before)) next++
    if (next > from) steps.push(tools.slice(from, next))
  }
  for (const message of messages) {
    if (!message.text) continue
    addTools(message.created_at)
    steps.push(message)
  }
  addTools()
  return steps
}
