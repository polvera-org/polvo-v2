import type { Agent, Doc, Item } from '../../shared/model'

export function workspaceItems(agents: Agent[], docs: Doc[]): Item[] {
  return [
    ...agents.map((a) => ({ kind: 'chat' as const, id: a.id })),
    ...docs.map((d) => ({ kind: 'file' as const, id: d.path })),
  ]
}