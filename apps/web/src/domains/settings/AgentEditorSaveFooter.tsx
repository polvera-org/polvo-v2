import type { Agent } from '../../shared/model'
import type { Membership } from '../../shared/agentSpaces'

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
      <button className="primary" disabled={!changed || !draft.name.trim()} onClick={save}>
        Save changes
      </button>
    </footer>
  )
}