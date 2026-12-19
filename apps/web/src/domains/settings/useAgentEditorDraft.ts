import { useState } from 'react'
import { team, type Agent } from '../../shared/model'
import type { Membership } from '../../shared/agentSpaces'

export function useAgentEditorDraft(agent: Agent, spaces: Membership[]) {
  const [confirming, confirmDelete] = useState(false)
  const [draft, setDraft] = useState(agent)
  const [creating, create] = useState<'skill' | 'credential'>()
  const [reset, refresh] = useState(0)
  const defaultSoul = team.find((a) => a.id === agent.id)?.soul
  const patch = (p: Partial<Agent>) => setDraft((a) => ({ ...a, ...p }))
  const [requested, setAccess] = useState(() => spaces.filter((s) => s.assigned).map((s) => s.id))
  const access = spaces.filter((s) => s.main || requested.includes(s.id)).map((s) => s.id)
  const changed =
    JSON.stringify(agent) !== JSON.stringify(draft) ||
    spaces.some((s) => s.assigned !== access.includes(s.id))
  const soul = `agents/${agent.id}/SOUL.md`
  return {
    confirming,
    confirmDelete,
    draft,
    setDraft,
    creating,
    create,
    reset,
    refresh,
    defaultSoul,
    patch,
    setAccess,
    access,
    changed,
    soul,
  }
}