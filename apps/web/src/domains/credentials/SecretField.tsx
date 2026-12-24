import type { Ref } from 'react'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

/** The one field for a secret. The browser neither fills a saved password into it nor offers to save it as one. */
export function SecretField({
  ref,
  label,
  value,
  onChange,
  hint,
  required = true,
  placeholder = label,
  readOnly = false,
}: {
  /** The input itself, to put the focus there. */
  ref?: Ref<HTMLInputElement>
  label: string
  value: string
  onChange: (value: string) => void
  hint?: string
  required?: boolean
  placeholder?: string
  readOnly?: boolean
}) {
  return (
    <Field label={label}>
      <Input
        ref={ref}
        aria-label={label}
        type="password"
        autoComplete="new-password"
        data-1p-ignore
        data-lpignore="true"
        required={required}
        readOnly={readOnly}
        value={value}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
      />
      {hint && <small>{hint}</small>}
    </Field>
  )
}
