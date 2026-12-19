import type { EventEnvelope } from './types'
import type { LiveThreadState } from './reducer'
import { applyMessageThreadEvent } from './reducer-thread-messages'
import { applyRunThreadEvent } from './reducer-thread-runs'
import { applyToolThreadEvent } from './reducer-thread-tools'

export function applyThreadEventKind(
  state: LiveThreadState,
  nextBase: LiveThreadState,
  event: EventEnvelope,
): LiveThreadState {
  return (
    applyMessageThreadEvent(state, nextBase, event) ??
    applyRunThreadEvent(state, nextBase, event) ??
    applyToolThreadEvent(state, nextBase, event) ??
    nextBase
  )
}