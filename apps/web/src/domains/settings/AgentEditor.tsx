import { useState, type ReactNode } from 'react'
import { ArrowUpRightIcon } from '@phosphor-icons/react'
import { team, type Agent, type Doc, type Membership, type Open } from '../../shared/model'
import { MarkdownEditor, Sheet } from '../../shared/Preferences'
import { SearchSelect } from '../../ui/SearchSelect'
import { Identity } from '../agents/Identity'
import type { Skill } from '../skills/skill'
import { AgentGrants } from './AgentGrants'
import { AgentModels } from './AgentModels'
import type { Section } from './Settings'
import { Button } from '../../ui/Button'

export function AgentEditor({
  agents,
  agent,
  update,
  deleteAgent,
  open,
  current,
  choose,
  skills,
  files,
  addSkill,
  spaces,
  extra,
}: {
  agents: Agent[]
  agent: Agent
  update: (agent: Agent, access?: string[]) => void
  deleteAgent: (id: string) => void
  open: Open
  current: string
  choose: (section: Section) => void
  skills: Skill[]
  files: Doc[]
  addSkill: (skill: Skill) => void
  spaces: Membership[]
  /** More sections of the page that hosts the editor, shown above "Delete agent". */
  extra?: ReactNode
}) {
  const assigned = () => spaces.filter((s) => s.assigned).map((s) => s.id)
  const [draft, setDraft] = useState(agent)
  const [requested, setAccess] = useState(assigned)
  // Remounts the personality editor, which reads its value only once.
  const [reset, setReset] = useState(0)
  const isMain = agent.id === agents[0].id
  const access = spaces.filter((s) => s.main || requested.includes(s.id)).map((s) => s.id)
  const changed =
    JSON.stringify(agent) !== JSON.stringify(draft) ||
    spaces.some((s) => s.assigned !== access.includes(s.id))
  const patch = (p: Partial<Agent>) => setDraft((a) => ({ ...a, ...p }))
  const save = () => {
    if (!draft.name.trim() || !access.length) return
    const next = { ...draft, name: draft.name.trim() }
    update(next, access)
    setDraft(next)
  }
  return (
    <div
      className="agent-editor"
      onKeyDown={(e) => {
        if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
          e.preventDefault()
          save()
        }
      }}
    >
      <Identity agent={draft} patch={patch} />
      <SpaceAccess spaces={spaces} current={current} access={access} setAccess={setAccess} />
      <AgentModels agent={agent} draft={draft} patch={patch} changed={changed} choose={choose} />
      <Personality
        key={reset}
        draft={draft}
        patch={patch}
        isMain={isMain}
        changed={changed}
        restore={(soul) => {
          patch({ soul })
          setReset(reset + 1)
        }}
        open={open}
      />
      <AgentGrants
        agent={agent}
        agents={agents}
        draft={draft}
        patch={patch}
        changed={changed}
        spaceId={current}
        skills={skills}
        files={files}
        addSkill={addSkill}
        open={open}
      />
      {extra}
      <DeleteAgent agent={agent} isMain={isMain} deleteAgent={deleteAgent} />
      <SaveFooter
        agent={agent}
        draft={draft}
        changed={changed}
        cancel={() => {
          setDraft(agent)
          setAccess(assigned)
          setReset(reset + 1)
        }}
        save={save}
      />
    </div>
  )
}

function SpaceAccess({
  spaces,
  current,
  access,
  setAccess,
}: {
  spaces: Membership[]
  current: string
  access: string[]
  setAccess: (ids: string[]) => void
}) {
  return (
    <section className="stack pref-group">
      <h3>Space access</h3>
      <SearchSelect
        label="Space access"
        placeholder="Search spaces…"
        value={access}
        options={spaces.map((s) => ({
          value: s.id,
          label: s.name,
          disabled: s.main || (access.length === 1 && access.includes(s.id)),
          hint: [s.id === current ? 'Current' : '', s.main ? 'Main agent' : ''].filter(Boolean).join(' · '),
        }))}
        change={(id) => setAccess(access.includes(id) ? access.filter((x) => x !== id) : [...access, id])}
      />
      <p>
        Identity and personality are shared. Chats, models, skills and credentials stay separate in each
        space.
      </p>
      {!access.includes(current) && (
        <p className="pref-warning">
          Saving will remove this agent from the current space and close its chats here.
        </p>
      )}
    </section>
  )
}

