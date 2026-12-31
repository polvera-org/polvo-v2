import type { Agent, Membership } from '../../shared/model'

/** What an agent is given from the lists of its space. */
export type Grant = 'skills' | 'projects' | 'credentials'

/** One item given to the agent, or taken from it. An item of `spaces` is a space that the agent is in. */
export type Tick = { grant: Grant | 'spaces'; id: string; on: boolean }

/**
 * The changed fields of an agent, and its ticks. A tick is one item and never the whole list: the list can change in
 * another place before the save.
 */
export type Edits = { fields: Partial<Omit<Agent, Grant>>; ticks: Tick[] }

export const noEdits: Edits = { fields: {}, ticks: [] }

/** The agent as it is now, with the edits on top. */
export function withEdits(agent: Agent, { fields, ticks }: Edits): Agent {
  const draft = { ...agent, ...fields }
  for (const { grant, id, on } of ticks) {
    if (grant === 'spaces') continue
    const ids = draft[grant] ?? []
    if (ids.includes(id) !== on) draft[grant] = on ? [...ids, id] : ids.filter((other) => other !== id)
  }
  return draft
}

/** The spaces that the agent is in now, with the ticks on top. A main agent cannot leave its space. */
export function accessWith(spaces: Membership[], ticks: Tick[]): string[] {
  const ticked = (id: string) => ticks.find((tick) => tick.grant === 'spaces' && tick.id === id)?.on
  return spaces.filter((space) => space.main || (ticked(space.id) ?? space.assigned)).map((space) => space.id)
}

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

/** The space no longer has this item, so no unsaved edit gives it to an agent. */
export function forgetTicks(spaceId: string, grant: Grant, id: string) {
  for (const [key, edits] of unsaved)
    if (key.startsWith(editsKey(spaceId, '')))
      unsaved.set(key, { ...edits, ticks: edits.ticks.filter((tick) => tick.grant !== grant || tick.id !== id) })
}
