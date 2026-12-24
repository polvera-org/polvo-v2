import { useCallback, useEffect, useRef, useState } from 'react'
import { approveWorkflow, PolvoApiError, reviewWorkflow, type WorkflowReview as Review } from '../../api'
import { Avatar } from '../../shared/Avatar'
import { Code } from '../../shared/Code'
import type { Agent } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { fadeIn } from '../../ui/enter'
import type { Rules } from './useEventRules'

/**
 * What the owner reads before a workflow is turned on or approved again: what its agents can reach, and its
 * file. What is approved is exactly the text that is shown.
 */
export function WorkflowReview({
  spaceId,
  extensionId,
  event,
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
  event: string
  workflow: string
  agentId: string
  agents: Agent[]
  events: Rules
  /** The button that approves. */
  approve: string
  done: () => void
  cancel: () => void
}) {
  const [review, setReview] = useState<Review>()
  const [error, setError] = useState<string>()
  const [failure, setFailure] = useState<string>()
  const last = useRef(0)
  const load = useCallback(async () => {
    const mine = ++last.current
    setReview(undefined)
    setError(undefined)
    try {
      const next = await reviewWorkflow(spaceId, extensionId, event, workflow, agentId)
      if (mine === last.current) setReview(next)
    } catch (err) {
      if (mine === last.current) setError(err instanceof Error ? err.message : 'Polvo did not answer.')
    }
  }, [spaceId, extensionId, event, workflow, agentId])
  useEffect(() => {
    void load()
    return () => void last.current++
  }, [load])

  async function send(sha256: string) {
    setFailure(undefined)
    const failed = await events.change(() =>
      approveWorkflow(spaceId, extensionId, event, workflow, { agent_id: agentId, sha256 }),
    )
    if (!failed) return done()
    if (failed instanceof PolvoApiError && failed.mapped.code === 'workflow_changed') {
      setFailure('The file changed while you read it, so nothing was approved. This is the new text.')
      await load()
    } else setFailure(failed.message)
  }

  return (
    <div className="stack event-review">
      {error && (
        <p className="event-failure" role="alert">
          <b>{workflow} cannot be turned on.</b> {error}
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
          <Reach review={review} agents={agents} />
          <div className="event-note">
            <strong>What it does</strong>
            <pre className="event-file" tabIndex={0} role="region" aria-label={`workflows/${workflow}.yaml`}>
              <Code text={review.text} language="yaml" />
            </pre>
            <small>
              You approve exactly this text. If a person or an agent changes the file, the event no longer starts it
              until you approve it again.
            </small>
          </div>
        </div>
      )}
      {failure && (
        <p className="event-failure" role="alert">
          {failure}
        </p>
      )}
      <div className="event-buttons">
        {error ? (
          <Button variant="primary" onClick={() => void load()}>
            Try again
          </Button>
        ) : (
          <Button variant="primary" disabled={!review || events.busy} onClick={() => review && void send(review.sha256)}>
            {approve}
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

function Reach({ review, agents }: { review: Review; agents: Agent[] }) {
  const { network, git_host, extensions } = review
  const shared = [
    'the wiki, the tasks and the workflows of this space',
    ...(network ? ['the internet'] : []),
    ...(git_host ? [`your Git account at ${git_host}`] : []),
    ...(extensions.length ? [`the actions of ${list.format(extensions)}`] : []),
  ]
  return (
    <div className="stack">
      <div className="event-note">
        <strong>What a message from outside can reach</strong>
        <p>
          The person who writes it can talk an agent into anything the agent is able to do. So turn this on only if
          you are fine with that for all of this:
        </p>
      </div>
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
      <p>
        {review.agents.length > 1 ? 'Each of them' : 'It'} also has its own files, {list.format(shared)}.
      </p>
    </div>
  )
}
