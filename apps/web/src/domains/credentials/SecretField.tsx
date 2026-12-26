import { useId, type ComponentProps, type ReactNode, type Ref } from 'react'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

/** The one field for a secret. The browser neither fills a saved password into it nor offers to save it as one. */
export function SecretField({
  ref,
  label,
  value,
  onChange,
  hint,
  error,
  required = true,
  placeholder = label,
  readOnly = false,
  onPaste,
  onBlur,
}: {
  /** The input itself, to put the focus there. */
  ref?: Ref<HTMLInputElement>
  label: string
  value: string
  onChange: (value: string) => void
  hint?: ReactNode
  /** Why the value cannot be used. It is shown above the hint. */
  error?: ReactNode
  required?: boolean
  placeholder?: string
  readOnly?: boolean
} & Pick<ComponentProps<'input'>, 'onPaste' | 'onBlur'>) {
  const id = useId()
  return (
    <Field label={label}>
      <Input
        ref={ref}
        aria-label={label}
        aria-invalid={error ? true : undefined}
        aria-describedby={[error && `${id}-error`, hint && `${id}-hint`].filter(Boolean).join(' ') || undefined}
        type="password"
        autoComplete="new-password"
        data-1p-ignore
        data-lpignore="true"
        required={required}
        readOnly={readOnly}
        value={value}
        placeholder={placeholder}
        onChange={(event) => onChange(event.target.value)}
        onPaste={onPaste}
        onBlur={onBlur}
      />
      {error && (
        <small id={`${id}-error`} className="field-error" role="alert">
          {error}
        </small>
      )}
      {hint && <small id={`${id}-hint`}>{hint}</small>}
    </Field>
  )
}
