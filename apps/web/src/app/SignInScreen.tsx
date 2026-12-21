import { useContext, useEffect, useState, type FormEvent } from 'react'
import { BackendContext } from '../domains/backend/BackendProvider'
import { takeLinkCode } from '../domains/onboarding/linkCode'
import { WelcomeFrame } from '../domains/onboarding/WelcomeFrame'
import { Button } from '../ui/Button'
import { Input } from '../ui/Input'
import { Field } from '../ui/Field'
import { NewPasswordFields } from '../ui/NewPasswordFields'

// Read at start, so the code leaves the address even when this screen never shows.
const linkCode = takeLinkCode()

/** Signs the owner in. On the first run the link carries the pairing code, so it asks only for a new password. */
export function SignInScreen() {
  const { passwordSet, submitSignIn, isSigningIn, error } = useContext(BackendContext)
  const [code, setCode] = useState(linkCode)
  const [askCode, setAskCode] = useState(!linkCode)
  const [password, setPassword] = useState('')
  const firstRun = !passwordSet

  useEffect(() => {
    if (error?.code === 'wrong_pairing_code') setAskCode(true)
  }, [error])

  // The link opened in a tab that already shows this screen changes only the hash.
  useEffect(() => {
    const read = () => {
      const next = takeLinkCode()
      if (!next) return
      setCode(next)
      setAskCode(false)
    }
    window.addEventListener('hashchange', read)
    return () => window.removeEventListener('hashchange', read)
  }, [])

  async function onSubmit(event: FormEvent) {
    event.preventDefault()
    const ok = await submitSignIn(password, firstRun ? code : undefined)
    if (ok) setPassword('')
  }

  return (
    <WelcomeFrame
      title={firstRun ? 'Welcome to Polvo' : 'Sign in'}
      lead={
        firstRun
          ? 'Choose the password you will sign in with. It stays on this computer.'
          : 'Enter the owner password.'
      }
    >
      <form className="stack" onSubmit={(event) => void onSubmit(event)}>
        {error && (
          <p className="pv-error" role="alert">
            {error.title}: {error.message}
          </p>
        )}
        {firstRun && askCode && (
          <Field label="Pairing code">
            <Input
              type="text"
              value={code}
              onChange={(event) => setCode(event.target.value)}
              placeholder="XXXX-XXXX-XXXX"
              autoComplete="off"
              spellCheck={false}
              autoFocus
            />
            <small>
              Polvo printed it where it started, with a link that fills it in. Until a password is set, it is also in
              the file <code>pairing-code</code> in Polvo&apos;s data folder.
            </small>
          </Field>
        )}
        {firstRun ? (
          <NewPasswordFields onChange={setPassword} hint="At least 8 characters." autoFocus={!askCode} />
        ) : (
          <Field label="Password">
            <Input
              type="password"
              value={password}
              onChange={(event) => setPassword(event.target.value)}
              autoComplete="current-password"
              autoFocus
            />
          </Field>
        )}
        <Button
          variant="primary"
          type="submit"
          disabled={!password || (firstRun && !code.trim()) || isSigningIn}
        >
          {isSigningIn ? 'Signing in…' : firstRun ? 'Set password' : 'Sign in'}
        </Button>
      </form>
    </WelcomeFrame>
  )
}
