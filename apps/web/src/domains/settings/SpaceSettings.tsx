import { useContext, useState } from 'react'
import type { Agent } from '../../shared/model'
import { BackendContext } from '../backend/BackendProvider'
import { ModelContext, ModelPicker, type Selection } from '../credentials/Models'
import { SpaceGit } from './SpaceGit'
import { SpaceNetwork } from './SpaceNetwork'
import { SpaceProjects } from './SpaceProjects'
import { SpaceWikiSearch } from './SpaceWikiSearch'
import { Button } from '../../ui/Button'
import { Input } from '../../ui/Input'
import { Field } from '../../ui/Field'

export function SpaceSettings({
  friendly,
  spaceId,
  space,
  rename,
  agents,
  update,
  setDefaultModel,
  openGitAccount,
}: {
  /** Projects and the history have a page of their own. */
  friendly: boolean
  spaceId: string
  space: string
  rename: (name: string) => void
  agents: Agent[]
  update: (agent: Agent) => void
  setDefaultModel: (selection: Selection) => void
  openGitAccount: () => void
}) {
  const [name, setName] = useState(space)
  const { defaultModel } = useContext(ModelContext)
  const backend = useContext(BackendContext)
  return (
    <>
      <p>Manage this space and its local workspace preferences.</p>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (name.trim()) rename(name.trim())
        }}
      >
        <Field label="Space name">
          <Input value={name} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Button type="submit" variant="primary" disabled={!name.trim() || space === name.trim()}>
          Save name
        </Button>
      </form>
      <section className="stack pref-group">
        <strong>Space default model</strong>
        <ModelPicker
          scope="space"
          value={defaultModel}
          change={(v, switched) => {
            if (switched) for (const a of agents) if (a.useDefault) update({ ...a, handoff: Date.now() })
            setDefaultModel(v)
          }}
        />
        <p>Used by new agents and agents following the space default.</p>
      </section>
      {backend.detail && (
        <SpaceNetwork spaceId={spaceId} network={backend.detail.network} onChanged={backend.refresh} />
      )}
      {!friendly && backend.gitSpace && (
        <SpaceProjects spaceId={spaceId} projects={backend.projects} onChanged={backend.refresh} />
      )}
      <SpaceWikiSearch />
      <h3>Version history</h3>
      <p>
        Automatic checkpoints keep this space’s files together. Open History{' '}
        {friendly ? 'on the Wiki page' : 'in the Files sidebar'} to see recent commits.
      </p>
      <h3>Git integration</h3>
      <SpaceGit spaceId={spaceId} openAccount={openGitAccount} />
    </>
  )
}
