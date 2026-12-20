import { useState } from 'react'
import { Actions, Sheet } from '../../shared/Preferences'
import { originFor } from './credentialsOrigin'
import type { ServiceInput } from './useCredentials'
import { ConnectedServiceAuthFields } from './ConnectedServiceAuthFields'
import { schemeForAuth, type Service } from './serviceMap'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function ConnectedServiceEditor({
  initial,
  status,
  save,
  remove,
  close,
}: {
  initial?: Service
  /** What the last save or removal said. */
  status: string | null
  save: (input: ServiceInput) => Promise<void>
  remove?: (id: string) => Promise<void>
  close: () => void
}) {
  const [name, setName] = useState(initial?.name ?? '')
  const [origin, setOrigin] = useState(initial?.origin ?? '')
  const [auth, setAuth] = useState<Service['auth']>(initial?.auth ?? 'Bearer token')
  const [header, setHeader] = useState(initial?.header || 'X-API-Key')
  const [username, setUsername] = useState('')
  const [secret, setSecret] = useState('')
  const [busy, setBusy] = useState(false)
  const [tried, setTried] = useState(false)
  const normalized = originFor(origin)
  const packedSecret = auth === 'Basic authentication' ? `${username.trim()}:${secret}` : secret.trim()
  return (
    <Sheet title={initial ? 'Manage credential' : 'Add credential'} close={close}>
      <form
        onSubmit={(event) => {
          event.preventDefault()
          if (!normalized || !name.trim() || !packedSecret || busy) return
          setBusy(true)
          setTried(true)
          void save({
            alias: name.trim(),
            origin: normalized,
            scheme: schemeForAuth(auth),
            header: auth === 'API key header' ? header : 'Authorization',
            secret: packedSecret,
          }).finally(() => setBusy(false))
        }}
      >
        <Field label="Name">
          <Input
            required
            value={name}
            placeholder="Linear"
            readOnly={!!initial}
            onChange={(event) => setName(event.target.value)}
          />
          <small>
            {initial ? (
              <>
                Assigned agents get the secret as the variable <code>{initial.variable}</code>.
              </>
            ) : (
              'It also names the environment variable that holds the secret.'
            )}
          </small>
        </Field>
        <Field label="Service URL">
          <Input
            required
            type="url"
            value={origin}
            placeholder="https://api.linear.app"
            onChange={(event) => setOrigin(event.target.value)}
          />
          <small>HTTPS origin only. No paths, query parameters or embedded secrets.</small>
        </Field>
        <ConnectedServiceAuthFields
          auth={auth}
          setAuth={setAuth}
          header={header}
          setHeader={setHeader}
          username={username}
          setUsername={setUsername}
          secret={secret}
          setSecret={setSecret}
        />
        {initial && remove && (
          <Button
            variant="danger"
            disabled={busy}
            onClick={() => {
              setBusy(true)
              setTried(true)
              void remove(initial.id).finally(() => setBusy(false))
            }}
          >
            Remove credential
          </Button>
        )}
        {tried && status && <p role="status">{status}</p>}
        <Actions label="Save credential" disabled={!name.trim() || !normalized || busy} cancel={close} />
      </form>
    </Sheet>
  )
}
