import type { ReactNode } from 'react'

/** A control with its label above it. Extra lines, such as a hint, go inside as children. */
export function Field({ label, children }: { label: ReactNode; children: ReactNode }) {
  return (
    <label className="field">
      {label}
      {children}
    </label>
  )
}
