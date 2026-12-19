import { useCallback, useContext, useMemo } from 'react'
import { createSpaceDoc } from '../domains/workspace/spaceFiles'
import { listSkills, skillSlug, skillText } from '../domains/skills/Skills'
import { BackendContext } from '../domains/chat/ChatPane'
import { chatsFromThreads } from '../domains/chat/chatsFromThreads'
import { useChats } from '../shared/chats'
import type { Agent } from '../shared/model'
import type { Space } from '../shared/agentSpaces'
import { useAgentActions } from './useAgentActions'
import { useSpaceModels } from './useSpaceModels'
import { useAgentStatus } from '../domains/overview/useAgentStatus'
import { updateSpace } from '../api'
import type { Selection } from '../domains/credentials/Models'

export function useSpaceOverlay(current: string, spaces: Space[]) {
  const live = useContext(BackendContext)
  const models = useSpaceModels(current)
  const agents = useAgentStatus(models.agents, current)
  const refreshAll = useCallback(async () => {
    await live.refresh()
    await models.reload()
  }, [live, models])
  const actions = useAgentActions({
    spaceId: current,
    agents,
    spaces,
    current,
    memberships: live.detail?.id === current ? live.detail.memberships : undefined,
    refresh: refreshAll,
  })
  const { chats: localChats, record } = useChats(agents)
  const chats = useMemo(() => {
    if (live.status === 'authed' && live.space) {
      return chatsFromThreads(live.space.id, live.space.threads, agents)
    }
    return localChats
  }, [agents, live.space, live.status, localChats])

  const defaultModel: Selection = {
    model: live.detail?.default_model || 'subq-savant-latest',
  }
  const setDefaultModel = useCallback(
    async (next: Selection) => {
      if (!current) return
      await updateSpace(current, { default_model: next.model })
      await refreshAll()
    },
    [current, refreshAll],
  )

  const createFile = useCallback(
    async (path: string, text = '') => {
      const doc = await createSpaceDoc(current, path, text)
      models.setFiles((prev) => [...prev.filter((f) => f.path !== path), doc])
      return doc
    },
    [current, models],
  )

  const createSkill = useCallback(
    (agent: Agent, name: string, body: string) => {
      const slug = skillSlug(name)
      if (!slug || !body) return 'Give the skill a name and instructions.'
      const path = `skills/${slug}/SKILL.md`
      if (listSkills(models.files).some((s) => skillSlug(s.name) === slug || s.id.toLowerCase() === path))
        return 'That skill already exists. I left the original and its assignments unchanged.'
      const text = skillText({
        id: path,
        name,
        body,
        description: body.split('\n')[0].slice(0, 140),
        meta: {},
      })
      void createSpaceDoc(current, path, text).then(() => refreshAll())
      void agent
      return `I created ${name} and assigned it only to myself. You can review it and share it in Settings → Skills.`
    },
    [current, models.files, refreshAll],
  )

  return {
    ...models,
    ...actions,
    agents,
    chats,
    record,
    createFile,
    createSkill,
    space: live.detail?.name ?? live.space?.name ?? '',
    defaultModel,
    setDefaultModel,
    refreshAll,
  }
}
