import { useContext } from 'react'
import { ModelPicker } from '../credentials/Models'
import { LiveSpaceGitPanel } from '../credentials/LiveSpaceGitPanel'
import { LiveBackendContext } from '../chat/LiveChatPane'
import { LiveSpaceProjects } from './LiveSpaceProjects'
import type { SettingsProps } from './Settings'

export function SettingsSpaceSection({
  props,
  name,
  setName,
  liveAuthed,
  liveSpaceId,
  defaultModel,
}: {
  props: SettingsProps
  name: string
  setName: (n: string) => void
  liveAuthed: boolean
  liveSpaceId: string | null
  defaultModel: import('../credentials/Models').Selection
}) {
  const { space, rename, agents, update, setDefaultModel } = props
  const live = useContext(LiveBackendContext)
  return (
    <>
      <p>Manage this space and its local workspace preferences.</p>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          if (name.trim()) rename(name.trim())
        }}
      >
        <label>
          Space name
          <input value={name} onChange={(e) => setName(e.target.value)} />
        </label>
        <button className="primary" disabled={!name.trim() || space === name.trim()}>
          Save name
        </button>
      </form>
      <section className="pref-group">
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
      {liveAuthed && liveSpaceId && live.gitSpace && (
        <LiveSpaceProjects
          spaceId={liveSpaceId}
          projects={live.projects}
          onChanged={live.refresh}
        />
      )}
      <h3>Version history</h3>
      <p>
        {liveAuthed && liveSpaceId
          ? 'Automatic checkpoints keep this space’s files together. Open History in the Files sidebar to see recent commits.'
          : 'Automatic checkpoints keep your work together. This preview uses example history and doesn’t access your files.'}
      </p>
      <h3>Git integration</h3>
      {liveAuthed && liveSpaceId ? (
        <LiveSpaceGitPanel spaceId={liveSpaceId} />
      ) : (
        <p>
          Not connected. Git runs inside the sandbox, outside the service proxy. Agents can use the full authority of
          the configured Git identity, including pushing and merging. No Git credentials are collected here.
        </p>
      )}
    </>
  )
}