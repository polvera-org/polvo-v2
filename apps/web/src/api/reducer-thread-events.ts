import type { EventEnvelope } from './types'
import type { ThreadState } from './reducer'
import { applyFileSyncThreadEvent } from './reducer-thread-file-syncs'
import { applyMessageThreadEvent } from './reducer-thread-messages'
import { applyRunThreadEvent } from './reducer-thread-runs'
import { applyToolThreadEvent } from './reducer-thread-tools'

export function applyThreadEventKind(
  state: ThreadState,
  nextBase: ThreadState,
  event: EventEnvelope,
): ThreadState {
  return (
    applyMessageThreadEvent(state, nextBase, event) ??
    applyRunThreadEvent(state, nextBase, event) ??
    applyToolThreadEvent(state, nextBase, event) ??
    applyFileSyncThreadEvent(nextBase, event) ??
    nextBase
  )
}