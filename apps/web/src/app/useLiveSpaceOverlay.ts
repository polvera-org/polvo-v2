import { useCallback, useContext, useMemo } from 'react'
import { createLiveDoc } from '../domains/workspace/liveSpaceFiles'
import { listSkills, skillSlug, skillText } from '../domains/skills/Skills'
import { LiveBackendContext } from '../domains/chat/LiveChatPane'
import { liveChatsFromThreads } from '../domains/chat/liveChatsFromThreads'
import { useChats } from '../shared/chats'
import type { Agent } from '../shared/model'
import type { Space } from '../shared/agentSpaces'
import { useLiveAgentActions } from './useLiveAgentActions'
import { useLiveSpaceModels } from './useLiveSpaceModels'
import { useLiveAgentStatus } from '../domains/overview/useLiveAgentStatus'

export function useLiveSpaceOverlay(current: string, spaces: Space[]) {
  const live = useContext(LiveBackendContext)
  const models = useLiveSpaceModels(current)
  const agents = useLiveAgentStatus(models.agents, current)
  const refreshAll = useCallback(async () => {
    await live.refresh()
    await models.reload()
  }, [live, models])
  const actions = useLiveAgentActions({
    spaceId: current,
    agents,
    spaces,
    current,
    refresh: refreshAll,
  })
  const { chats: localChats, record } = useChats(agents)
  const chats = useMemo(() => {
    if (live.status === 'authed' && live.space) {
      return liveChatsFromThreads(live.space.id, live.space.threads, agents)
    }
    return localChats
  }, [agents, live.space, live.status, localChats])

  const createFile = useCallback(
    async (path: string, text = '') => {
      const doc = await createLiveDoc(current, path, text)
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
      void createLiveDoc(current, path, text).then(() => refreshAll())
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
    refreshAll,
  }
}
