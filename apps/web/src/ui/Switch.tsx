import type { ComponentProps } from 'react'

/** Turns one setting on or off at once. Name it with `aria-label` or `aria-labelledby`. */
export function Switch({
  checked,
  change,
  ...props
}: Omit<ComponentProps<'button'>, 'onChange'> & { checked: boolean; change: (checked: boolean) => void }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      className="switch"
      onClick={() => change(!checked)}
      {...props}
    />
  )
}
