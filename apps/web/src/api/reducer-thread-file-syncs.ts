import type { AgentFilesSyncedData } from './fileSyncTypes'
import type { EventEnvelope } from './types'
import type { ThreadState } from './reducer'

export function applyFileSyncThreadEvent(
  nextBase: ThreadState,
  event: EventEnvelope,
): ThreadState | null {
  if (event.kind !== 'agent_files.synced') return null
  const data = event.data as AgentFilesSyncedData
  return {
    ...nextBase,
    fileSyncs: [
      ...nextBase.fileSyncs,
      { run_id: event.run_id ?? '', agent_id: data.agent_id, items: data.items },
    ],
  }
}
