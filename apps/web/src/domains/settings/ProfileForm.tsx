import { useEffect, useState, type FormEvent } from 'react'
import { getProfile, mapUnknownError, saveProfile, type OwnerProfile } from '../../api'
import { Button } from '../../ui/Button'
import { Field } from '../../ui/Field'
import { Input } from '../../ui/Input'

/** The owner's name. */
export function ProfileForm() {
  // Null until it is loaded. Without it there is no Save, which would clear the language.
  const [saved, setSaved] = useState<OwnerProfile | null>(null)
  const [name, setName] = useState('')
  const [busy, setBusy] = useState(false)
  const [message, setMessage] = useState<string | null>(null)

  useEffect(() => {
    let left = false
    getProfile().then(
      (profile) => {
        if (left) return
        setSaved(profile)
        setName(profile.name)
      },
      (err: unknown) => {
        if (!left) setMessage(mapUnknownError(err).message)
      },
    )
    return () => {
      left = true
    }
  }, [])

  async function save(event: FormEvent) {
    event.preventDefault()
    if (!saved) return
    const next = { ...saved, name: name.trim() }
    setBusy(true)
    setMessage(null)
    try {
      await saveProfile(next)
      setSaved(next)
      // Keeps what was typed while it saved.
      setName((typed) => (typed === name ? next.name : typed))
      setMessage('Saved.')
    } catch (err) {
      setMessage(mapUnknownError(err).message)
    } finally {
      setBusy(false)
    }
  }

  const failed = !saved && message !== null

  return (
    <form className="stack pref-group" onSubmit={(event) => void save(event)}>
      <strong>Profile</strong>
      <Field label="Name">
        <Input
          autoComplete="name"
          maxLength={80}
          value={name}
          readOnly={!saved}
          disabled={failed}
          onChange={(event) => {
            setName(event.target.value)
            setMessage(null)
          }}
        />
        <small>Your agents see this name.</small>
      </Field>
      {/* The message is beside the button, so that the button does not move under the pointer. */}
      <div className="pref-heading">
        {!failed && (
          <Button type="submit" variant="primary" disabled={!saved || busy || name.trim() === saved.name}>
            Save
          </Button>
        )}
        {message && <p role="status">{message}</p>}
      </div>
    </form>
  )
}
