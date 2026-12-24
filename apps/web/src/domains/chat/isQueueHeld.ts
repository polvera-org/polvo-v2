import type { ThreadState } from '../../api/reducer'

/**
 * Whether what waits in a free chat waits for the user. Only a reply that succeeded lets it go: after a stop or a
 * failure the user sends it. A reply to a message from outside counts only when it was stopped, because the user did
 * not ask for it.
 */
export function isQueueHeld({ messages, runs }: Pick<ThreadState, 'messages' | 'runs'>): boolean {
  const outside = new Set(messages.filter((m) => m.role === 'outside').map((m) => m.id))
  const last = runs.filter((run) => !outside.has(run.user_message_id) || !run.outcome || run.outcome === 'cancelled').at(-1)
  return Boolean(last?.outcome) && last?.outcome !== 'succeeded'
}
