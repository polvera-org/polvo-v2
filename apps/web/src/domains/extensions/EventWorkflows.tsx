import { useRef, useState, type ComponentProps, type ReactNode } from 'react'
import { PlusIcon } from '@phosphor-icons/react'
import { turnWorkflowOff, type EventSubscription, type ExtensionInfo } from '../../api'
import type { Agent, Doc } from '../../shared/model'
import { Button } from '../../ui/Button'
import { SearchSelect } from '../../ui/SearchSelect'
import { eventDraftOf, keepEventDraft, type EventDraft } from './drafts'
import type { Rules } from './useEventRules'
import { WorkflowReview, type Automation } from './WorkflowReview'

type Picks = Omit<NonNullable<EventDraft['turnOn']>, 'event'>
type Card = ComponentProps<typeof EventWorkflows>

/** The cards of the events of an extension. A workflow is being turned on in one of them at a time. */
export function useEventCards({
  files,
  ...shared
}: Pick<Card, 'spaceId' | 'extensionId' | 'extensions' | 'agents' | 'events'> & { files: Doc[] }) {
  const { spaceId, extensionId, events } = shared
  const [turnOn, setTurnOn] = useState(() => eventDraftOf(spaceId, extensionId).turnOn)
  const workflows = files.flatMap(({ path }) => /^workflows\/([\w-]+)\.yaml$/.exec(path)?.[1] ?? [])
  const card = (event: Card['event'], parts?: Partial<Card>) => (
    <EventWorkflows
      key={event.name}
      {...shared}
      event={event}
      on={events.rules?.subscriptions.filter((on) => on.event === event.name)}
      workflows={workflows}
      draft={turnOn?.event === event.name ? turnOn : undefined}
      setDraft={(draft) => {
        const next = draft && { event: event.name, ...draft }
        setTurnOn(next)
        keepEventDraft(spaceId, extensionId, { turnOn: next })
      }}
      {...parts}
    />
  )
  return { card, workflows }
}

export function NoWorkflow() {
  return (
    <p>
      <b>This space has no workflow yet.</b> A workflow says what the agents do, step by step. Ask an agent to write
      one, then turn it on here.
    </p>
  )
}

/** One event with the workflows that are on for it, and the way to turn on another. */
function EventWorkflows({
  spaceId,
  extensionId,
  extensions,
  event,
  automation,
  details,
  menu,
  children,
  on: loaded,
  workflows,
  agents,
  events,
  draft,
  setDraft,
}: {
  spaceId: string
  extensionId: string
  extensions: ExtensionInfo[]
  event: ExtensionInfo['events'][number]
  /** Set when Polvo itself raises the event: its own name then says nothing to the owner. */
  automation?: Automation
  /** What a schedule adds: when it is due, what can be done with it, and what stands under that. */
  details?: ReactNode
  menu?: ReactNode
  children?: ReactNode
  /** Undefined while nobody knows. */
  on: EventSubscription[] | undefined
  workflows: string[]
  agents: Agent[]
  events: Rules
  /** The workflow that the owner is about to turn on. */
  draft: Picks | undefined
  setDraft: (draft: Picks | undefined) => void
}) {
  const opener = useRef<HTMLButtonElement>(null)
  const on = loaded ?? []
  const off = !loaded ? [] : workflows.filter((name) => !on.some(({ workflow }) => workflow === name))
  // All workflows of a message run in this order before the next message, so one that cannot start holds the others.
  const stuck = on.findIndex(({ state }) => state !== 'approved')
  // The one that the oldest time of a schedule waits for.
  const missed = automation?.kind === 'schedule' ? on.findIndex(({ event_waits }) => event_waits) : -1
  const picked = draft && off.includes(draft.workflow) ? draft.workflow : ''
  return (
    <div className="event" role="group" aria-label={event.description}>
      <div className="event-head">
        <span className="pref-copy">
          <strong>{event.description}</strong>
          {details}
          {automation ? (
            loaded?.length === 0 && <small>No workflow is on</small>
          ) : (
            <small>
              <code>{event.name}</code>
              {loaded?.length === 0 && ' · starts nothing'}
            </small>
          )}
        </span>
        {off.length > 0 && (
          <Button
            ref={opener}
            variant="quiet"
            aria-expanded={!!draft}
            onClick={() =>
              setDraft(draft ? undefined : { workflow: off.length === 1 ? off[0] : '', agent: agents[0].id })
            }
          >
            <PlusIcon />
            {on.length ? 'Turn on another' : 'Turn on a workflow'}
          </Button>
        )}
        {menu}
      </div>
      {children}
      {on.map((subscription, at) => (
        <Subscription
          key={subscription.workflow}
          spaceId={spaceId}
          extensionId={extensionId}
          extensions={extensions}
          subscription={subscription}
          automation={automation}
          heldBy={stuck < 0 || subscription.state !== 'approved' ? undefined : { workflow: on[stuck].workflow, first: stuck < at }}
          missed={missed === at || (missed >= 0 && subscription.state === 'approved')}
          agents={agents}
          events={events}
        />
      ))}
      {draft && off.length > 0 && (
        <div className="event-panel">
          <div className="event-picks">
            <div className="stack">
              <strong>Workflow</strong>
              <SearchSelect
                label="Choose a workflow"
                value={picked}
                options={off.map((name) => ({ value: name, label: name }))}
                change={(workflow) => setDraft({ ...draft, workflow })}
              />
              <small>What starts.</small>
            </div>
            <div className="stack">
              <strong>Agent</strong>
              <SearchSelect
                label="Choose an agent"
                value={draft.agent}
                options={agents.map(({ id, name }) => ({ value: id, label: name }))}
                change={(agent) => setDraft({ ...draft, agent })}
              />
              <small>Whose chat it starts in.</small>
            </div>
          </div>
          {picked ? (
            <WorkflowReview
              key={`${picked}/${draft.agent}`}
              spaceId={spaceId}
              extensionId={extensionId}
              extensions={extensions}
              event={event.name}
              automation={automation}
              workflow={picked}
              agentId={draft.agent}
              agents={agents}
              events={events}
              approve="Turn on"
              done={() => setDraft(undefined)}
              cancel={() => {
                setDraft(undefined)
                opener.current?.focus()
              }}
            />
          ) : (
            <p>Choose a workflow to see what it does and what it can reach. Nothing is on before you say so.</p>
          )}
        </div>
      )}
    </div>
  )
}

