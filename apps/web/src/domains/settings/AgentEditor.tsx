import { useContext, useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { ArrowUpRightIcon } from '@phosphor-icons/react'
import { PolvoApiError } from '../../api'
import { team, type Agent, type Doc, type Membership, type Open } from '../../shared/model'
import { MarkdownEditor, Sheet } from '../../shared/Preferences'
import { SearchSelect } from '../../ui/SearchSelect'
import { Identity } from '../agents/Identity'
import { BackendContext } from '../backend/BackendProvider'
import type { Skill } from '../skills/skill'
import { AgentGrants } from './AgentGrants'
import { AgentModels } from './AgentModels'
import type { Section } from './Settings'
import { accessWith, editsKey, noEdits, unsaved, withEdits, type Edits, type Tick } from './unsavedEdits'
import { Button } from '../../ui/Button'

const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b)

/** What a save sent: the agent as it should be now, and the edits that made it so. */
type Sent = { agent: Agent; edits: Edits }

/** The edits that no save has sent. */
function unsent(edits: Edits, sent?: Sent): Edits {
  if (!sent) return edits
  const fields = Object.entries(edits.fields).filter(([field, value]) => !same(value, sent.agent[field as keyof Agent]))
  const ticks = edits.ticks.filter((t) => !sent.edits.ticks.includes(t))
  return fields.length || ticks.length ? { fields: Object.fromEntries(fields), ticks } : noEdits
}

type Props = {
  agents: Agent[]
  agent: Agent
  /** False when only the name of the agent is known. Nothing can be saved then: an edit starts from what the agent has. */
  loaded: boolean
  update: (agent: Agent, ticks: Tick[]) => Promise<boolean>
  deleteAgent: (id: string) => Promise<void>
  openChat: (thread: string) => void
  /** Shows a failure for which the editor is no longer there. */
  fail: (message: string) => void
  open: Open
  current: string
  choose: (section: Section) => void
  skills: Skill[]
  files: Doc[]
  addSkill: (skill: Skill) => void
  spaces: Membership[]
}

