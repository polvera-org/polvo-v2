import { useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { approveWorkflow, PolvoApiError, reviewWorkflow, type ExtensionInfo, type WorkflowReview as Review } from '../../api'
import { Avatar } from '../../shared/Avatar'
import { Code } from '../../shared/Code'
import type { Agent } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { fadeIn } from '../../ui/enter'
import type { Rules } from './useEventRules'

/** What starts a workflow when Polvo itself raises the event. `by` begins a sentence about it. */
export type Automation = { kind: 'schedule' | 'task'; by: string }

/** What the owner reads of a workflow before it is turned on: the file as it is now, and what it can reach. */
export function useWorkflowReview(spaceId: string, extensionId: string, event: string, workflow: string, agentId: string) {
  const [review, setReview] = useState<Review>()
  const [error, setError] = useState<{ refused: boolean; text: string }>()
  const last = useRef(0)
  const load = useCallback(async () => {
    const mine = ++last.current
    setReview(undefined)
    setError(undefined)
    try {
      const next = await reviewWorkflow(spaceId, extensionId, event, workflow, agentId)
      if (mine === last.current) setReview(next)
    } catch (err) {
      if (mine === last.current) {
        // Polvo read the workflow and refuses it, or there was no answer about it at all.
        const refused = err instanceof PolvoApiError && err.mapped.status === 400
        setError({ refused, text: err instanceof Error ? err.message : 'Polvo did not answer.' })
      }
    }
  }, [spaceId, extensionId, event, workflow, agentId])
  useEffect(() => {
    void load()
    return () => void last.current++
  }, [load])
  return { review, error, load }
}

/**
 * What the owner reads before a workflow is turned on or approved again: what its agents can reach, and its
 * file. What is approved is exactly the text that is shown.
 */
export function WorkflowReview({
  spaceId,
  extensionId,
  extensions,
  event,
  automation,
  workflow,
  agentId,
  agents,
  events,
  approve,
  done,
  cancel,
}: {
  spaceId: string
  extensionId: string
  extensions: ExtensionInfo[]
  event: string
  automation: Automation | undefined
  workflow: string
  agentId: string
  agents: Agent[]
  events: Rules
  /** What the button that approves does. What it is for stands in words above it, where a long text wraps. */
  approve: string
  done: () => void
  cancel: () => void
}) {
  const { review, error, load } = useWorkflowReview(spaceId, extensionId, event, workflow, agentId)
  /** The text is not the one that the owner began to read. */
  const [changed, setChanged] = useState(false)
  const [failure, setFailure] = useState<string>()

  const root = useRef<HTMLDivElement>(null)
  // A reload takes away the button that asked for it: the focus then goes to what came.
  const text = useRef<HTMLElement>(null)
  const retry = useRef<HTMLButtonElement>(null)
  const reloading = useRef(false)
  useEffect(() => {
    if (!reloading.current || (!review && !error)) return
    reloading.current = false
    if (document.activeElement !== document.body) return
    const next = text.current ?? retry.current
    next?.focus({ preventScroll: true })
    next?.scrollIntoView({ block: review ? 'start' : 'nearest' })
  }, [review, error])
  const reload = () => {
    reloading.current = true
    return load()
  }

  async function send(sha256: string) {
    setFailure(undefined)
    setChanged(false)
    const failed = await events.change(() =>
      approveWorkflow(spaceId, extensionId, event, workflow, { agent_id: agentId, sha256 }),
    )
    if (!failed) {
      // The review is taller than the screen: without it the page would stand far below its event.
      const card = root.current?.closest('.event')
      flushSync(done)
      card?.scrollIntoView({ block: 'nearest' })
      return
    }
    if (failed instanceof PolvoApiError && failed.mapped.code === 'workflow_changed') {
      setChanged(true)
      await reload()
    } else setFailure(failed.message)
  }

  return (
    <div className="stack event-review" ref={root}>
      {error && (
        <p className="event-failure" role="alert">
          <b>
            {error.refused ? `${workflow} cannot be turned on:` : `The review of ${workflow} could not be loaded.`}
          </b>{' '}
          {error.text}
        </p>
      )}
      {!review && !error && (
        <div className="bones stack" aria-hidden>
          <Bone width="70%" at={0.1} />
          <Bone width="45%" at={0.2} />
          <Bone width="100%" height={120} at={0.3} />
        </div>
      )}
      {review && (
        <div className="stack" ref={fadeIn}>
          <Reach
            review={review}
            agents={agents}
            extensions={extensions}
            outside={!automation}
          />
          <div className="event-note">
            <strong className="event-text" ref={text} tabIndex={-1}>
              What it does
            </strong>
            {changed && (
              <p className="event-failure" role="alert">
                The file changed while you read it, so nothing was approved. This is the new text.
              </p>
            )}
            <pre className="event-file" role="region" aria-label={`workflows/${workflow}.yaml`}>
              <Code text={review.text} language="yaml" hang />
            </pre>
            <small>
              You approve exactly this text. If a person or an agent changes it, or an agent makes one of its agents
              anew, it no longer starts until you approve it again.
            </small>
          </div>
        </div>
      )}
      {review && (
        <p>
          {automation ? <b>{automation.by}</b> : <>The event <code>{event}</code></>} will start <b>{workflow}</b> in a chat with{' '}
          <b>{agents.find(({ id }) => id === agentId)?.name ?? agentId}</b>.
        </p>
      )}
      {failure && (
        <p className="event-failure" role="alert">
          {failure}
        </p>
      )}
      <div className="event-buttons">
        {error ? (
          <Button ref={retry} variant="primary" onClick={() => void reload()}>
            Try again
          </Button>
        ) : (
          <Button variant="primary" disabled={!review || events.busy} onClick={() => review && void send(review.sha256)}>
            {approve} for this {!automation ? 'event' : automation.kind === 'task' ? 'automation' : 'schedule'}
          </Button>
        )}
        <Button variant="quiet" onClick={cancel}>
          Cancel
        </Button>
      </div>
    </div>
  )
}

const list = new Intl.ListFormat('en', { type: 'conjunction' })

/** What an agent can do for whoever starts a workflow in its chat. */
export function ReachList({ review, agents, extensions }: { review: Review; agents: Agent[]; extensions: ExtensionInfo[] }) {
  const { network, git_host } = review
  const connected = review.extensions.map((id) => extensions.find((e) => e.id === id)?.title ?? id)
  const shared = [
    'its own files, and the wiki, the tasks and the workflows of this space',
    'the home folder that all agents of this space share, with every tool and login that one of them left there',
    'the login of the model account that it runs on',
    ...(network ? ['the internet'] : []),
    ...(git_host ? [`your Git account at ${git_host}`] : []),
    ...(connected.length ? [`the actions of ${list.format(connected)}`] : []),
  ]
  return (
    <>
      <ul className="event-reach">
        {review.agents.map((reach) => {
          const agent = agents.find(({ id }) => id === reach.id)
          return (
            <li key={reach.id}>
              {agent && <Avatar agent={agent} size={24} />}
              <span className="pref-copy">
                <strong>{reach.name}</strong>
                {reach.projects.length > 0 && <small>Projects: {reach.projects.join(', ')}</small>}
                {reach.credentials.length > 0 && <small>Credentials: {reach.credentials.join(', ')}</small>}
                {!reach.projects.length && !reach.credentials.length && <small>No projects and no credentials</small>}
                {reach.skills.length > 0 && <small>Skills: {reach.skills.join(', ')}</small>}
              </span>
            </li>
          )
        })}
      </ul>
      <div className="event-note">
        <p>{review.agents.length > 1 ? 'Each of them also has:' : 'It also has:'}</p>
        <ul className="event-shared">
          {shared.map((what) => (
            <li key={what}>{what}</li>
          ))}
        </ul>
      </div>
    </>
  )
}

function Reach({
  review,
  agents,
  extensions,
  outside,
}: {
  review: Review
  agents: Agent[]
  extensions: ExtensionInfo[]
  /** The event is a message that a service sends. */
  outside: boolean
}) {
  return (
    <div className="stack">
      <div className="event-note">
        <strong>What {outside ? 'a message from outside' : 'it'} can reach</strong>
        <p>
          {outside
            ? 'The person who writes it can talk an agent into anything the agent is able to do.'
            : 'It starts while nobody watches, and what an agent reads can talk it into anything it is able to do.'}{' '}
          So turn this on only if you are fine with that for all of this:
        </p>
      </div>
      <ReachList review={review} agents={agents} extensions={extensions} />
    </div>
  )
}
