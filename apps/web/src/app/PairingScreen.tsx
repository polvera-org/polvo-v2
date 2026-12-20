import { useContext, useState, type FormEvent } from 'react'
import { BackendContext } from '../domains/backend/BackendProvider'
import { Button } from '../ui/Button'
import { Input } from '../ui/Input'
import { Field } from '../ui/Field'

export function PairingScreen() {
  const { submitPairCode, isPairing, error } = useContext(BackendContext)
  const [code, setCode] = useState('')

  async function onSubmit(event: FormEvent) {
    event.preventDefault()
    const ok = await submitPairCode(code)
    if (ok) setCode('')
  }

  return (
    <main className="overview">
      <header className="overview-heading">
        <div>
          <div className="overview-eyebrow">FIRST USE</div>
          <h1>Connect to Polvo</h1>
          <p>Enter the one-time pairing code printed by the server.</p>
        </div>
      </header>
      {error && (
        <p className="pv-error" role="alert">
          {error.title}: {error.message}
        </p>
      )}
      <form className="stack" onSubmit={(event) => void onSubmit(event)}>
        <Field label="Pairing code">
          <Input
            type="text"
            value={code}
            onChange={(event) => setCode(event.target.value)}
            placeholder="Pairing code"
            aria-label="Pairing code"
            autoComplete="off"
            spellCheck={false}
            autoFocus
          />
        </Field>
        <Button variant="primary" type="submit" disabled={!code.trim() || isPairing}>
          {isPairing ? 'Pairing…' : 'Pair'}
        </Button>
      </form>
    </main>
  )
}
