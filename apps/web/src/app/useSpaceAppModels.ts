import { useContext, useMemo } from 'react'
import { useStored, type Agent } from '../shared/model'
import { BackendContext } from '../domains/chat/ChatPane'
import { useSpaceOverlay } from './useSpaceOverlay'
import { mergeSpaceModels } from './mergeSpaceModels'
import { baseModel, resolveAgent, type Account } from '../domains/credentials/Models'
import { type Service } from '../domains/credentials/Credentials'
import { listSkills, skillSlug, skillText } from '../domains/skills/Skills'
import { useAgentSpaces, type Space } from '../shared/agentSpaces'
import { useChats } from '../shared/chats'

export function useSpaceAppModels(accounts: Account[], spaces: Space[], current: string) {
  const space = spaces.find((s) => s.id === current)!.name
  const agentSpaces = useAgentSpaces(spaces, current)
  const [defaultModel, setDefaultModel] = useStored('default-model', baseModel)
  const [services, setServices] = useStored<Service[]>('services', [])
  const agents = useMemo(
    () =>
      agentSpaces.roster.map((a) =>
        resolveAgent(
          {
            ...a,
            status: a.status ?? 'idle',
            skills: a.skills ?? [],
            credentials: a.credentials ?? [],
          },
          defaultModel,
        ),
      ),
    [agentSpaces.roster, defaultModel],
  )
  const [files, setFiles] = useStored('files', [
    { path: 'wiki/Index.md', text: `# ${space}\n\nShared knowledge for this space.` },
  ])
  const fee = accounts.filter((a) => a.billingSpace === current).reduce((sum, a) => sum + a.fee, 0)
  const docs = useMemo(
    () => [...files, ...agents.map((a) => ({ path: `agents/${a.id}/SOUL.md`, text: a.soul }))],
    [agents, files],
  )
  const { chats, record } = useChats(agents)

  function createSkill(agent: Agent, name: string, body: string) {
    const slug = skillSlug(name)
    if (!slug || !body) return 'Give the skill a name and instructions.'
    const path = `skills/${slug}/SKILL.md`
    if (listSkills(files).some((s) => skillSlug(s.name) === slug || s.id.toLowerCase() === path))
      return 'That skill already exists. I left the original and its assignments unchanged.'
    const text = skillText({
      id: path,
      name,
      body,
      description: body.split('\n')[0].slice(0, 140),
      meta: {},
    })
    setFiles([...files, { path, text }])
    agentSpaces.update({ ...agent, skills: [...(agent.skills ?? []), path] })
    return `I created ${name} and assigned it only to myself. You can review it and share it in Settings → Skills.`
  }

  const save = (path: string, text: string) => {
    const agent = agents.find((a) => path === `agents/${a.id}/SOUL.md`)
    if (agent) agentSpaces.update({ ...agent, soul: text })
    else setFiles(files.map((d) => (d.path === path ? { path, text } : d)))
  }

  const proto = {
    space,
    ...agentSpaces,
    agents,
    files,
    setFiles,
    docs,
    fee,
    chats,
    record,
    services,
    setServices,
    defaultModel,
    setDefaultModel,
    createSkill,
    save,
    live: false,
    loading: false,
    loadError: null as string | null,
    loadFile: undefined as ((path: string) => Promise<void>) | undefined,
    reloadFile: undefined as ((path: string) => Promise<void>) | undefined,
    createFile: undefined as ((path: string, text?: string) => Promise<unknown>) | undefined,
  }
  const backend = useContext(BackendContext)
  const overlay = useSpaceOverlay(current, spaces)
  return backend.status === 'authed' ? mergeSpaceModels(proto, overlay) : proto
}
