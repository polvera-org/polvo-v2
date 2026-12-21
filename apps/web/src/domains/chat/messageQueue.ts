import { useState } from 'react'
import type { RunRecord } from '../../api'

/** A message written while the agent was busy, sent when it is free. */
export interface QueuedMessage {
  id: number
  text: string
  files: File[]
}

/** Messages waiting by thread, kept while its chat is not on screen. */
const queues = new Map<string, QueuedMessage[]>()
/** By thread, the finished run after which a queued message was last sent. */
const sentAfter = new Map<string, string>()
let lastId = 0

/**
 * The finished run that lets the next queued message go now, if any.
 * Only a reply that succeeded lets it go: after a stop or a failure the queue waits for the user.
 * Each finished run lets one message go, so a message is never sent twice.
 */
export function releasingRun(threadId: string, runs: RunRecord[], busy: boolean): string | null {
  const last = runs.at(-1)
  if (busy || !queuedIn(threadId).length || !last || last.outcome !== 'succeeded') return null
  return sentAfter.get(threadId) === last.id ? null : last.id
}

/** True when the queue waits because the last reply was stopped or failed. */
export function isQueuePaused(threadId: string, runs: RunRecord[], busy: boolean): boolean {
  const outcome = runs.at(-1)?.outcome
  return !busy && queuedIn(threadId).length > 0 && Boolean(outcome) && outcome !== 'succeeded'
}

/**
 * Takes the next message to send after `run` ended, or after the user asked for it.
 * Gives nothing if that run already let one go.
 */
export function takeNext(threadId: string, run?: string): QueuedMessage | undefined {
  if (run) {
    if (sentAfter.get(threadId) === run) return undefined
    sentAfter.set(threadId, run)
  }
  return queuedIn(threadId)[0]
}

/** A message went out after `run` ended, so that run lets no queued message go. */
export function sentAfterRun(threadId: string, run: string) {
  sentAfter.set(threadId, run)
}

/** The messages waiting in a thread. */
export function queuedIn(threadId: string): QueuedMessage[] {
  return queues.get(threadId) ?? []
}

export function enqueue(threadId: string, text: string, files: File[]) {
  queues.set(threadId, [...queuedIn(threadId), { id: ++lastId, text, files }])
}

export function dequeue(threadId: string, id: number) {
  queues.set(threadId, queuedIn(threadId).filter((item) => item.id !== id))
}

/** The messages waiting in a thread, for its chat on screen. */
export function useMessageQueue(threadId: string) {
  const [items, show] = useState(() => queuedIn(threadId))
  return {
    items,
    add: (text: string, files: File[]) => {
      enqueue(threadId, text, files)
      show(queuedIn(threadId))
    },
    remove: (id: number) => {
      dequeue(threadId, id)
      show(queuedIn(threadId))
    },
  }
}

/** All the queued messages as one: their texts in order, a blank line apart, and all their files. */
export function mergeQueued(items: QueuedMessage[]): { text: string; files: File[] } {
  return {
    text: items.map((item) => item.text).filter(Boolean).join('\n\n'),
    files: items.flatMap((item) => item.files),
  }
}