export function AgentEditor(props: Props) {
  const { loaded, update, deleteAgent, openChat, fail, open, current, choose, skills, files, addSkill } = props
  // What was loaded last. A later read can fail and leave only names: the editor stays on this, so what is typed is
  // kept, and nothing is saved until a read succeeds.
  const last = useRef<Pick<Props, 'agents' | 'agent' | 'spaces'>>(undefined)
  if (loaded) last.current = { agents: props.agents, agent: props.agent, spaces: props.spaces }
  const { agents, agent, spaces } = last.current ?? props
  const key = editsKey(current, agent.id)
  const [edits, setEdits] = useState<Edits>(() => unsaved.get(key) ?? noEdits)
  const draft = withEdits(agent, edits)
  const access = accessWith(spaces, edits.ticks)
  /** The name that was saved last, until the next edit. */
  const [saved, setSaved] = useState<string>()
  // Another space can still wait for a change that this one has.
  const [failed, setFailed] = useState(false)
  // One at a time: a rename gives the agent another id, and a second save would ask for the old one.
  const [saving, setSaving] = useState<Tick[]>()
  // What the last save sent, until the saved agent is there to compare with.
  const [sent, setSent] = useState<Sent>()
  // A save that could not be read back stays on screen, but it is saved.
  const pending = unsent(edits, sent)
  const wanted = withEdits(agent, pending)
  const wantedAccess = accessWith(spaces, pending.ticks)
  // Remounts the personality editor, which reads its value only once.
  const [reset, setReset] = useState(0)
  const isMain = agent.id === agents[0].id
  // While it saves, an edit that equals the old agent can be an undo of what was sent.
  const changed =
    !!saving ||
    (!loaded && pending !== noEdits) ||
    [...Object.keys(pending.fields), ...pending.ticks.map((t) => t.grant)].some(
      (name) => !same(wanted[name as keyof Agent], agent[name as keyof Agent]),
    ) ||
    spaces.some((s) => s.assigned !== wantedAccess.includes(s.id))
  // The saved agent now has every edit, so it is followed again.
  if (!changed && !sent && edits !== noEdits) setEdits(noEdits)
  if (loaded && sent) {
    setSent(undefined)
    // What changed while it was saving is still to be saved.
    setEdits((e) => unsent(e, sent))
  }
  const [soul, setSoul] = useState(agent.soul)
  if (soul !== agent.soul) {
    setSoul(agent.soul)
    if (edits.fields.soul === undefined) setReset(reset + 1)
  }
  useEffect(() => {
    if (changed) unsaved.set(key, pending)
    else unsaved.delete(key)
  }, [key, changed, pending])
  const patch = (fields: Partial<Agent>) => {
    setSaved(undefined)
    setEdits((e) => ({ ...e, fields: { ...e.fields, ...fields } }))
  }
  const tick = (
    grant: Tick['grant'],
    id: string,
    on = !(grant === 'spaces' ? access : draft[grant])?.includes(id),
  ) => {
    setSaved(undefined)
    setEdits((e) => {
      const others = e.ticks.filter((t) => t.grant !== grant || t.id !== id)
      // Back to what the agent has is no edit, unless the running save is about to change that.
      const has = grant === 'spaces' ? accessWith(spaces, []) : agent[grant]
      const sending = saving?.some((t) => t.grant === grant && t.id === id)
      const undone = !sending && on === !!has?.includes(id)
      return { ...e, ticks: undone ? others : [...others, { grant, id, on }] }
    })
  }
  const cancel = () => {
    // What was sent and not read back yet stays: without it the fields would show their old values, to type on.
    setEdits(sent?.edits ?? noEdits)
    setReset(reset + 1)
  }
  const save = () => {
    if (!loaded || saving || !draft.name.trim()) return
    const name = draft.name.trim()
    if (name !== draft.name) patch({ name })
    // The saved agent is what the server answers, even where it differs from the draft.
    const next = { ...draft, name }
    setSaving(edits.ticks)
    void update(next, edits.ticks).then((ok) => {
      setSaving(undefined)
      setFailed(!ok)
      if (!ok) return
      const fields = 'name' in edits.fields ? { ...edits.fields, name } : edits.fields
      setSent({ agent: next, edits: { fields, ticks: edits.ticks } })
      setSaved(name)
    })
  }
  // True from a press of Try again until the settings are there.
  const retried = useRef(false)
  const editor = useRef<HTMLDivElement>(null)
  useLayoutEffect(() => {
    if (!loaded || !retried.current) return
    retried.current = false
    // The button that was pressed is gone.
    if (document.activeElement === document.body) editor.current?.focus({ preventScroll: true })
  }, [loaded])
  const retry = () => (retried.current = true)
  return (
    <>
      {!last.current && <NotLoaded name={agent.name} retry={retry} />}
      {/* Hidden and not gone: a save goes on, and so does a skill that is being written. */}
      <div
        ref={editor}
        tabIndex={-1}
        className="agent-editor"
        hidden={!last.current}
        onKeyDown={(e) => {
          if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 's') {
            e.preventDefault()
            save()
          }
        }}
      >
        <Identity agent={draft} patch={patch} />
        {loaded && (
          <SpaceAccess
            spaces={spaces}
            current={current}
            access={access}
            toggle={(id) => tick('spaces', id)}
          />
        )}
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
          loaded={loaded}
          draft={draft}
          tick={tick}
          changed={changed}
          spaceId={current}
          skills={skills}
          files={files}
          addSkill={addSkill}
          open={open}
          choose={choose}
        />
        <DeleteAgent
          agent={agent}
          isMain={isMain}
          deleteAgent={deleteAgent}
          openChat={openChat}
          fail={fail}
        />
        <SaveFooter
          agent={agent}
          draft={draft}
          changed={changed}
          saved={saved}
          saving={!!saving}
          failed={failed}
          cancel={cancel}
          save={save}
          notice={!loaded && last.current && <NotLoaded name={agent.name} retry={retry} below />}
        />
      </div>
    </>
  )
}

/** Stands where the settings of the agent will be, or `below` those that were loaded before. */
function NotLoaded({ name, retry, below }: { name: string; retry: () => void; below?: boolean }) {
  const { detailError, refresh } = useContext(BackendContext)
  const [trying, setTrying] = useState(false)
  if (!detailError)
    return (
      <p className={below ? 'agent-stale' : 'agent-editor'} role="status">
        Loading the settings of {name}…
      </p>
    )
  return (
    <div className={below ? 'agent-stale pref-warning' : 'agent-editor pref-empty'} role="alert">
      <span>The settings of {name} did not load.</span>
      <Button
        variant="quiet"
        onClick={() => {
          retry()
          setTrying(true)
          void refresh().finally(() => setTrying(false))
        }}
      >
        {trying ? 'Loading…' : 'Try again'}
      </Button>
    </div>
  )
}

