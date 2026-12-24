import { useContext, useState, type FormEvent } from 'react'
import { changePassword, mapUnknownError, signOut } from '../../api'
import { BackendContext } from '../backend/BackendProvider'
import { dropDrafts } from '../extensions/drafts'
import { useUnsavedCount } from '../tasks/taskSaves'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { NewPasswordFields } from '../../ui/NewPasswordFields'
import { ProfileForm } from './ProfileForm'

/** The owner's profile, password and sign-out. */
export function AccountSettings() {
  const backend = useContext(BackendContext)
  const [current, setCurrent] = useState('')
  const [next, setNext] = useState('')
  const [changes, setChanges] = useState(0)
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  async function change(event: FormEvent) {
    event.preventDefault()
    setBusy(true)
    setMessage(null)
    try {
      await changePassword(current, next)
      setCurrent('')
      setNext('')
      setChanges((n) => n + 1)
      setMessage('Password changed. Other browsers are signed out.')
    } catch (err) {
      setMessage(mapUnknownError(err).message)
    } finally {
      setBusy(false)
    }
  }

  // Signing out drops what is not saved, so the first click only says that.
  const unsaved = useUnsavedCount()
  const [warned, setWarned] = useState(false)

  async function leave() {
    if (unsaved && !warned) return setWarned(true)
    try {
      await signOut()
    } finally {
      // A secret that was typed and not saved does not outlive the session.
      dropDrafts()
      await backend.refresh()
    }
  }

  return (
    <>
      <ProfileForm />
      <form className="stack pref-group" onSubmit={(event) => void change(event)}>
        <strong>Change password</strong>
        <p>One password signs in to this Polvo, from any browser.</p>
        <Field label="Current password">
          <Input
            type="password"
            autoComplete="current-password"
            value={current}
            onChange={(e) => setCurrent(e.target.value)}
          />
        </Field>
        <NewPasswordFields
          key={changes}
          onChange={setNext}
          hint="At least 8 characters. Every other browser is signed out."
        />
        {message && <p role="status">{message}</p>}
        <Button type="submit" variant="primary" disabled={!current || !next || busy}>
          Change password
        </Button>
      </form>
      <section className="stack pref-group">
        <strong>Sign out</strong>
        <p>Signs this browser out. Other browsers stay signed in.</p>
        {warned && unsaved > 0 && (
          <p role="alert">
            {unsaved === 1 ? '1 task change is' : `${unsaved} task changes are`} not saved yet. Signing out drops{' '}
            {unsaved === 1 ? 'it' : 'them'}.
          </p>
        )}
        <div>
          <Button variant="quiet" onClick={() => void leave()}>
            {warned && unsaved > 0 ? 'Sign out anyway' : 'Sign out'}
          </Button>
        </div>
      </section>
    </>
  )
}