function Personality({
  draft,
  patch,
  isMain,
  changed,
  restore,
  open,
}: {
  draft: Agent
  patch: (p: Partial<Agent>) => void
  isMain: boolean
  changed: boolean
  restore: (soul: string) => void
  open: Open
}) {
  const defaultSoul = team.find((a) => a.id === draft.id)?.soul
  const path = `agents/${draft.id}/SOUL.md`
  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <h3>Personality</h3>
        <span className="spacer" />
        {defaultSoul && draft.soul !== defaultSoul && (
          <Button variant="link" onClick={() => restore(defaultSoul)}>
            Restore default
          </Button>
        )}
        <Button
          variant="link"
          disabled={changed}
          title={changed ? 'Save changes first' : path}
          onClick={() => open({ kind: 'file', id: path })}
        >
          SOUL.md <ArrowUpRightIcon />
        </Button>
      </div>
      <MarkdownEditor value={draft.soul} label="Personality" change={(soul) => patch({ soul })} />
      {isMain && (
        <p>
          The main agent coordinates the team. Its built-in workspace operations stay available regardless of
          its personality.
        </p>
      )}
    </section>
  )
}

function DeleteAgent({
  agent,
  isMain,
  deleteAgent,
}: {
  agent: Agent
  isMain: boolean
  deleteAgent: (id: string) => void
}) {
  const [confirming, confirm] = useState(false)
  return (
    <>
      <section className="stack pref-group">
        <div className="pref-heading">
          <p>
            {isMain
              ? 'Choose another main agent before deleting this one.'
              : `Remove ${agent.name} from this space.`}
          </p>
          <Button variant="danger" disabled={isMain} onClick={() => confirm(true)}>
            Delete agent
          </Button>
        </div>
      </section>
      {confirming && !isMain && (
        <Sheet title={`Delete ${agent.name}?`} close={() => confirm(false)}>
          <div className="stack">
            <p>
              This removes the agent and its assignments from this space and closes its chats. Shared skills
              and credentials are kept. This cannot be undone.
            </p>
            <footer className="pref-actions">
              <Button variant="quiet" onClick={() => confirm(false)}>
                Cancel
              </Button>
              <Button
                variant="danger"
                onClick={() => {
                  confirm(false)
                  deleteAgent(agent.id)
                }}
              >
                Delete agent
              </Button>
            </footer>
          </div>
        </Sheet>
      )}
    </>
  )
}

function SaveFooter({
  agent,
  draft,
  changed,
  cancel,
  save,
}: {
  agent: Agent
  draft: Agent
  changed: boolean
  cancel: () => void
  save: () => void
}) {
  const [confirming, confirm] = useState(false)
  const harnessChanged = (draft.harness ?? 'crab') !== (agent.harness ?? 'crab')
  return (
    <footer className="agent-save pref-actions">
      {changed && (
        <>
          <small>Unsaved changes</small>
          <span className="spacer" />
          <Button variant="quiet" onClick={cancel}>
            Cancel
          </Button>
        </>
      )}
      <Button
        variant="primary"
        disabled={!changed || !draft.name.trim()}
        onClick={() => (harnessChanged ? confirm(true) : save())}
      >
        Save changes
      </Button>
      {confirming && (
        <Sheet title="Switch harness?" close={() => confirm(false)}>
          <div className="stack">
            <p>
              {agent.name} will continue from a summary. Visible history stays, and some context may be lost.
            </p>
            <div className="pref-actions">
              <Button variant="quiet" onClick={() => confirm(false)}>
                Cancel
              </Button>
              <Button
                variant="primary"
                onClick={() => {
                  confirm(false)
                  save()
                }}
              >
                Switch harness
              </Button>
            </div>
          </div>
        </Sheet>
      )}
    </footer>
  )
}
