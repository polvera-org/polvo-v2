import { useContext, useLayoutEffect, useState } from 'react'
import type { SpaceDetailResponse } from '../api'
import { renamedAgents, type Rename } from '../domains/agents/renamedAgents'
import { moveDrafts } from '../domains/files/drafts'
import { moveUnsavedEdits } from '../domains/settings/unsavedEdits'
import { SpacePrefix } from '../shared/model'

const none: Rename[] = []

/**
 * The agent that Settings edits, and the agents that got another id since the last answer. What the page keeps by the
 * id of an agent follows in the same render, so nothing that is open closes.
 */
export function useSelectedAgent(spaceId: string, detail: SpaceDetailResponse | null) {
  const prefix = useContext(SpacePrefix)
  // An empty or removed id selects the main agent.
  const [agentId, setAgentId] = useState('')
  // The editor of an agent stays the same one under its new id.
  const [editors, setEditors] = useState<Record<string, string>>({})
  const [seen, setSeen] = useState({ detail, renamed: none })
  if (detail && detail.id === spaceId && detail !== seen.detail) {
    const renamed = seen.detail?.id === spaceId ? renamedAgents(seen.detail, detail) : none
    setSeen({ detail, renamed: renamed.length ? renamed : none })
    for (const { from, to } of renamed) {
      setAgentId((id) => (id === from ? to : id))
      // Another agent can take the old id later.
      setEditors((keys) => ({ ...keys, [to]: keys[from] ?? from, [from]: `${from}, after ${to}` }))
    }
  }
  const { renamed } = seen
  useLayoutEffect(() => {
    for (const { from, to } of renamed) {
      moveDrafts(prefix, `agents/${from}/`, `agents/${to}/`)
      moveUnsavedEdits(spaceId, from, to)
    }
  }, [renamed, prefix, spaceId])
  return { agentId, setAgentId, renamed, editorKey: (id: string) => editors[id] ?? id }
}
