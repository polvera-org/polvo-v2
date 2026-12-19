import type { KeyboardEvent } from 'react'
import type { Choice } from './SearchSelect'

export function searchSelectComboboxKeyDown<T extends string>(
  e: KeyboardEvent<HTMLInputElement>,
  {
    dismiss,
    active,
    select,
    enabled,
    setHighlight,
  }: {
    dismiss: () => void
    active: Choice<T> | undefined
    select: (option: Choice<T>) => void
    enabled: Choice<T>[]
    setHighlight: (v: T | undefined) => void
  },
) {
  if (e.nativeEvent.isComposing) return
  if (e.key === 'Tab') {
    dismiss()
    return
  }
  if (!['ArrowDown', 'ArrowUp', 'Enter', 'Escape'].includes(e.key)) return
  e.preventDefault()
  e.stopPropagation()
  if (e.key === 'Escape') dismiss()
  else if (e.key === 'Enter') {
    if (active) select(active)
  } else if (enabled.length && active) {
    const i = enabled.indexOf(active) + (e.key === 'ArrowDown' ? 1 : -1)
    setHighlight(enabled[(i + enabled.length) % enabled.length].value)
  }
}