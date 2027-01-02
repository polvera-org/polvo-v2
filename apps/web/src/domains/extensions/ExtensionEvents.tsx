import { useRef } from 'react'
import type { EventRules, ExtensionInfo } from '../../api'
import type { Agent, Doc } from '../../shared/model'
import { Bone } from '../../ui/Bone'
import { Button } from '../../ui/Button'
import { CopyButton } from '../../ui/CopyButton'
import { Allowlist } from './Allowlist'
import { NoWorkflow, useEventCards } from './EventWorkflows'
import { useEventRules } from './useEventRules'
import { When } from './When'
import './events.css'

type Props = {
  spaceId: string
  extension: ExtensionInfo
  extensions: ExtensionInfo[]
  agents: Agent[]
  files: Doc[]
  /** Goes to the field of the secret that events need. */
  addSecret: () => void
  /** Goes to its setup. Missing when it has none. */
  openSetup?: () => void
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

function ConnectedEvents({ spaceId, extension, extensions, agents, files, addSecret, openSetup }: Props) {
  const events = useEventRules(spaceId, extension.id)
  const lately = useRef<HTMLElement>(null)
  const { rules, error, load } = events
  const { card, workflows } = useEventCards({
    spaceId,
    extensionId: extension.id,
    extensions,
    agents,
    files,
    events,
  })
  // The one secret that a connection can lack is the one that webhooks are signed with.
  const unsigned = extension.credentials.find((field) => field.optional && !field.set)
  // A newer extension can lack an event that a workflow is still on for: it is listed, to turn that off.
  const names = new Set(extension.events.map(({ name }) => name))
  const gone = [...new Set(rules?.subscriptions.map((on) => on.event))].filter((name) => !names.has(name))
  // Who gave the secret for events wants answers, and nothing starts yet.
  const unfinished = openSetup && extension.setup?.answer && !unsigned && rules?.subscriptions.length === 0
  // A workflow is on, and the list alone keeps it from ever starting.
  const nobody =
    !unsigned &&
    !!rules?.subscriptions.length &&
    !rules.open_to_everyone &&
    !rules.senders.some((sender) => sender.allowed)
  const toRefused = () => {
    lately.current?.parentElement?.scrollIntoView({ block: 'start' })
    lately.current?.focus({ preventScroll: true })
  }
  return (
    <>
      {unfinished && (
        <div className="extension-error event-changed extension-unfinished">
          <span>
            <b>Setup is not finished.</b> Next: choose the agent for {extension.title}.
          </span>
          <Button variant="primary" onClick={openSetup}>
            Go on
          </Button>
        </div>
      )}
      {nobody && (
        <div className="extension-error event-changed extension-unfinished">
          {rules.senders.length ? (
            <>
              <span>
                <b>Something arrived from {extension.title}, but nothing started:</b> you have not allowed anyone yet.
              </span>
              <Button variant="primary" onClick={toRefused}>
                See who sent it
              </Button>
            </>
          ) : (
            <>
              <span>
                <b>Nothing starts until you allow someone:</b> whoever sends the first event shows up further down, with
                an Allow button.
              </span>
              <Button variant="quiet" onClick={toRefused}>
                Show where
              </Button>
            </>
          )}
        </div>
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
        {rules && !workflows.length && !rules.subscriptions.length && <NoWorkflow />}
        {rules && extension.events.map((event) => card(event))}
        {gone.map((name) =>
          // Nothing new can be turned on for it.
          card({ name, description: `${extension.title} no longer has this event` }, { workflows: [] }),
        )}
        {rules && <WebhookAddress extension={extension} url={extension.webhook_url} />}
      </section>
      {rules && <Allowlist spaceId={spaceId} extension={extension} events={events} rules={rules} lately={lately} />}
    </>
  )
}

/** The address that the owner gives to the service, or what to set to get one. */
function WebhookAddress({ extension, url }: { extension: ExtensionInfo; url: string | undefined }) {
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
              <b>This address is not HTTPS. Most services take only HTTPS.</b> Start Polvo with an{' '}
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
