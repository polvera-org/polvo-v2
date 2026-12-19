import type { Agent } from '../../shared/model'
import { Sheet } from '../../shared/Preferences'

export function AgentEditorDeleteSection({
  agent,
  isMain,
  confirming,
  confirmDelete,
  deleteAgent,
}: {
  agent: Agent
  isMain: boolean
  confirming: boolean
  confirmDelete: (v: boolean) => void
  deleteAgent: (id: string) => void
}) {
  return (
  <>
      <section className="pref-group">
        <div className="pref-heading">
          <p>
            {isMain
              ? 'Choose another main agent before deleting this one.'
              : `Remove ${agent.name} from this space.`}
          </p>
          <button className="danger" disabled={isMain} onClick={() => confirmDelete(true)}>
            Delete agent
          </button>
        </div>
      </section>
      {confirming && !isMain && (
        <Sheet title={`Delete ${agent.name}?`} close={() => confirmDelete(false)}>
          <div className="pref-stack">
            <p>
              This removes the agent and its assignments from this space and closes its chats. Shared skills and
              credentials are kept. This cannot be undone.
            </p>
            <footer className="pref-actions">
              <button className="quiet" onClick={() => confirmDelete(false)}>
                Cancel
              </button>
              <button className="danger" onClick={() => deleteAgent(agent.id)}>
                Delete agent
              </button>
            </footer>
          </div>
        </Sheet>
      )}
    </>
  )
}