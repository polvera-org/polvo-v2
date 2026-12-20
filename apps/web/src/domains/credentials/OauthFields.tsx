import type { OAuthSession } from '../../api/oauthClient'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function OauthFields({
  session,
  code,
  setCode,
  busy,
  confirming,
  error,
  start,
  submit,
  connected,
}: {
  session?: OAuthSession
  code: string
  setCode: (value: string) => void
  busy: boolean
  confirming?: boolean
  error?: string
  start: () => Promise<void>
  submit: () => Promise<void>
  connected: boolean
}) {
  const submitting = busy || !!confirming
  return (
    <div className="oauth-login">
      <p>
        {connected
          ? 'This account is connected. Sign in again to replace the saved login.'
          : 'Sign in opens the provider page in your browser. Finish there, then return here.'}
      </p>
      <Button variant="primary" disabled={busy || session?.status === 'pending'} onClick={() => void start()}>
        {session?.status === 'pending' ? 'Waiting for sign-in…' : connected ? 'Sign in again' : 'Sign in'}
      </Button>
      {session?.url && session.status === 'pending' && (
        <p>
          <a href={session.url} target="_blank" rel="noopener noreferrer">
            Open the sign-in page
          </a>
        </p>
      )}
      {session?.needs_code && session.status === 'pending' && (
        <Field label="Authorization code">
          <Input
            value={code}
            onChange={(event) => setCode(event.target.value)}
            placeholder="Paste the code or callback URL"
            disabled={submitting}
          />
          <small>If the browser shows a code, or ends on a page that does not open, paste the code or that page's address here to finish.</small>
        </Field>
      )}
      {session?.needs_code && session.status === 'pending' && (
        <Button variant="quiet" disabled={submitting || !code.trim()} aria-busy={submitting} onClick={() => void submit()}>
          {submitting ? 'Confirming…' : 'Submit code'}
        </Button>
      )}
      {session?.status === 'succeeded' && <p role="status">Signed in.</p>}
      {session?.status === 'failed' && (
        <p role="alert">{error ?? session.error ?? 'Sign-in did not finish. Start again.'}</p>
      )}
      {session?.status !== 'failed' && error && <p role="alert">{error}</p>}
    </div>
  )
}
