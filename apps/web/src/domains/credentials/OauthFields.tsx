import { CircleNotchIcon } from '@phosphor-icons/react'
import type { OAuthSession } from '../../api/oauthClient'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { codingAgent } from './providers'

/**
 * One main button that follows the sign-in: Sign in, its progress, then the sign-in link.
 * The paste field comes with the link; the sheet's Save submits it.
 */
export function OauthFields({
  session,
  code,
  setCode,
  busy,
  confirming,
  error,
  opened,
  open,
  start,
  connected,
}: {
  session?: OAuthSession
  code: string
  setCode: (value: string) => void
  busy: boolean
  confirming?: boolean
  error?: string
  opened: boolean
  open: () => void
  start: () => Promise<void>
  connected: boolean
}) {
  const pending = session?.status === 'pending'
  const step = pending ? session.step : undefined
  const progress = (label: string, hint: string) => (
    <>
      <Button variant="primary" disabled aria-busy>
        <CircleNotchIcon size={14} className="oauth-spin" />
        {label}
      </Button>
      <p>{hint}</p>
    </>
  )
  return (
    <div className="oauth-login">
      {!pending && (
        <>
          <Button variant="primary" disabled={busy} onClick={() => void start()}>
            {busy ? 'Starting…' : connected || session ? 'Sign in again' : 'Sign in'}
          </Button>
          <p>
            {connected
              ? 'This account is connected. Sign in again to replace the saved login.'
              : 'You get a link to the provider’s sign-in page.'}
          </p>
        </>
      )}
      {step === 'installing' &&
        progress(`Installing ${codingAgent(session!.provider)?.label ?? 'the login tool'}…`, 'First time only, about a minute.')}
      {step === 'starting' && progress('Getting the sign-in link…', 'A few seconds.')}
      {step === 'waiting' &&
        (opened ? (
          <>
            {progress('Waiting for you to finish signing in…', 'Finish on the page that opened, then come back here.')}
            <a className="link" href={session!.url} target="_blank" rel="noopener noreferrer">
              Open sign-in link again
            </a>
          </>
        ) : (
          <>
            <a className="primary" href={session!.url} target="_blank" rel="noopener noreferrer" onClick={open}>
              Open sign-in link
            </a>
            <p>It opens in a new tab. Sign in there, then come back here.</p>
          </>
        ))}
      {step === 'waiting' && session!.needs_code && (
        <Field label="Authorization code">
          <Input
            value={code}
            onChange={(event) => setCode(event.target.value)}
            placeholder="Paste the code or callback URL"
            disabled={busy || !!confirming}
          />
          <small>If the browser shows a code, or ends on a page that does not open, paste the code or that page's address here and press Save.</small>
        </Field>
      )}
      {session?.status === 'succeeded' && <p role="status">Signed in.</p>}
      {session?.status === 'failed' && (
        <p role="alert">{error || session.error || 'Sign-in did not finish. Start again.'}</p>
      )}
      {session?.status !== 'failed' && error && <p role="alert">{error}</p>}
    </div>
  )
}
