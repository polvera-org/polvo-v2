import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
export function SecretField({
  label,
  value,
  onChange,
  hint,
  required = true,
}: {
  label: string
  value: string
  onChange: (value: string) => void
  hint: string
  required?: boolean
}) {
  return (
    <Field label={label}>
      <Input
        aria-label={label}
        type="password"
        autoComplete="new-password"
        required={required}
        value={value}
        placeholder={label}
        onChange={(event) => onChange(event.target.value)}
      />
      <small>{hint}</small>
    </Field>
  )
}
