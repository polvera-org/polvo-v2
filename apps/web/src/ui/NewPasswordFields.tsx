import { useState } from 'react'
import { Field } from './Field'
import { Input } from './Input'

/** Asks for a new password twice. `onChange` gets the password once both match, and an empty text until then. */
export function NewPasswordFields({
  onChange,
  hint,
  autoFocus,
}: {
  onChange: (password: string) => void
  hint: string
  autoFocus?: boolean
}) {
  const [password, setPassword] = useState('')
  const [again, setAgain] = useState('')
  const differs = Boolean(again) && !password.startsWith(again)

  function change(first: string, second: string) {
    setPassword(first)
    setAgain(second)
    onChange(first === second ? first : '')
  }

  return (
    <>
      <Field label="New password">
        <Input
          type="password"
          autoComplete="new-password"
          value={password}
          onChange={(event) => change(event.target.value, again)}
          autoFocus={autoFocus}
        />
        <small>{hint}</small>
      </Field>
      <Field label="Repeat the password">
        <Input
          type="password"
          autoComplete="new-password"
          value={again}
          onChange={(event) => change(password, event.target.value)}
          aria-invalid={differs}
        />
        {differs && <small role="status">The passwords do not match.</small>}
      </Field>
    </>
  )
}
