import type { ComponentProps } from 'react'

type Variant = 'primary' | 'quiet' | 'danger' | 'link' | 'tool'

/** A button. It never submits a form unless it says `type="submit"`. */
export function Button({
  variant,
  className,
  type = 'button',
  ...props
}: ComponentProps<'button'> & { variant?: Variant }) {
  return <button type={type} className={[variant, className].filter(Boolean).join(' ') || undefined} {...props} />
}
