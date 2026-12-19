import { useState } from 'react'
import type { Agent } from '../../shared/model'
import type { Membership } from '../../shared/agentSpaces'
import { Sheet } from '../../shared/Preferences'

export function AgentEditorSaveFooter({
  agent,
  draft,
  changed,
  reset,
  refresh,
  spaces,
  setDraft,
  setAccess,
  save,
}: {
  agent: Agent
  draft: Agent
  changed: boolean
  reset: number
  refresh: (n: number) => void
  spaces: Membership[]
  setDraft: (a: Agent) => void
  setAccess: (ids: string[]) => void
  save: () => void
}) {
  const [confirm, setConfirm] = useState(false)
  const harnessChanged = (draft.harness ?? 'crab') !== (agent.harness ?? 'crab')
  const requestSave = () => {
    if (harnessChanged) setConfirm(true)
    else save()
  }
  return (
    <footer className="agent-save pref-actions">
      {changed && (
        <>
          <small>Unsaved changes</small>
          <span className="spacer" />
          <button
            className="quiet"
            onClick={() => {
              setDraft(agent)
              setAccess(spaces.filter((s) => s.assigned).map((s) => s.id))
              refresh(reset + 1)
            }}
          >
            Cancel
          </button>
        </>
      )}
      <button className="primary" disabled={!changed || !draft.name.trim()} onClick={requestSave}>
        Save changes
      </button>
      {confirm && (
        <Sheet title="Switch harness?" close={() => setConfirm(false)}>
          <div className="pref-stack">
            <p>
              {agent.name} will continue from a summary. Visible history stays, and some context may be
              lost.
            </p>
            <div className="pref-actions">
              <button className="quiet" onClick={() => setConfirm(false)}>
                Cancel
              </button>
              <button
                className="primary"
                onClick={() => {
                  setConfirm(false)
                  save()
                }}
              >
                Switch harness
              </button>
            </div>
          </div>
        </Sheet>
      )}
    </footer>
  )
}
