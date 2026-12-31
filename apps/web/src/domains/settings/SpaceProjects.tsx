import { useState } from 'react'
import { FolderIcon, PlusIcon } from '@phosphor-icons/react'
import { attachProject, removeProject, updateAgent, type ProjectBindingInfo, type SpaceDetailResponse } from '../../api'
import { Actions, AgentAccess, Faces, Sheet } from '../../shared/Preferences'
import type { Agent } from '../../shared/model'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'
import { mapAgentDetail, sortMainFirst } from '../agents/mapAgentDetail'
import { FolderField } from '../files/FolderField'
import { forgetTicks } from './unsavedEdits'

/** The projects of a space with the agents that work in them, and the one way to attach one: Add project. */
export function SpaceProjects({
  space,
  onChanged,
}: {
  space: SpaceDetailResponse
  onChanged: () => Promise<void>
}) {
  const [adding, setAdding] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  const { projects } = space
  const agents = sortMainFirst(space.agents.map(mapAgentDetail), space.main_agent_id)

  // An agent that still lists it would be told in every turn that it is missing, and would get the
  // next project with this alias unasked. The agents go first: if one fails, Remove can be pressed again.
  async function remove(project: ProjectBindingInfo) {
    setBusy(true)
    setError(null)
    try {
      for (const agent of space.agents.filter((a) => a.projects.includes(project.alias)))
        await updateAgent(space.id, agent.id, { projects: agent.projects.filter((p) => p !== project.alias) })
      await removeProject(space.id, project.id)
      forgetTicks(space.id, 'projects', project.alias)
      await onChanged()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not remove the project')
    } finally {
      setBusy(false)
    }
  }

  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <h3>Projects</h3>
        <Button variant="quiet" onClick={() => setAdding(true)}>
          <PlusIcon />
          Add project
        </Button>
      </div>
      <p>
        Add a folder for your agents to work in. Removing a project takes it from its agents, and leaves its folder and
        files in place.
      </p>
      {projects.map((p) => (
        <div key={p.id} className="pref-row project-row">
          <FolderIcon size={20} />
          <span className="pref-copy">
            <strong>{p.alias}</strong>
            <small>{p.missing_hint ?? <code>{p.path}</code>}</small>
          </span>
          <Faces agents={agents.filter((a) => a.projects?.includes(p.alias))} />
          <Button variant="quiet" disabled={busy} onClick={() => void remove(p)}>
            Remove
          </Button>
        </div>
      ))}
      {!projects.length && <div className="pref-empty">No projects yet</div>}
      {error && (
        <p className="pv-error" role="alert">
          {error}
        </p>
      )}
      {adding && (
        <AddProject
          space={space}
          agents={agents}
          close={() => setAdding(false)}
          onChanged={onChanged}
        />
      )}
    </section>
  )
}

function AddProject({
  space,
  agents,
  close,
  onChanged,
}: {
  space: SpaceDetailResponse
  agents: Agent[]
  close: () => void
  onChanged: () => Promise<void>
}) {
  const [path, setPath] = useState('')
  const [alias, setAlias] = useState('')
  const [ids, setIds] = useState([space.main_agent_id])
  /** The agents that got it from this sheet, before another one failed. */
  const [given, setGiven] = useState<string[]>([])
  const [error, setError] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)

  /** The name of the folder, unless the owner gives another. Agents list the project by it. */
  const folder = path.trim().replace(/\/+$/, '').split('/').pop() ?? ''
  const name = alias.trim() || folder

  async function add(e: React.FormEvent) {
    e.preventDefault()
    if (!path.trim() || busy) return
    setBusy(true)
    setError(null)
    try {
      const detail = await attachProject(space.id, path, name)
      try {
        for (const agent of detail.agents) {
          const has = agent.projects.includes(name)
          if (ids.includes(agent.id) && !has) {
            await updateAgent(space.id, agent.id, { projects: [...agent.projects, name] })
            setGiven((before) => [...before, agent.id])
          } else if (has && !ids.includes(agent.id) && given.includes(agent.id))
            await updateAgent(space.id, agent.id, { projects: agent.projects.filter((p) => p !== name) })
        }
      } catch (err) {
        const why = err instanceof Error ? err.message : ''
        throw new Error(
          `The project ${name} is in the space now, but its agents are not all as chosen here. Press Add to try again. ${why}`.trim(),
        )
      } finally {
        await onChanged()
      }
      close()
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not attach project')
      setBusy(false)
    }
  }

  return (
    <Sheet title="Add project" close={close}>
      <form onSubmit={(e) => void add(e)}>
        <FolderField label="Project folder" value={path} change={setPath} />
        <p>Polvo creates the folder if it does not exist yet.</p>
        <Field label="Alias (optional)">
          <Input
            value={alias}
            onChange={(e) => setAlias(e.target.value)}
            placeholder={folder || 'app'}
            aria-label="Project alias"
          />
        </Field>
        <AgentAccess agents={agents} ids={ids} change={setIds} />
        {error && (
          <p className="pv-error" role="alert">
            {error}
          </p>
        )}
        <Actions label={busy ? 'Adding…' : 'Add'} disabled={!path.trim() || busy} cancel={close} />
      </form>
    </Sheet>
  )
}
