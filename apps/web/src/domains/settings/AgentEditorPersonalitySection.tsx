import { ArrowUpRightIcon } from '@phosphor-icons/react'
import type { Agent, Open } from '../../shared/model'
import { MarkdownEditor } from '../../shared/Preferences'

export function AgentEditorPersonalitySection({
  agent,
  draft,
  patch,
  isMain,
  defaultSoul,
  reset,
  refresh,
  changed,
  soul,
  open,
}: {
  agent: Agent
  draft: Agent
  patch: (p: Partial<Agent>) => void
  isMain: boolean
  defaultSoul?: string
  reset: number
  refresh: (n: number) => void
  changed: boolean
  soul: string
  open: Open
}) {
  return (
    <section className="pref-group">
      <div className="pref-heading">
        <h3>Personality</h3>
        <span className="spacer" />
        {defaultSoul && draft.soul !== defaultSoul && (
          <button
            className="pref-link"
            onClick={() => {
              patch({ soul: defaultSoul })
              refresh(reset + 1)
            }}
          >
            Restore default
          </button>
        )}
        <button
          className="pref-link"
          disabled={changed}
          title={changed ? 'Save changes first' : soul}
          onClick={() => open({ kind: 'file', id: soul }, false, true)}
        >
          SOUL.md <ArrowUpRightIcon />
        </button>
      </div>
      <MarkdownEditor key={reset} value={draft.soul} label="Personality" change={(soul) => patch({ soul })} />
      {isMain && (
        <p>
          The main agent coordinates the team. Its built-in workspace operations stay available regardless of its
          personality.
        </p>
      )}
    </section>
  )
}