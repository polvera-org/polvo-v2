import { useState } from 'react'
import { allowSender, type EventRules, type EventSender, type ExtensionInfo, type ExtensionSetup, type ExtensionSetupTry } from '../../../api'
import type { Agent, Open } from '../../../shared/model'
import { Button } from '../../../ui/Button'
import { fadeIn } from '../../../ui/enter'
import { refusedBefore } from '../drafts'
import { useRowsInPlace } from '../useRowsInPlace'
import { When } from '../When'
import type { Rules } from '../useEventRules'
import { Bar, Copy, Frame, Live, Notice, Part, useTabTitle, Waiting, Words, type Way } from './pieces'
import { lastAnswers, onFor, refusals, refusedFor, signingSecret, tryStates } from './steps'
import { useAnswers } from './useAnswers'

/** How many people the page shows who wrote and are not allowed. The page of the extension has them all. */
const FEW = 5

/** The last stage: the owner writes to the agent from the other service, and sees here that it arrives. */
export function TryIt({
  spaceId,
  extension,
  setup,
  agents,
  open,
  way,
  events,
  rules,
  again,
  finish,
}: {
  spaceId: string
  extension: ExtensionInfo
  setup: ExtensionSetup
  agents: Agent[]
  open: Open
  way: Way
  events: Rules
  rules: EventRules
  /** Goes back to the field of a credential, to give it again. */
  again: (key: string) => void
  finish: () => void
}) {
  const { id, title } = extension
  const agentIdOf = (step: ExtensionSetupTry) => onFor(rules, step.event, setup.answer?.workflow)?.agent_id
  const agentOf = (step: ExtensionSetupTry) => {
    const agentId = agentIdOf(step)
    return agents.find((agent) => agent.id === agentId)?.name ?? agentId ?? 'The agent'
  }
  const found = useAnswers(
    spaceId,
    setup.try.flatMap((step) => agentIdOf(step) ?? []),
    extension.webhook_checked_at,
  )
  const answers = lastAnswers(found ?? [], extension.webhook_checked_at, setup.answer?.workflow)
  const states = tryStates(setup.try, rules, answers)
  const allDone = !states.includes('now')
  const answered = setup.try.some((step, at) => step.until === 'answered' && states[at] === 'done')
  const now = states.indexOf('now')
  const answer = answers.get(setup.try[now]?.event)
  const run = answer?.run
  // Which step is open is known only when the answers loaded.
  const before = found && refusedBefore(spaceId, id, setup.try[now]?.title, refusals(rules))
  const strangers = allDone ? [] : refusedFor(setup.try[now], rules, answer, before)
  const asking = strangers.length > 0
  const news = asking
    ? 'Message arrived'
    : allDone
      ? `${title} works`
      : run?.state === 'failed'
        ? 'The answer failed'
        : undefined
  useTabTitle(news)
  const said = [
    ...setup.try.flatMap((step, at) => (states[at] === 'done' ? [`${step.title}: done.`] : [])),
    asking
      ? 'A message arrived. Is this you?'
      : allDone
        ? `${title} works.`
        : run?.state === 'running'
          ? `${agentOf(setup.try[now])} is writing the answer.`
          : run?.state === 'failed'
            ? 'The answer failed.'
            : `Next: ${setup.try[now].title}.`,
  ].join(' ')
  const unchecked = setup.connect.some((part) => part.address_check) && !extension.webhook_checked_at
  const allowed = rules.senders.filter((sender) => sender.allowed)
  const token = extension.credentials.find((field) => field.key !== signingSecret(extension)?.key)

  return (
    <Frame
      way={way}
      said={said}
      title={allDone ? `${title} works` : `Try it in ${title}`}
      lead={allDone ? 'Your messages arrive, and the answers go back.' : 'Write a message there, and watch it arrive here.'}
    >
      {unchecked && (
        <Notice
          action={
            <Button variant="quiet" onClick={() => way.choose('connect')}>
              Back to the check
            </Button>
          }
        >
          <b>{title} has not checked the address yet.</b> Until it has, no message may arrive.
        </Notice>
      )}
      {rules.waiting_error && (
        <Notice>
          <b>A message is waiting. Polvo tries it again every minute.</b> {rules.waiting_error}
        </Notice>
      )}
      {rules.paused_until && (
        <Notice>
          <b>
            Events are paused until <When at={rules.paused_until} />.
          </b>{' '}
          Too many started work within an hour.
        </Notice>
      )}
      <ol className="setup-parts">
        {setup.try.map((step, at) => {
          const answer = answers.get(step.event)
          const chat = step.until === 'answered' && answer
          const openChat = chat && (
            <Button variant="link" onClick={() => open({ kind: 'chat', id: chat.agentId, thread: chat.threadId })}>
              Open the chat
            </Button>
          )
          const late = step.help && (
            <>
              <b>{step.help.title ?? 'Nothing yet. Check these, in this order:'}</b>
              <Words text={step.help.text} />
              <p className="setup-dim">Polvo keeps waiting.</p>
            </>
          )
          const words = (
            <>
              <p>
                <Words text={step.text} />
              </p>
              {step.copy.map((text) => (
                <Copy key={text} text={text} label={`Copy “${text}”`} />
              ))}
            </>
          )
          return (
            <Part
              key={step.title}
              n={at + 1}
              state={states[at]}
              title={step.title}
              aside={
                states[at] === 'done' &&
                (openChat || (
                  <small className="setup-who">
                    {allowed.length === 1 ? <bdi>{allowed[0].id}</bdi> : `${allowed.length} people are on the list`}
                  </small>
                ))
              }
            >
              {at === now && asking && (
                <People
                  spaceId={spaceId}
                  extension={extension}
                  events={events}
                  strangers={strangers}
                  agent={agentOf(step)}
                />
              )}
              {step.until === 'sender_allowed' ? (
                !asking && (
                  <>
                    {words}
                    <Waiting words="Waiting for your message…" late={late} />
                  </>
                )
              ) : answer?.run.state === 'running' ? (
                <>
                  <Live>{agentOf(step)} got your message and is writing the answer…</Live>
                  <div>{openChat}</div>
                </>
              ) : (
                <>
                  {answer && (
                    <div className="setup-late" ref={fadeIn} role="alert">
                      <b>{answer.run.state === 'cancelled' ? 'The answer was stopped.' : 'The answer did not get there.'}</b>
                      {answer.run.state === 'failed' && rules.last_error && <p>{rules.last_error}</p>}
                      <p>Put it right, then write once more.</p>
                      <div className="event-buttons">
                        {token && (
                          <Button variant="quiet" onClick={() => again(token.key)}>
                            Give the {token.label} again
                          </Button>
                        )}
                        <Button
                          variant="quiet"
                          onClick={() => open({ kind: 'chat', id: answer.agentId, thread: answer.threadId })}
                        >
                          Open the chat
                        </Button>
                      </div>
                    </div>
                  )}
                  {words}
                  <Waiting key={answer?.run.id} words="Waiting for your message…" late={late} />
                </>
              )}
            </Part>
          )
        })}
      </ol>
      {allDone && !rules.open_to_everyone && (
        <section className="setup-card" ref={fadeIn}>
          <h3>Let others in</h3>
          <p>
            They write once. You then find them on the page of {title}, under <b>Refused lately</b>, and press{' '}
            <b>Allow</b>.
          </p>
        </section>
      )}
      <Bar close={allDone ? undefined : way.close}>
        {allDone ? (
          <Button variant="primary" onClick={finish}>
            Done
          </Button>
        ) : (
          answered && (
            <Button variant="quiet" onClick={finish}>
              Skip the rest
            </Button>
          )
        )}
      </Bar>
    </Frame>
  )
}

