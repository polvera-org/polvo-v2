export function LiveSecretField({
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
    <label>
      {label}
      <input
        aria-label={label}
        type="password"
        autoComplete="new-password"
        required={required}
        value={value}
        placeholder={label}
        onChange={(event) => onChange(event.target.value)}
      />
      <small>{hint}</small>
    </label>
  )
}
