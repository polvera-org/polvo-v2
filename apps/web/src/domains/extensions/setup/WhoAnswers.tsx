import { useContext, useEffect, useRef, useState } from 'react'
import { approveWorkflow, PolvoApiError, type EventRules, type ExtensionInfo, type ExtensionSetup } from '../../../api'
import { Avatar } from '../../../shared/Avatar'
import { Code } from '../../../shared/Code'
import type { Agent, Doc } from '../../../shared/model'
import { Bone } from '../../../ui/Bone'
import { Button } from '../../../ui/Button'
import { fadeIn } from '../../../ui/enter'
import { SearchSelect } from '../../../ui/SearchSelect'
import { ModelContext } from '../../credentials/Models'
import { createSpaceDoc } from '../../files/spaceFiles'
import type { Rules } from '../useEventRules'
import { ReachList, useWorkflowReview } from '../WorkflowReview'
import { Bar, Failed, Fold, Frame, Notice, type Way } from './pieces'
import { onFor } from './steps'

const list = new Intl.ListFormat('en', { type: 'conjunction' })

/**
 * The second stage: the owner picks the agent, and approves exactly what it runs. Only a setup with something to try
 * is about a person who writes and gets an answer. For any other, such as a finished check, it speaks of events.
 */
export function WhoAnswers({
  spaceId,
  extension,
  answer,
  extensions,
  agents,
  files,
  way,
  events,
  rules,
  done,
}: {
  spaceId: string
  extension: ExtensionInfo
  answer: NonNullable<ExtensionSetup['answer']>
  extensions: ExtensionInfo[]
  agents: Agent[]
  files: Doc[]
  way: Way
  events: Rules
  rules: EventRules
  done: () => void
}) {
  const { title } = extension
  const { defaultModel, noModel, connect } = useContext(ModelContext)
  const talks = way.stages.includes('try')
  const canAnswer = (agent: Agent) => !noModel && !!(agent.useDefault ? defaultModel.model : agent.model)
  const nobody = !rules.open_to_everyone && !rules.senders.some((sender) => sender.allowed)
  const on = answer.events.map((event) => onFor(rules, event, answer.workflow))
  const current = on.find(Boolean)?.agent_id
  const [picked, setPicked] = useState<string>()
  const agent = agents.find(({ id }) => id === (picked ?? current)) ?? agents.find(canAnswer) ?? agents[0]
  const approved = on.every((one) => one?.agent_id === agent.id)
  const others = [
    ...new Set(
      rules.subscriptions
        .filter((one) => one.workflow !== answer.workflow && answer.events.includes(one.event))
        .map((one) => one.workflow),
    ),
  ]

  const path = `workflows/${answer.workflow}.yaml`
  // The review reads the file of the space, so the file comes first. Being there turns nothing on.
  const [added, setAdded] = useState(() => files.some((file) => file.path === path))
  const { review, error, load } = useWorkflowReview(spaceId, extension.id, answer.events[0], answer.workflow, agent.id)
  const loadAgain = useRef(load)
  loadAgain.current = load
  const addFile = async () => {
    // One that is there already is never overwritten: the server refuses it, and the review shows that one.
    await createSpaceDoc(spaceId, path, answer.content).catch(() => {})
    setAdded(true)
    await loadAgain.current()
  }
  const add = useRef(addFile)
  add.current = addFile
  useEffect(() => {
    if (!added) void add.current()
  }, [added])

  const own = !!review && review.text !== answer.content
  const [changed, setChanged] = useState(false)
  const [failure, setFailure] = useState<string>()
  async function approve() {
    if (approved) return done()
    if (!review) return
    setFailure(undefined)
    setChanged(false)
    const failed = await events.change(async () => {
      let next: EventRules | undefined
      for (const event of answer.events)
        next = await approveWorkflow(spaceId, extension.id, event, answer.workflow, {
          agent_id: agent.id,
          sha256: review.sha256,
        })
      return next!
    })
    if (!failed) return done()
    if (failed instanceof PolvoApiError && failed.mapped.code === 'workflow_changed') {
      setChanged(true)
      await load()
    } else setFailure(failed.message)
  }

  const what = list.format(
    answer.events.map((name) => `“${extension.events.find((event) => event.name === name)?.description.replace(/\.$/, '') ?? name}”`),
  )
  const file = review && (
    <pre className="event-file" role="region" aria-label={path}>
      <Code text={review.text} language="yaml" hang />
    </pre>
  )
  return (
    <Frame
      way={way}
      title={talks ? `Who answers in ${title}?` : `Which agent works for ${title}?`}
      lead={talks ? 'One agent reads each message and writes the answer.' : `One agent works on what happens in ${title}.`}
    >
      <section>
        <h3>Agent</h3>
        <SearchSelect
          label="Choose an agent"
          value={agent.id}
          options={agents.map((one) => ({
            value: one.id,
            label: one.name,
            icon: <Avatar agent={one} size={22} />,
            disabled: !canAnswer(one),
            hint: canAnswer(one) ? undefined : 'It has no model yet',
          }))}
          change={(id) => {
            setPicked(id)
            setChanged(false)
          }}
        />
        {!canAnswer(agent) && (
          <Notice
            action={
              <Button variant="quiet" onClick={connect}>
                Connect a model
              </Button>
            }
          >
            <b>{agent.name} has no model yet, so it cannot work.</b> Connect one, then come back here.
          </Notice>
        )}
      </section>
      {others.length > 0 && (
        <Notice>
          <b>
            {list.format(others)} already {others.length > 1 ? 'start' : 'starts'} for {talks ? 'messages' : 'events'} from{' '}
            {title}.
          </b>{' '}
          With this one, {others.length > 1 ? 'all of them' : 'both'} run. You can turn one off on the page of {title}.
        </Notice>
      )}
      <section>
        <h3>What {talks ? 'a message' : 'an event'} from {title} can reach</h3>
        <p>
          {talks ? 'The person who writes it' : 'Whoever wrote what the agent reads'} can talk the agent into anything that it
          is able to do. So turn this on only if you are fine with that for all of this:
        </p>
        {error && added && (
          <Failed retry={() => void addFile()}>
            <b>
              {error.refused ? `${answer.workflow} cannot be turned on:` : 'This could not be loaded.'}
            </b>{' '}
            {error.text}
          </Failed>
        )}
        {!review && !(error && added) && (
          <div className="bones stack setup-card" aria-hidden>
            <Bone width="45%" at={0.1} />
            <Bone width="80%" at={0.2} />
            <Bone width="65%" at={0.3} />
          </div>
        )}
        {review && (
          <div className="setup-card" ref={fadeIn}>
            <ReachList review={review} agents={agents} extensions={extensions} />
          </div>
        )}
        <p>Too much? Choose an agent with fewer projects and credentials.</p>
      </section>
      <section>
        <h3>What happens with {talks ? 'a message' : 'an event'}</h3>
        <ol className="setup-does">
          {talks ? (
            <>
              <li>Polvo ignores it unless you allowed the person. You do that in the next step.</li>
              <li>{agent.name} reads it and writes an answer.</li>
              <li>Polvo sends the answer to where the message came from.</li>
            </>
          ) : (
            <>
              <li>
                {nobody ? (
                  <>
                    <b>At first, nothing starts:</b> you have not allowed anyone yet. The next page, of {title}, shows
                    who sent an event, with an Allow button.
                  </>
                ) : (
                  'Polvo ignores it unless you allowed the account that set it off.'
                )}
              </li>
              <li>{agent.name} does what the file below says.</li>
            </>
          )}
        </ol>
        {changed && (
          <p className="field-error" role="alert">
            The file changed, so nothing was approved. Read it again.
          </p>
        )}
        {own ? (
          <>
            <p>
              <b>This space has a file of its own for this.</b> It is not the one that comes with {title}, so read it:
            </p>
            {file}
          </>
        ) : (
          file && <Fold title="Read the exact file that you approve" open={changed}>{file}</Fold>
        )}
        <p>
          You approve exactly this file, for {what}. If anyone changes it, it stops until you approve it again.
        </p>
      </section>
      <Bar close={way.close} error={failure}>
        <Button variant="primary" disabled={!canAnswer(agent) || (!review && !approved) || events.busy} onClick={() => void approve()}>
          {approved ? 'Continue' : `Let ${agent.name} ${talks ? 'answer' : 'do this'}`}
        </Button>
      </Bar>
    </Frame>
  )
}
