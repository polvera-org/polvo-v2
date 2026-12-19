import { useEffect, useRef, useState } from 'react'
import { shapeOf } from './Avatar'
import { team, type Agent } from './model'

export type Space = { id: string; name: string }
export type Membership = Space & { assigned: boolean; main: boolean }
type Roster = { agents: Agent[]; main: string }
const storage = (id: string) => `pv2.${id === 'atlas' ? '' : id + ':'}`
const starter = (): Agent => ({ ...team[0], status: 'idle', useDefault: true })
function load(id: string): Roster {
  const key = storage(id)
  let saved: Agent[] | undefined, preferred: string | undefined
  try {
    saved = JSON.parse(localStorage.getItem(key + 'agents') ?? 'null')
    preferred = JSON.parse(localStorage.getItem(key + 'main-agent') ?? 'null')
  } catch {
    /* Recover below. */
  }
  const agents = Array.isArray(saved) ? saved.filter((a) => a?.id) : id === 'atlas' ? team : []
  if (!agents.length) agents.push(starter())
  const main =
    agents.find((a) => a.id === preferred) ?? agents.find((a) => a.id === 'polvo') ?? agents[0]
  return { agents: [main, ...agents.filter((a) => a.id !== main.id)], main: main.id }
}
// Local IDs (notably `polvo`) can repeat. Link only deliberately shared identities.
const identity = (space: string, a: Agent) => a.profileId ?? `${space}/${a.id}`
// Keep this allowlist narrow. Real linked edits need revision checks in each repo;
// copying an entire Agent would also propagate space-local capabilities.
function profile(agent: Agent) {
  const { name, role, color, avatar, soul } = agent
  return { name, role, color, avatar, soul, shape: shapeOf(agent) }
}

export function useAgentSpaces(spaces: Space[], current: string) {
  // SpaceApp remounts on a space switch. Keep the existing space-local storage format.
  const [rosters, set] = useState<Record<string, Roster>>(() =>
    Object.fromEntries(spaces.map((s) => [s.id, load(s.id)])),
  )
  const previous = useRef<Record<string, Roster>>({})
  useEffect(() => {
    for (const [id, roster] of Object.entries(rosters)) {
      if (previous.current[id] === roster || (!previous.current[id] && id !== current)) continue
      localStorage.setItem(storage(id) + 'agents', JSON.stringify(roster.agents))
      localStorage.setItem(storage(id) + 'main-agent', JSON.stringify(roster.main))
    }
    previous.current = rosters
  }, [rosters, current])
  const { agents: roster, main: mainId } = rosters[current]
  function memberships(agent: Agent): Membership[] {
    const key = identity(current, agent)
    return spaces.map((space) => {
      const r = rosters[space.id],
        local = r.agents.find((a) => identity(space.id, a) === key)
      return { ...space, assigned: !!local, main: local?.id === r.main }
    })
  }
  function update(agent: Agent, access?: string[]) {
    const key = identity(current, agent),
      shared = profile(agent)
    // A fresh membership starts with no grants, no chats and the destination's default model.
    const newId = access ? crypto.randomUUID() : ''
    set((old) => {
      if (!old[current].agents.some((a) => a.id === agent.id) || access?.length === 0) return old
      const next = { ...old }
      for (const [space, r] of Object.entries(old)) {
        const local = r.agents.find((a) => identity(space, a) === key)
        const include = access ? access.includes(space) : !!local
        if (!include) {
          if (!local) continue
          if (local.id === r.main) return old
          next[space] = { ...r, agents: r.agents.filter((a) => a !== local) }
        } else if (local) {
          const replacement = space === current ? agent : { ...local, ...shared }
          next[space] = { ...r, agents: r.agents.map((a) => (a === local ? replacement : a)) }
        } else {
          const added: Agent = {
            ...shared,
            id: newId,
            profileId: key,
            status: 'idle',
            model: team[0].model,
            useDefault: true,
            skills: [],
            credentials: [],
          }
          next[space] = { ...r, agents: [...r.agents, added] }
        }
      }
      return next
    })
  }
  function makeMain(id: string) {
    set((old) => {
      const { agents } = old[current],
        main = agents.find((a) => a.id === id)
      return main
        ? { ...old, [current]: { main: id, agents: [main, ...agents.filter((a) => a !== main)] } }
        : old
    })
  }
  function addAgent(agent: Agent) {
    set((old) => ({ ...old, [current]: { ...old[current], agents: [...old[current].agents, agent] } }))
  }
  function removeAgent(id: string) {
    set((old) => {
      const r = old[current]
      if (id === r.main) return old
      return { ...old, [current]: { ...r, agents: r.agents.filter((a) => a.id !== id) } }
    })
  }
  return { roster, mainId, memberships, update, makeMain, addAgent, removeAgent }
}
