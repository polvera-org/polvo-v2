import type { ThreadState } from '../../api/reducer'

/**
 * Whether what waits in a chat waits for the user: a turn was stopped or failed after the user's last message.
 * The last turn tells, because the page may not have loaded the one that failed. The queue goes before any other turn,
 * so one that somebody else started after the newest message had to wait has passed a queue that was held. The failure
 * of a reply to a message from outside does not hold the queue, only its stop.
 */
export function isQueueHeld({ messages, runs, queued }: Pick<ThreadState, 'messages' | 'runs' | 'queued'>): boolean {
  const last = runs.at(-1)
  const newest = queued.at(-1)
  if (!last || !newest) return false
  const role = messages.find((message) => message.id === last.user_message_id)?.role
  if (role !== 'user' && last.created_at > newest.created_at) return true
  if (!last.outcome || last.outcome === 'succeeded') return false
  return role !== 'outside' || last.outcome === 'cancelled'
}
