import { useState } from 'react'
import {
  CheckIcon,
  CubeIcon,
  MoonIcon,
  PlusIcon,
  SunIcon,
  UsersIcon,
  PlugsConnectedIcon,
  MonitorIcon,
} from '@phosphor-icons/react'
import { colors, models, type Agent } from './model'
import { Avatar, shapeOf } from './Avatar'
import {
  SILHOUETTE_SHAPES,
  SILHOUETTE_SHAPE_TABLE,
  type SilhouetteShapeId,
} from './character/silhouette'

export const sections = ['Space', 'Agents', 'Appearance', 'Providers'] as const
export type Section = (typeof sections)[number]
export type Theme = 'light' | 'dark' | 'system'
const icons = [CubeIcon, UsersIcon, SunIcon, PlugsConnectedIcon]
type Props = {
  agents: Agent[]
  update: (agent: Agent) => void
  space: string
  rename: (name: string) => void
  theme: Theme
  changeTheme: (v: Theme) => void
  section: Section
  choose: (v: Section) => void
  create: () => void
  selected: string
  select: (id: string) => void
  fee: number
  setFee: (n: number) => void
}
export function Settings({
  agents,
  update,
  space,
  rename,
  theme,
  changeTheme,
  section,
  choose,
  create,
  selected,
  select,
  fee,
  setFee,
}: Props) {
  const [name, setName] = useState(space)
  const agent = agents.find((a) => a.id === selected) ?? agents[0]
  return (
    <div className="settings">
      <nav>
        {sections.map((s, i) => {
          const Icon = icons[i]
          return (
            <button key={s} className={section === s ? 'chosen' : ''} onClick={() => choose(s)}>
              <Icon size={19} />
              {s}
            </button>
          )
        })}
      </nav>
      <div className="prefs-scroll">
        <div className="prefs">
          <h1>{section}</h1>
          {section === 'Space' && (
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
              <h3>Version history</h3>
              <p>
                Automatic checkpoints keep your work together. This preview uses example history and
                doesn’t access your files.
              </p>
              <h3>Git integration</h3>
              <p>
                Not connected. In the full app, your token will determine what agents can access, push
                and merge. No credentials are collected here.
              </p>
            </>
          )}
          {section === 'Agents' && (
            <>
              <p>Choose an agent to customize how they look and work.</p>
              <div className="agent-picks">
                {agents.map((a) => (
                  <button
                    key={a.id}
                    className={a.id === agent.id ? 'chosen' : ''}
                    onClick={() => select(a.id)}
                  >
                    <Avatar agent={a} size={27} />
                    {a.name}
                  </button>
                ))}
                <button onClick={create}>
                  <PlusIcon />
                  Add agent
                </button>
              </div>
              <AgentEditor key={agent.id} agent={agent} update={update} />
            </>
          )}
          {section === 'Appearance' && (
            <>
              <p>Choose how Polvo looks on this device.</p>
              <div className="theme-grid">
                {(['light', 'dark', 'system'] as const).map((v, i) => {
                  const Icon = [SunIcon, MoonIcon, MonitorIcon][i]
                  return (
                    <button
                      key={v}
                      className={theme === v ? 'chosen' : ''}
                      onClick={() => changeTheme(v)}
                    >
                      <Icon size={26} />
                      {v}
                      {theme === v && <CheckIcon />}
                    </button>
                  )
                })}
              </div>
            </>
          )}
          {section === 'Providers' && (
            <>
              <p>Example accounts in this space. No live connections.</p>
              <h3>ChatGPT Plus</h3>
              <label>
                Monthly subscription fee (USD)
                <input
                  type="number"
                  min="0"
                  max="9999"
                  step="0.01"
                  value={fee}
                  onChange={(e) => setFee(Math.min(9999, Math.max(0, e.target.valueAsNumber || 0)))}
                />
              </label>
              <p>This amount is included once in Overview.</p>
              <h3>Harnesses</h3>
              <p>Crab · Claude Code · Antigravity</p>
            </>
          )}
        </div>
      </div>
    </div>
  )
}
function AgentEditor({ agent, update }: { agent: Agent; update: (a: Agent) => void }) {
  const [draft, setDraft] = useState(agent)
  const patch = (changes: Partial<Agent>) => setDraft({ ...draft, ...changes })
  const changed = JSON.stringify(agent) !== JSON.stringify(draft)
  return (
    <form
      onSubmit={(e) => {
        e.preventDefault()
        if (draft.name.trim()) update(draft)
      }}
    >
      <div className="identity">
        <Avatar agent={draft} size={90} />
        <div className="swatches">
          {colors.map((c) => (
            <button
              key={c}
              type="button"
              title={c}
              style={{ background: c }}
              onClick={() => patch({ color: c })}
            >
              {draft.color === c && <CheckIcon weight="bold" />}
            </button>
          ))}
        </div>
      </div>
      <label>
        Character shape
        <select
          value={shapeOf(draft)}
          onChange={(e) => patch({ shape: e.target.value as SilhouetteShapeId })}
        >
          {SILHOUETTE_SHAPES.map((shape) => (
            <option key={shape} value={shape}>
              {SILHOUETTE_SHAPE_TABLE[shape].name}
            </option>
          ))}
        </select>
      </label>
      <div className="form-row">
        <label>
          Name
          <input value={draft.name} onChange={(e) => patch({ name: e.target.value })} />
        </label>
        <label>
          Role
          <input
            disabled={agent.id === 'polvo'}
            value={draft.role}
            onChange={(e) => patch({ role: e.target.value })}
          />
        </label>
      </div>
      <label>
        Default model
        <select value={draft.model} onChange={(e) => patch({ model: e.target.value })}>
          {models.map((m) => (
            <option key={m}>{m}</option>
          ))}
        </select>
      </label>
      <label>
        Personality · SOUL.md
        <textarea rows={5} value={draft.soul} onChange={(e) => patch({ soul: e.target.value })} />
      </label>
      {agent.id === 'polvo' && (
        <p>Polvo’s workspace operations stay built in, even when you change its personality.</p>
      )}
      <button className="primary" disabled={!draft.name.trim() || !changed}>
        Save changes
      </button>
    </form>
  )
}