/** A workflow that is on. One that cannot start says why. */
function Subscription({
  spaceId,
  extensionId,
  extensions,
  subscription: { event, workflow, agent_id, state, error },
  automation,
  heldBy,
  missed,
  agents,
  events,
}: {
  spaceId: string
  extensionId: string
  extensions: ExtensionInfo[]
  subscription: EventSubscription
  automation: Automation | undefined
  /** The workflow that cannot start and that this one waits for. `first`: it comes before this one. */
  heldBy: { workflow: string; first: boolean } | undefined
  /** A time of the schedule passed, and waits for this workflow or for the one that holds it. */
  missed: boolean
  agents: Agent[]
  events: Rules
}) {
  const [reviewing, setReviewing] = useState(false)
  const [failure, setFailure] = useState<string>()
  const opener = useRef<HTMLButtonElement>(null)
  const agent = agents.find(({ id }) => id === agent_id)?.name ?? agent_id
  const stuck = state !== 'approved'
  const waiting = heldBy && (heldBy.first || missed)
  return (
    <div className="event-on">
      <div className="event-row">
        <span className="pref-copy">
          <strong>{workflow}</strong>
          <small>in a chat with {agent}</small>
        </span>
        <span className={`extension-state ${stuck || waiting ? 'extension-stuck' : 'connection-ok'}`}>
          {waiting ? 'Waiting' : state === 'approved' ? 'On' : state === 'changed' ? 'Waits for you' : 'Cannot run'}
        </span>
        <Button
          variant="quiet"
          aria-label={`Turn off ${workflow}`}
          disabled={events.busy}
          onClick={async () => {
            setFailure(undefined)
            const failed = await events.change(() => turnWorkflowOff(spaceId, extensionId, event, workflow))
            setFailure(failed?.message)
          }}
        >
          Turn off
        </Button>
      </div>
      {heldBy && (
        <small role="status">
          {heldBy.first ? (
            <>
              Waits for <b>{heldBy.workflow}</b>, which has to run first.
            </>
          ) : automation?.kind === 'schedule' ? (
            <>
              {missed ? 'Waits for' : 'Runs once more, then waits for'} <b>{heldBy.workflow}</b>. Of the times it misses,
              only one runs later.
            </>
          ) : automation ? (
            <>
              Runs once for each task. If the same task is done again, it waits for <b>{heldBy.workflow}</b>.
            </>
          ) : (
            <>
              Runs for one more message of a conversation. The next ones wait for <b>{heldBy.workflow}</b>.
            </>
          )}
        </small>
      )}
      {failure && (
        <p className="event-failure" role="alert">
          {failure}
        </p>
      )}
      {state === 'unusable' && (
        <p className="extension-error" role="status">
          <b>This workflow does not start, because it cannot run:</b> {error}
        </p>
      )}
      {state === 'changed' && (
        <div className="extension-error event-changed" role="status">
          <span>
            <b>This workflow, or one of its agents, changed after you approved it.</b> It does not start until
            you read it again and approve it.
            {missed && ' Approving starts a run for the oldest missed time; later ones may be dropped.'}
          </span>
          <Button ref={opener} variant="primary" aria-expanded={reviewing} onClick={() => setReviewing(!reviewing)}>
            Review
          </Button>
        </div>
      )}
      {state === 'changed' && reviewing && (
        <div className="event-panel">
          <WorkflowReview
            spaceId={spaceId}
            extensionId={extensionId}
            extensions={extensions}
            event={event}
            automation={automation}
            workflow={workflow}
            agentId={agent_id}
            agents={agents}
            events={events}
            approve="Approve"
            done={() => setReviewing(false)}
            cancel={() => {
              setReviewing(false)
              opener.current?.focus()
            }}
          />
        </div>
      )}
    </div>
  )
}
