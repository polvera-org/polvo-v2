import type { EventEnvelope } from './types'
import type { MessageCompletedData, MessageCreatedData, MessageDeltaData, MessageRecord } from './types'
import type { LiveThreadState } from './reducer'
import { nowIso, upsertMessage } from './reducer-thread-upsert'

export function applyMessageThreadEvent(
  state: LiveThreadState,
  nextBase: LiveThreadState,
  event: EventEnvelope,
): LiveThreadState | null {
  switch (event.kind) {
    case 'message.created': {
      const data = event.data as MessageCreatedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
      const msg: MessageRecord = existing
        ? {
            ...existing,
            run_id: event.run_id ?? existing.run_id,
            text: data.text,
            status: data.status,
            updated_at: ts,
          }
        : {
            id: data.message_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            run_id: event.run_id,
            role: data.role,
            text: data.text,
            status: data.status,
            created_at: ts,
            updated_at: ts,
          }
      return { ...nextBase, messages: upsertMessage(state.messages, msg) }
    }
    case 'message.delta': {
      const data = event.data as MessageDeltaData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
      const msg: MessageRecord = existing
        ? { ...existing, text: existing.text + data.text, status: 'streaming', updated_at: ts }
        : {
            id: data.message_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            run_id: event.run_id,
            role: 'assistant',
            text: data.text,
            status: 'streaming',
            created_at: ts,
            updated_at: ts,
          }
      return { ...nextBase, messages: upsertMessage(state.messages, msg) }
    }
    case 'message.completed': {
      const data = event.data as MessageCompletedData
      const existing = state.messages.find((m) => m.id === data.message_id)
      const ts = nowIso()
      const msg: MessageRecord = existing
        ? { ...existing, text: data.text, status: 'completed', updated_at: ts }
        : {
            id: data.message_id,
            space_id: event.space_id,
            thread_id: event.thread_id,
            run_id: event.run_id,
            role: 'assistant',
            text: data.text,
            status: 'completed',
            created_at: ts,
            updated_at: ts,
          }
      return { ...nextBase, messages: upsertMessage(state.messages, msg) }
    }
    default:
      return null
  }
}