import { useRef, useState } from 'react'
import type { EventRules, ExtensionInfo } from '../../api'
import type { Agent, Doc } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { CopyButton } from '../../ui/CopyButton'
import { when } from '../overview/words'
import { Allowlist } from './Allowlist'
import { eventDraftOf, keepEventDraft } from './drafts'
import { EventWorkflows } from './EventWorkflows'
import { Schedules, type ScheduleParts } from './Schedules'
import { useEventRules, useSchedules } from './useEventRules'
import './events.css'

const SLACK_GUIDE = 'https://github.com/polvera-org/polvo-v2/blob/main/docs/slack.md#receive-messages'

type Props = {
  spaceId: string
  extension: ExtensionInfo
  extensions: ExtensionInfo[]
  agents: Agent[]
  files: Doc[]
  /** Goes to the field of the secret that events need. */
  addSecret: () => void
}

/** What an extension can receive, which workflows that starts, and who may start them. */
export function ExtensionEvents(props: Props) {
  if (props.extension.state === 'connected') return <ConnectedEvents {...props} />
  return (
    <section className="stack pref-group">
      <h3>Events</h3>
      <p>What can start work here. Once the extension is connected, you choose what each one starts, and for whom.</p>
      <ul className="extension-actions">
        {props.extension.events.map((event) => (
          <li key={event.name}>
            <code>{event.name}</code>
            <span>{event.description}</span>
          </li>
        ))}
      </ul>
    </section>
  )
}

function ConnectedEvents({ spaceId, extension, extensions, agents, files, addSecret }: Props) {
  const events = useEventRules(spaceId, extension.id)
  const { rules, error, load } = events
  const schedules = useSchedules(spaceId, extension.has_schedules)
  const [turnOn, setTurnOn] = useState(() => eventDraftOf(spaceId, extension.id).turnOn)
  const workflows = files.flatMap(({ path }) => /^workflows\/([\w-]+)\.yaml$/.exec(path)?.[1] ?? [])
  // The one secret that a connection can lack is the one that webhooks are signed with.
  const unsigned = extension.credentials.find((field) => field.optional && !field.set)
  // A newer extension can lack an event that a workflow is still on for: it is listed, to turn that off.
  const names = new Set([...extension.events.map(({ name }) => name), ...(schedules.saved ?? []).map((s) => s.event)])
  const gone = !schedules.saved
    ? []
    : [...new Set(rules?.subscriptions.map((on) => on.event))].filter((name) => !names.has(name))
  const all = [
    ...extension.events,
    ...gone.map((name) => ({ name, description: `${extension.title} no longer has this event` })),
  ]
  const card = (event: ExtensionInfo['events'][number], schedule?: ScheduleParts) => (
    <EventWorkflows
      key={event.name}
      spaceId={spaceId}
      extensionId={extension.id}
      extensions={extensions}
      event={event}
      {...schedule}
      on={rules?.subscriptions.filter((on) => on.event === event.name)}
      // Nothing new can be turned on for an event that is gone.
      workflows={names.has(event.name) ? workflows : []}
      agents={agents}
      events={events}
      draft={turnOn?.event === event.name ? turnOn : undefined}
      setDraft={(draft) => {
        const next = draft && { event: event.name, ...draft }
        setTurnOn(next)
        keepEventDraft(spaceId, extension.id, { turnOn: next })
      }}
    />
  )
  const noWorkflow = rules && !workflows.length && (
    <p>
      <b>This space has no workflow yet.</b> A workflow says what the agents do, step by step. Ask an agent to write
      one, then turn it on here.
    </p>
  )
  return (
    <>
      {extension.has_schedules && (
        <>
          <NothingStartsYet />
          <Schedules spaceId={spaceId} extensionId={extension.id} schedules={schedules} rules={events} card={card}>
            {noWorkflow}
          </Schedules>
        </>
      )}
      <section className="stack pref-group">
        <h3 tabIndex={-1}>Events</h3>
        <p>What can happen in {extension.title}. An event starts work here only if you turn a workflow on for it.</p>
        {unsigned && (
          <div className="extension-error event-changed">
            <span>
              <b>No event can arrive yet: “{unsigned.label}” is not saved.</b> Polvo needs it to check that an event
              really comes from {extension.title}. A workflow that you turn on starts nothing until then.
            </span>
            <Button variant="quiet" onClick={addSecret}>
              Add it under Connection
            </Button>
          </div>
        )}
        {rules && <Status rules={rules} />}
        {!rules && error && (
          <div className="extension-failed" role="alert">
            <p>
              <b>The events did not load.</b> {error}
            </p>
            <Button variant="quiet" onClick={() => void load()}>
              Try again
            </Button>
          </div>
        )}
        {!rules && !error && (
          <div className="bones stack" aria-hidden>
            {extension.events.map((event) => (
              <div className="event" key={event.name}>
                <span className="pref-copy">
                  <Bone width={210} at={0.1} />
                  <Bone width={110} at={0.2} />
                </span>
              </div>
            ))}
          </div>
        )}
        {!extension.has_schedules && noWorkflow}
        {rules && all.map((event) => card(event))}
        {rules && extension.takes_webhooks && <WebhookAddress extension={extension} url={rules.webhook_url} />}
      </section>
      {rules && extension.takes_webhooks && <Allowlist spaceId={spaceId} extension={extension} events={events} rules={rules} />}
    </>
  )
}

