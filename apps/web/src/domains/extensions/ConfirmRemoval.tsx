import type { ReactNode } from 'react'
import { Confirm } from '../../shared/Confirm'

/** Asks before something is removed, in red. See `Confirm`. */
export function ConfirmRemoval({
  remove,
  ...question
}: {
  title: string
  /** What the button that removes says. */
  action: string
  children: ReactNode
  remove: () => Promise<void>
  close: () => void
}) {
  return <Confirm {...question} variant="danger" running="Removing…" run={remove} />
}