function SpaceAccess({
  spaces,
  current,
  access,
  toggle,
}: {
  spaces: Membership[]
  current: string
  access: string[]
  toggle: (id: string) => void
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
        change={toggle}
      />
      <p>
        Identity and personality are shared. Chats, models, skills, projects and credentials stay
        separate in each space.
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
  openChat,
  fail,
}: {
  agent: Agent
  isMain: boolean
  deleteAgent: (id: string) => Promise<void>
  openChat: (thread: string) => void
  fail: (message: string) => void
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
      {!isMain && (
        <ConfirmDelete
          agent={agent}
          deleteAgent={deleteAgent}
          openChat={openChat}
          fail={fail}
          shown={confirming}
          show={() => confirm(true)}
          close={() => confirm(false)}
        />
      )}
    </>
  )
}

function ConfirmDelete({
  agent,
  deleteAgent,
  openChat,
  fail,
  shown,
  show,
  close,
}: {
  agent: Agent
  deleteAgent: (id: string) => Promise<void>
  openChat: (thread: string) => void
  fail: (message: string) => void
  shown: boolean
  show: () => void
  close: () => void
}) {
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  // The chat where what keeps the agent can be stopped.
  const [chat, setChat] = useState('')
  // False once another agent or another page is shown.
  const here = useRef(true)
  useEffect(() => {
    here.current = true
    return () => {
      here.current = false
    }
  }, [])

  async function remove() {
    setBusy(true)
    setError('')
    try {
      await deleteAgent(agent.id)
      close()
    } catch (err) {
      const refused = err instanceof PolvoApiError ? err.mapped : undefined
      // In words of the page, which knows the name of the agent.
      const why = {
        agent_busy: `${agent.name} is working. Delete it when it is done.`,
        workflow_run_active: `${agent.name} is needed by a workflow that is still running. Stop the workflow first.`,
      }[refused?.code ?? '']
      if (!here.current) {
        const said = err instanceof Error ? err.message : ''
        fail(why ?? `Could not delete ${agent.name}. ${said}`.trim())
        return
      }
      setChat((why && refused?.threadId) || '')
      setError(why ?? (err instanceof Error ? err.message : 'Could not delete the agent.'))
      setBusy(false)
      // Also when it was closed in the meantime: nothing else says why the agent is still there.
      show()
    }
  }

  // The next time it asks again, without what was said the last time.
  function dismiss() {
    setError('')
    setChat('')
    close()
  }

  if (!shown) return null
  return (
    <Sheet title={`Delete ${agent.name}?`} close={dismiss}>
      <div className="stack">
        <p>
          This removes the agent and its assignments from this space and closes its chats. Shared skills
          and credentials are kept. This cannot be undone.
        </p>
        {error && (
          <p className="pv-error" role="alert">
            {error}
          </p>
        )}
        <footer className="pref-actions">
          <Button variant="quiet" onClick={dismiss}>
            Cancel
          </Button>
          {chat ? (
            <Button
              variant="primary"
              onClick={() => {
                dismiss()
                openChat(chat)
              }}
            >
              Open conversation
            </Button>
          ) : (
            <Button variant="danger" disabled={busy} onClick={() => void remove()}>
              Delete agent
            </Button>
          )}
        </footer>
      </div>
    </Sheet>
  )
}

function SaveFooter({
  agent,
  draft,
  changed,
  saved,
  saving,
  failed,
  cancel,
  save,
  notice,
}: {
  /** Why nothing can be saved, when the settings could not be read again. */
  notice: ReactNode
  agent: Agent
  draft: Agent
  changed: boolean
  saved?: string
  saving: boolean
  failed: boolean
  cancel: () => void
  save: () => void
}) {
  const [confirming, confirm] = useState(false)
  const harnessChanged = (draft.harness ?? 'crab') !== (agent.harness ?? 'crab')
  return (
    <footer className="agent-save pref-actions">
      {notice}
      {saved && !changed && (
        <small role="status">
          {agent.name.startsWith(`${saved} `)
            ? `Saved as ${agent.name}. The name ${saved} is not free here.`
            : 'Saved'}
        </small>
      )}
      {changed && (
        <>
          <small>Unsaved changes</small>
          <span className="spacer" />
          {/* What is being sent cannot be taken back. */}
          <Button variant="quiet" disabled={saving} onClick={cancel}>
            Cancel
          </Button>
        </>
      )}
      <Button
        variant="primary"
        disabled={!!notice || saving || !(changed || failed) || !draft.name.trim()}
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
