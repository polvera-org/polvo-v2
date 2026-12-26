import type { Agent } from '../../shared/model'

/** The changed fields of an agent, and the spaces it should be in when those changed. */
export type Edits = { fields: Partial<Agent>; access?: string[] }

/** Edits that were not saved, by space and agent. They are still there when the editor opens again. */
export const unsaved = new Map<string, Edits>()

export const editsKey = (spaceId: string, agentId: string) => `${spaceId}:${agentId}`

/** The agent has another id now. */
export function moveUnsavedEdits(spaceId: string, from: string, to: string) {
  const edits = unsaved.get(editsKey(spaceId, from))
  if (!edits) return
  unsaved.delete(editsKey(spaceId, from))
  unsaved.set(editsKey(spaceId, to), edits)
}
