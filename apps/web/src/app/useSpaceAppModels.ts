import { useContext, useEffect, useMemo } from 'react'
import { team, fileSeed, useStored, type Agent } from '../shared/model'
import { LiveBackendContext } from '../domains/chat/LiveChatPane'
import { useLiveSpaceOverlay } from './useLiveSpaceOverlay'
import { mergeLiveSpaceModels } from './mergeLiveSpaceModels'
import { baseModel, resolveAgent, type Account } from '../domains/credentials/Models'
import { demoServices, type Service } from '../domains/credentials/Credentials'
import { listSkills, skillSlug, skillText } from '../domains/skills/Skills'
import { useAgentSpaces, type Space } from '../shared/agentSpaces'
import { launchPlan, previousPlanPath } from '../domains/plans/flow'
import { useChats } from '../shared/chats'

export function useSpaceAppModels(accounts: Account[], spaces: Space[], current: string, demo: boolean) {
  const space = spaces.find((s) => s.id === current)!.name
  const agentSpaces = useAgentSpaces(spaces, current)
  const [defaultModel, setDefaultModel] = useStored('default-model', baseModel)
  const [services, setServices] = useStored<Service[]>('services', demo ? demoServices : [])
  const agents = useMemo(
    () =>
      agentSpaces.roster.map((a) =>
        resolveAgent(
          {
            ...a,
            status:
              a.status ?? (demo ? team.find((seed) => seed.id === a.id)?.status : undefined) ?? 'idle',
            skills:
              a.skills ??
              (demo && a.id === 'nova'
                ? ['skills/Research/SKILL.md', 'skills/Copywriting/SKILL.md']
                : demo && a.id === 'polvo'
                  ? ['skills/Research/SKILL.md']
                  : []),
            credentials:
              a.credentials ??
              (demo && a.id === 'ada' && services.some((s) => s.id === 'linear') ? ['linear'] : []),
          },
          defaultModel,
        ),
      ),
    [agentSpaces.roster, demo, defaultModel, services],
  )
  const [storedFiles, setFiles] = useStored(
    'files',
    demo
      ? fileSeed
      : [{ path: 'wiki/Index.md', text: `# ${space}\n\nShared knowledge for this space.` }],
  )
  const files = useMemo(() => {
    if (!demo || storedFiles.some((d) => d.path === launchPlan.path)) return storedFiles
    if (storedFiles.some((d) => d.path === previousPlanPath))
      return storedFiles.map((d) => (d.path === previousPlanPath ? { ...d, path: launchPlan.path } : d))
    return [...storedFiles, launchPlan]
  }, [demo, storedFiles])
  useEffect(() => {
    if (demo && files !== storedFiles) setFiles(files)
  }, [demo, files, storedFiles, setFiles])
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
    live: false, loading: false, loadError: null as string | null,
    loadFile: undefined as ((path: string) => Promise<void>) | undefined,
    reloadFile: undefined as ((path: string) => Promise<void>) | undefined,
    createFile: undefined as ((path: string, text?: string) => Promise<unknown>) | undefined,
  }
  const backend = useContext(LiveBackendContext)
  const overlay = useLiveSpaceOverlay(current, spaces)
  return backend.status === 'authed' ? mergeLiveSpaceModels(proto, overlay) : proto
}