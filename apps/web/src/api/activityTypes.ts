import type { TaskStatus } from './taskClient'
import type { RunOutcome } from './types'

/** What was done in a space since a moment, the oldest first. */
export interface ActivityResponse {
  v: number
  space_id: string
  /** When Polvo first looked at the tasks. The changes of that moment only say where the tasks stood. */
  counting_since: string | null
  /** Also the last change of each task that is in doing, however old. */
  task_changes: TaskChange[]
  /** Every turn that was open at some time since then. */
  turns: Turn[]
}

export interface TaskChange {
  task_id: string
  /** As it was then. */
  title: string
  status: TaskStatus | 'deleted'
  /** `owner`, the id of an agent, or `agent` when it is not known which one. */
  actor: string
  /** The turn that made the change, when that is certain. */
  run_id?: string
  thread_id?: string
  at: string
}

/** One run of an agent. */
export interface Turn {
  run_id: string
  agent_id: string
  thread_id: string
  /** Missing while it waits, or if it ended before it could start. */
  started_at?: string
  /** For a turn that a restart of Polvo cut off, the last sign of it before that. */
  ended_at?: string
  outcome?: RunOutcome
  error_code?: string
  error_message?: string
  /** What its usage records add up to, in and out. Missing while it has none. */
  tokens?: number
  /** Whether the account or the model had no room left. */
  limit_reached: boolean
  /** Whether its end no longer waits for the owner: he dismissed it, or it was work for another chat, which has the result. */
  handled: boolean
}
