import { useEffect, useRef, useState } from 'react'
import { ArrowLeftIcon, PuzzlePieceIcon } from '@phosphor-icons/react'
import { connectExtension, disconnectExtension, type ExtensionInfo } from '../../api'
import { Sheet } from '../../shared/Preferences'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'
import { canSave, changeOf, draftOf, dropDraft, keepDraft, type Draft } from './drafts'
import { ExtensionState } from './ExtensionState'

/**
 * The page of one extension: the fields of its manifest, and its connection in this space. What is typed
 * here stays until it is saved, also while the page is away.
 */
export function ExtensionPage({
  spaceId,
  extension,
  saved,
  removed,
  close,
}: {
  spaceId: string
  extension: ExtensionInfo
  saved: (next: ExtensionInfo) => void
  /** The connection is gone. The list is read again, and an extension that is not installed leaves it. */
  removed: () => Promise<void>
  close: () => void
}) {
  const [draft, setDraft] = useState(() => draftOf(spaceId, extension.id))
  const [busy, setBusy] = useState(false)
  const [said, say] = useState<{ ok: boolean; text: string }>()
  const [removing, setRemoving] = useState(false)
  const back = useRef<HTMLButtonElement>(null)
  useEffect(() => back.current?.focus(), [])

  const connected = extension.state === 'connected'
  const fields = extension.credentials.length + extension.settings.length
  // An extension or a connection that cannot be read has no fields: there is nothing to fill in.
  const fillable = !extension.error || fields > 0
  // The secrets that are neither saved nor typed. A connection has every one of them.
  const typed = changeOf(extension, draft).credentials ?? {}
  const missing = extension.credentials.filter((field) => !field.set && !typed[field.key]).length
  const type = (next: Draft) => {
    setDraft(next)
    keepDraft(spaceId, extension, next)
    say(undefined)
  }

  async function save() {
    if (busy || !canSave(extension, draft)) return
    setBusy(true)
    say(undefined)
    try {
      const next = await connectExtension(spaceId, extension.id, changeOf(extension, draft))
      dropDraft(spaceId, extension.id)
      setDraft(draftOf(spaceId, extension.id))
      saved(next)
      say({ ok: true, text: connected ? 'Saved.' : 'Connected.' })
    } catch (err) {
      // What was typed stays in the fields.
      say({ ok: false, text: err instanceof Error ? err.message : 'Polvo did not answer.' })
    } finally {
      setBusy(false)
    }
  }

  return (
    <div className="extension-page">
      <Button ref={back} variant="quiet" className="extension-back" onClick={close}>
        <ArrowLeftIcon />
        All extensions
      </Button>
      <header className="extension-title">
        <PuzzlePieceIcon size={26} />
        <h2>{extension.title}</h2>
        <ExtensionState extension={extension} />
      </header>
      {extension.error && (
        <p className="extension-error" role="alert">
          {extension.error}
        </p>
      )}
      {fillable && (
        <form
          onSubmit={(event) => {
            event.preventDefault()
            void save()
          }}
        >
          {extension.credentials.map((field) => (
            <Field label={field.label} key={field.key}>
              <Input
                type="password"
                autoComplete="off"
                readOnly={busy}
                value={draft.credentials[field.key] ?? ''}
                placeholder={field.set ? 'Saved. Type a new one to replace it.' : ''}
                onChange={(event) =>
                  type({ ...draft, credentials: { ...draft.credentials, [field.key]: event.target.value } })
                }
              />
              {field.help && <small>{field.help}</small>}
            </Field>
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
              {field.help && <small>{field.help}</small>}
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
      )}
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
      {connected && (
        <section className="stack pref-group">
          <p>Removes the connection of this space and deletes its saved secrets.</p>
          <div>
            <Button variant="danger" onClick={() => setRemoving(true)}>
              Remove connection
            </Button>
          </div>
        </section>
      )}
      {removing && (
        <RemoveConnection
          title={extension.title}
          remove={async () => {
            await disconnectExtension(spaceId, extension.id)
            dropDraft(spaceId, extension.id)
            setDraft(draftOf(spaceId, extension.id))
            say({ ok: true, text: 'Removed.' })
            await removed()
          }}
          close={() => setRemoving(false)}
        />
      )}
    </div>
  )
}

/** Asks before a connection and its secrets are removed. */
function RemoveConnection({
  title,
  remove,
  close,
}: {
  title: string
  remove: () => Promise<void>
  close: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  return (
    <Sheet title={`Remove the connection of ${title}?`} close={close}>
      <div className="stack">
        <p>
          This deletes the secrets and settings that this space saved for it. Its actions stop working here until
          you connect it again.
        </p>
        {error && <p role="alert">{error}</p>}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={close}>
            Cancel
          </Button>
          <Button
            variant="danger"
            disabled={busy}
            onClick={() => {
              setBusy(true)
              setError('')
              remove().then(close, (err: unknown) => {
                setError(err instanceof Error ? err.message : 'Polvo did not answer.')
                setBusy(false)
              })
            }}
          >
            Remove connection
          </Button>
        </footer>
      </div>
    </Sheet>
  )
}