/** Until Polvo raises its own events. Remove it with the clock that does; nothing else on the page says it. */
function NothingStartsYet() {
  return (
    <p className="extension-error schedule-note" role="note">
      <b>Nothing on this page starts by itself yet.</b> This version of Polvo keeps your schedules and the workflows
      you turn on, but does not run them. A later version will.
    </p>
  )
}

/** The address that the owner gives to the service, or what to set to get one. */
function WebhookAddress({ extension, url }: { extension: ExtensionInfo; url: string | null }) {
  const address = useRef<HTMLElement>(null)
  return (
    <div className="event-note event-address">
      <strong>Webhook address</strong>
      {url ? (
        <>
          <div className="event-url">
            <code ref={address}>{url}</code>
            <CopyButton label="Copy the webhook address" text={() => url} source={() => address.current!} />
          </div>
          {!url.startsWith('https:') && (
            <p>
              <b>This address is not HTTPS. Slack, like most services, takes only HTTPS.</b> Start Polvo with an{' '}
              <code>https://</code> address as <code>--public-url</code> or <code>POLVO_PUBLIC_URL</code>.
            </p>
          )}
          <p>
            Give it to {extension.title}, which sends the events of this space there. Keep it to yourself otherwise:
            anyone who knows it can send requests to Polvo, which refuses those that {extension.title} did not sign.
          </p>
        </>
      ) : (
        <p>
          <b>Polvo has no public address, so {extension.title} cannot reach it.</b> Start Polvo with{' '}
          <code>--public-url</code> and its HTTPS address, such as <code>https://polvo.example.com</code>, or set{' '}
          <code>POLVO_PUBLIC_URL</code>. The webhook address then shows here.
        </p>
      )}
      {extension.id === 'slack' && (
        <p>
          <a className="link" href={SLACK_GUIDE} target="_blank" rel="noopener noreferrer">
            How to receive messages from Slack
          </a>
          , with a workflow to copy.
        </p>
      )}
    </div>
  )
}

/** When the last event came, and what is wrong, if anything. */
function Status({ rules }: { rules: EventRules }) {
  return (
    <>
      {rules.paused_until && (
        <p className="extension-error" role="status">
          <b>
            Events are paused until <When at={rules.paused_until} />.
          </b>{' '}
          Too many started work within an hour. This keeps two bots from answering each other without end.
        </p>
      )}
      {rules.waiting_error && (
        <p className="extension-error" role="status">
          <b>An event is waiting. Polvo tries it again every minute.</b> {rules.waiting_error}
        </p>
      )}
      {rules.last_error && (
        <p className="extension-error" role="status">
          <b>Last error:</b> {rules.last_error}
        </p>
      )}
      {rules.last_event_at ? (
        <p>
          Last event: <When at={rules.last_event_at} />
        </p>
      ) : (
        !rules.waiting_error && <p>No event has come yet.</p>
      )}
    </>
  )
}

export function When({ at }: { at: string }) {
  return (
    <time dateTime={at} title={new Date(at).toLocaleString()}>
      {when(Date.parse(at), Date.now())}
    </time>
  )
}
