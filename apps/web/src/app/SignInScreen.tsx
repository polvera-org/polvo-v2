import { useContext, useState, type FormEvent } from 'react'
import { BackendContext } from '../domains/backend/BackendProvider'
import { Button } from '../ui/Button'
import { Input } from '../ui/Input'
import { Field } from '../ui/Field'

/** Signs the owner in. On the first run it asks for the pairing code and a new password. */
export function SignInScreen() {
  const { passwordSet, submitSignIn, isSigningIn, error } = useContext(BackendContext)
  const [code, setCode] = useState('')
  const [password, setPassword] = useState('')
  const firstRun = !passwordSet

  async function onSubmit(event: FormEvent) {
    event.preventDefault()
    const ok = await submitSignIn(password, firstRun ? code : undefined)
    if (ok) setPassword('')
  }

  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">{firstRun ? 'FIRST USE' : 'POLVO'}</div>
          <h1>{firstRun ? 'Set a password' : 'Sign in'}</h1>
          <p>
            {firstRun
              ? 'Enter the pairing code printed by the server, then choose the password you will sign in with.'
              : 'Enter the owner password.'}
          </p>
        </div>
      </header>
      {error && (
        <p className="pv-error" role="alert">
          {error.title}: {error.message}
        </p>
      )}
      <form className="stack" onSubmit={(event) => void onSubmit(event)}>
        {firstRun && (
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
          </Field>
        )}
        <Field label={firstRun ? 'New password' : 'Password'}>
          <Input
            type="password"
            value={password}
            onChange={(event) => setPassword(event.target.value)}
            autoComplete={firstRun ? 'new-password' : 'current-password'}
            autoFocus={!firstRun}
          />
          {firstRun && <small>At least 8 characters.</small>}
        </Field>
        <Button
          variant="primary"
          type="submit"
          disabled={!password || (firstRun && !code.trim()) || isSigningIn}
        >
          {isSigningIn ? 'Signing in…' : firstRun ? 'Set password and sign in' : 'Sign in'}
        </Button>
      </form>
    </main>
  )
}
