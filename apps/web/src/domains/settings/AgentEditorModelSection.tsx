import { ArrowUpRightIcon } from '@phosphor-icons/react'
import type { Agent } from '../../shared/model'
import { ModelContext, ModelPicker, sessionMode } from '../credentials/Models'
import { useContext } from 'react'
import type { Section } from './Settings'

export function AgentEditorModelSection({
  agent,
  draft,
  patch,
  changed,
  choose,
}: {
  agent: Agent
  draft: Agent
  patch: (p: Partial<Agent>) => void
  changed: boolean
  choose: (v: Section) => void
}) {
  const { accounts } = useContext(ModelContext)
  return (
    <section className="pref-group">
      <div className="pref-heading">
        <h3>Default model</h3>
        <button
          className="pref-link"
          disabled={changed}
          title={changed ? 'Save changes first' : 'Manage providers'}
          onClick={() => choose('Credentials')}
        >
          Manage providers <ArrowUpRightIcon />
        </button>
      </div>
      <label className="pref-field">
        Harness
        <select
          value={draft.harness ?? 'crab'}
          onChange={(e) =>
            patch({
              harness: e.target.value,
              handoff: (agent.harness ?? 'crab') === e.target.value ? agent.handoff : Date.now(),
            })
          }
        >
          <option value="crab">Crab</option>
          <option value="claude">Claude Code</option>
          <option value="antigravity">Antigravity</option>
        </select>
      </label>
      <ModelPicker
        scope="agent"
        allowDefault
        value={draft}
        agentName={agent.name}
        change={(selection) =>
          patch({
            ...selection,
            handoff:
              sessionMode(agent, accounts) === sessionMode(selection, accounts)
                ? agent.handoff
                : Date.now(),
          })
        }
      />
      {draft.handoff !== agent.handoff && (
        <p className="pref-warning">
          Saving switches all of {agent.name}’s conversations to a summary. Some context may be lost.
        </p>
      )}
      {(draft.harness ?? 'crab') !== 'crab' && (
        <p className="pref-note">
          Vendor harnesses run inside the sandbox. The pinned adapter must be installed in the guest
          before a turn can start.
        </p>
      )}
    </section>
  )
}