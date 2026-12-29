import { ArrowUpRightIcon } from '@phosphor-icons/react'
import type { Agent } from '../../shared/model'
import { ModelContext, ModelPicker, sessionMode, type Account } from '../credentials/Models'
import {
  catalog,
  fallbackFromSelection,
  harnessForAccount,
  selectionForAgent,
} from '../credentials/modelCatalog'
import { useContext } from 'react'
import type { Section } from './Settings'
import { Button } from '../../ui/Button'

type Fallback = NonNullable<Agent['fallbacks']>[number]

export function AgentModels({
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
  const { accounts, defaultModel } = useContext(ModelContext)
  const selection = selectionForAgent(draft, defaultModel)
  const fallbacks = draft.fallbacks ?? []
  const applyPrimary = (next: typeof selection) => {
    const account = accounts.find((item) => item.id === next.account)
    const harness = next.useDefault ? 'crab' : harnessForAccount(account)
    patch({ ...next, harness })
  }
  return (
    <section className="stack pref-group">
      <div className="pref-heading">
        <h3>Default model</h3>
        <Button
          variant="link"
          disabled={changed}
          title={changed ? 'Save changes first' : 'Manage providers'}
          onClick={() => choose('Credentials')}
        >
          Manage providers <ArrowUpRightIcon />
        </Button>
      </div>
      <ModelPicker
        scope="agent"
        allowDefault
        value={selection}
        agentName={agent.name}
        change={applyPrimary}
      />
      {fallbacks.map((fallback, index) => (
        <FallbackRow
          key={`${fallback.account ?? 'none'}:${fallback.model}:${index}`}
          fallback={fallback}
          onChange={(next) =>
            patch({
              fallbacks: fallbacks.map((item, itemIndex) => (itemIndex === index ? next : item)),
            })
          }
          onRemove={() => patch({ fallbacks: fallbacks.filter((_, itemIndex) => itemIndex !== index) })}
        />
      ))}
      {fallbacks.length < 2 && (
        <Button
          variant="link"
          onClick={() =>
            patch({ fallbacks: [...fallbacks, nextFallback(accounts, selection, fallbacks)] })
          }
        >
          + add a fallback model
        </Button>
      )}
      {sessionMode(selectionForAgent(agent, defaultModel), accounts) !== sessionMode(selection, accounts) && (
        <p className="pref-warning">
          Saving switches all of {agent.name}’s conversations to a summary. Some context may be lost.
        </p>
      )}
      <p className="pref-note">
        Search any configured model. If a limit is hit, or the model fails three times after retries,
        Polvo continues with the next fallback.
        {[draft, ...fallbacks].some(({ harness }) => harness === 'antigravity') &&
          ' Antigravity is not supported for now in chats with messages from outside, or for schedules and finished tasks.'}
      </p>
    </section>
  )
}

function FallbackRow({
  fallback,
  onChange,
  onRemove,
}: {
  fallback: Fallback
  onChange: (next: Fallback) => void
  onRemove: () => void
}) {
  const { accounts } = useContext(ModelContext)
  return (
    <div className="stack">
      <ModelPicker
        scope="agent"
        label="Fallback model"
        value={{ account: fallback.account, model: fallback.model }}
        change={(next) => onChange(fallbackFromSelection(next, accounts))}
      />
      <Button variant="link" onClick={onRemove}>
        Remove fallback
      </Button>
    </div>
  )
}

function nextFallback(
  accounts: Account[],
  primary: { account?: string; model: string },
  fallbacks: Fallback[],
): Fallback {
  const used = new Set([
    `${primary.account ?? ''}:${primary.model}`,
    ...fallbacks.map((item) => `${item.account ?? ''}:${item.model}`),
  ])
  for (const account of accounts) {
    for (const model of catalog(account)) {
      if (!used.has(`${account.id}:${model.id}`)) {
        return { model: model.id, account: account.id, harness: harnessForAccount(account) }
      }
    }
  }
  return { model: primary.model, account: primary.account, harness: 'crab' }
}
