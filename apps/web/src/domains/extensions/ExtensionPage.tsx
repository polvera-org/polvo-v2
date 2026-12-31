import { useEffect, useRef, useState } from 'react'
import { ArrowLeftIcon, PuzzlePieceIcon } from '@phosphor-icons/react'
import { connectExtension, disconnectExtension, type ExtensionInfo } from '../../api'
import type { Agent, Doc } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'
import { SecretField } from '../credentials/SecretField'
import { ConfirmRemoval } from './ConfirmRemoval'
import {
  alone,
  canSave,
  changeOf,
  changing,
  draftOf,
  dropDraft,
  failureOf,
  keepDraft,
  saveDraft,
  type Draft,
} from './drafts'
import { ExtensionEvents } from './ExtensionEvents'
import { ExtensionState } from './ExtensionState'
import { Words } from './setup/pieces'

/**
 * The page of one extension: the fields of its manifest, and its connection in this space. What is typed
 * here stays until it is saved, also while the page is away.
 */
export function ExtensionPage({
  spaceId,
  extension,
  extensions,
  agents,
  files,
  saved,
  removed,
  openSetup,
  close,
}: {
  spaceId: string
  extension: ExtensionInfo
  /** All of them, for their names. */
  extensions: ExtensionInfo[]
  agents: Agent[]
  files: Doc[]
  saved: (next: ExtensionInfo) => void
  /** The connection is gone. The list is read again, and an extension that is not installed leaves it. */
  removed: () => Promise<void>
  /** Goes through its setup again. Missing when it has none. */
  openSetup?: () => void
  close: () => void
}) {
  const [draft, setDraft] = useState(() => draftOf(spaceId, extension.id))
  // Why the last save failed, also when the page that started it is gone.
  const failure = () => {
    const text = failureOf(spaceId, extension.id)
    return text === undefined ? undefined : { ok: false, text }
  }
  const [busy, setBusy] = useState(() => !!changing(spaceId, extension.id))
  const [said, say] = useState(failure)
  // A change that an earlier page started still runs: this one waits for it, then shows what is left of the
  // draft. So a secret that was just saved leaves its field, and nothing is typed over a running save.
  useEffect(() => {
    void changing(spaceId, extension.id)?.then(() => {
      setDraft(draftOf(spaceId, extension.id))
      say(failure())
      setBusy(false)
    })
  }, [spaceId, extension.id])
  const [removing, setRemoving] = useState(false)
  const back = useRef<HTMLButtonElement>(null)
  useEffect(() => back.current?.focus(), [])
  // After a removal the button that asked is gone, and the focus would be nowhere.
  useEffect(() => {
    if (!removing && document.activeElement === document.body) back.current?.focus()
  }, [removing])

  const connected = extension.state === 'connected'
  // A new connection puts the events above the fields: the page goes to its top, where they start.
  const title = useRef<HTMLHeadingElement>(null)
  const before = useRef(connected)
  useEffect(() => {
    if (connected && !before.current) title.current?.focus()
    before.current = connected
  }, [connected])
  const fields = extension.credentials.length + extension.settings.length
  // An extension or a connection that cannot be read has no fields: there is nothing to fill in. One that asks
  // for nothing only has to be connected.
  const fillable = fields > 0 || (!extension.error && !connected)
  // The secrets that are neither saved nor typed, and that a connection needs.
  const typed = changeOf(extension, draft).credentials ?? {}
  const missing = extension.credentials.filter((field) => !field.optional && !field.set && !typed[field.key]).length
  const type = (next: Draft) => {
    setDraft(next)
    keepDraft(spaceId, extension, next)
    say(undefined)
  }

  async function save() {
    const sent = saveDraft(spaceId, extension, draft, (change) => connectExtension(spaceId, extension.id, change))
    if (!sent) return
    setBusy(true)
    say(undefined)
    try {
      const next = await sent
      setDraft(draftOf(spaceId, extension.id))
      saved(next)
      say({ ok: true, text: connected ? 'Saved.' : 'Connected.' })
    } catch {
      // What was typed stays in the fields.
      say(failure())
    } finally {
      setBusy(false)
    }
  }

  // The one secret that a connection can lack. Events need it, and they lead to its field.
  const optional = useRef<HTMLInputElement>(null)
  const events = extension.events.length > 0 && (
    <ExtensionEvents
      spaceId={spaceId}
      extension={extension}
      extensions={extensions}
      agents={agents}
      files={files}
      addSecret={() => optional.current?.focus()}
      openSetup={openSetup}
    />
  )
  // Under the events the fields are a section of their own.
  const below = connected && !!events
  const connection = fillable && (
    <section className={below ? 'stack pref-group' : undefined}>
      {below && <h3>Connection</h3>}
      <form
        onSubmit={(event) => {
          event.preventDefault()
          void save()
        }}
      >
        {extension.credentials.map((field) => (
          <SecretField
            key={field.key}
            ref={field.optional ? optional : undefined}
            label={field.label}
            hint={field.help && <Words text={field.help} />}
            required={false}
            readOnly={busy}
            value={draft.credentials[field.key] ?? ''}
            placeholder={field.set ? 'Saved. Type a new one to replace it.' : ''}
            onChange={(value) => type({ ...draft, credentials: { ...draft.credentials, [field.key]: value } })}
          />
        ))}
        {extension.settings.map((field) => (
          <Field label={field.label} key={field.key}>
            <Input
              autoComplete="off"
              readOnly={busy}
              value={draft.settings[field.key] ?? field.value}
              onChange={(event) =>
                type({ ...draft, settings: { ...draft.settings, [field.key]: event.target.value } })
              }
            />
            {field.help && <small><Words text={field.help} /></small>}
          </Field>
        ))}
        {extension.credentials.length > 0 && (
          <small>Polvo keeps a secret encrypted and never shows it again.</small>
        )}
        <div className="extension-save">
          <Button type="submit" variant="primary" disabled={busy || !canSave(extension, draft)}>
            {connected ? 'Save' : 'Connect'}
          </Button>
          {said ? (
            <span role={said.ok ? 'status' : 'alert'}>{said.text}</span>
          ) : (
            missing > 0 && <span>{missing === 1 ? 'One secret is' : 'Every secret is'} needed first.</span>
          )}
        </div>
      </form>
    </section>
  )

  return (
    <div className="extension-page">
      <Button ref={back} variant="quiet" className="extension-back" onClick={close}>
        <ArrowLeftIcon />
        All extensions
      </Button>
      <header className="extension-title">
        <PuzzlePieceIcon size={26} />
        <h2 ref={title} tabIndex={-1}>
          {extension.title}
        </h2>
        <ExtensionState extension={extension} />
      </header>
      {extension.error && (
        <p className="extension-error" role="alert">
          {extension.error}
        </p>
      )}
      {extension.setup_error && (
        <p className="extension-error">
          <b>Polvo cannot show the steps of its setup:</b> {extension.setup_error} You can fill in the fields here.
        </p>
      )}
      {connected && events}
      {connection}
      {extension.actions.length > 0 && (
        <section className="stack pref-group">
          <h3>Actions</h3>
          <p>What an agent or a workflow of this space can do once the extension is connected.</p>
          <ul className="extension-actions">
            {extension.actions.map((action) => (
              <li key={action.name}>
                <code>{action.name}</code>
                <span>{action.description}</span>
              </li>
            ))}
          </ul>
        </section>
      )}
      {!connected && events}
      {openSetup && (connected || (extension.state === 'not_connected' && !extension.error)) && (
        <section className="stack pref-group">
          <p>
            {connected
              ? 'Go through the steps again, for example to test the connection.'
              : 'The setup leads you through it, step by step.'}
          </p>
          <div>
            <Button variant="quiet" onClick={openSetup}>
              Open the setup
            </Button>
          </div>
        </section>
      )}
      {extension.state !== 'not_connected' && extension.removable && (
        <section className="stack pref-group">
          <p>
            {connected
              ? 'Removes the connection of this space and deletes its saved secrets.'
              : 'The setup is not finished. This deletes what it saved.'}
          </p>
          <div>
            <Button variant="danger" disabled={busy} onClick={() => setRemoving(true)}>
              Remove connection
            </Button>
          </div>
        </section>
      )}
      {removing && (
        <ConfirmRemoval
          title={`Remove the connection of ${extension.title}?`}
          action="Remove connection"
          remove={async () => {
            const sent = alone(spaceId, extension.id, () => disconnectExtension(spaceId, extension.id))
            if (!sent) throw new Error('Polvo is still saving this connection. Try again in a moment.')
            setBusy(true)
            try {
              await sent
              dropDraft(spaceId, extension.id)
              setDraft(draftOf(spaceId, extension.id))
              say({ ok: true, text: 'Removed.' })
              await removed()
            } finally {
              setBusy(false)
            }
          }}
          close={() => setRemoving(false)}
        >
          {connected
            ? `This deletes the secrets and settings that this space saved for it, which workflows its events start, and
              the list of who may start them. Its actions and events stop working here until you connect it again.`
            : 'This deletes the secrets and settings that this space saved for it, and its address.'}
        </ConfirmRemoval>
      )}
    </div>
  )
}