/** Who wrote and is not allowed yet. The owner says which one they are. */
function People({
  spaceId,
  extension: { id, title },
  events: { busy, change },
  strangers,
  agent,
}: {
  spaceId: string
  extension: ExtensionInfo
  events: Rules
  strangers: EventSender[]
  agent: string
}) {
  const { shown, list, hits } = useRowsInPlace(strangers, busy)
  const [failure, setFailure] = useState<string>()
  const one = strangers.length === 1
  return (
    <div className="setup-came" ref={fadeIn}>
      <b>{one ? 'Someone wrote. Is this you?' : 'These people wrote. Which one is you?'}</b>
      <ul {...list} aria-label="Who wrote">
        {shown.slice(0, FEW).map((sender) => (
          <li key={sender.id}>
            <span>
              <q className="event-preview">{sender.refused!.preview}</q>
              <small>
                ID <bdi>{sender.id}</bdi> · <When at={sender.refused!.at} />
              </small>
            </span>
            <Button
              variant="primary"
              aria-label={`Yes, allow me: ${sender.id}`}
              disabled={busy}
              onClick={async (event) => {
                if (!hits(sender.id, event)) return setFailure('The list just moved. Press it again.')
                setFailure(undefined)
                const failed = await change(() => allowSender(spaceId, id, sender.id))
                setFailure(failed?.message)
              }}
            >
              Yes, allow me
            </Button>
          </li>
        ))}
      </ul>
      {failure && (
        <p className="field-error" role="alert">
          {failure}
        </p>
      )}
      <p>
        From then on, this person can start work with {agent} from {title}. Not you? Just wait for your own message.
      </p>
    </div>
  )
}
