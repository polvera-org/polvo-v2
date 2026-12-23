import { createContext, useContext, useState } from 'react'
import { SearchSelect, type Choice } from '../../ui/SearchSelect'
import { WarningIcon } from '@phosphor-icons/react'
import { Actions, Sheet } from '../../shared/Preferences'
import {
  accountMatchesHarness,
  catalog,
  labelForModel,
  normalizeHarness,
} from './modelCatalog'

export type Provider =
  | 'ChatGPT'
  | 'Claude'
  | 'Google'
  | 'OpenCode Go'
  | 'SubQ'
  | 'OpenRouter'
  | 'OpenAI'
  | 'Anthropic'
export type Account = {
  id: string
  name: string
  provider: Provider
  fee: number
  day: number
  billingSpace: string
  /** The model ids an API account offers; a coding-agent login's come from `catalog`. */
  models: string[]
}
export type Selection = { account?: string; model: string; useDefault?: boolean }
/** `noModel`: nothing can answer yet, so the chat says so and `connect` opens Settings › Credentials. */
export const ModelContext = createContext<{
  accounts: Account[]
  defaultModel: Selection
  noModel: boolean
  connect: () => void
}>({
  accounts: [],
  defaultModel: { model: '' },
  noModel: false,
  connect: () => {},
})
export function harness(provider?: Provider) {
  switch (provider) {
    case 'ChatGPT':
      return 'ChatGPT Subscription'
    case 'Claude':
      return 'Claude Code'
    case 'Google':
      return 'Antigravity'
    default:
      return 'Crab'
  }
}
export const routeId = (s: Selection) => `${s.account ?? 'crab'}:${s.model}`
export function sessionMode(s: Selection, accounts: Account[]) {
  const account = accounts.find((a) => a.id === s.account)
  return account
    ? harness(account.provider)
    : s.account && s.account !== 'crab'
      ? 'Disconnected account'
      : 'Crab'
}

function modelRoutes(accounts: Account[], agentHarness?: string) {
  const kind = agentHarness ? normalizeHarness(agentHarness) : undefined
  return accounts
    .filter((account) => !kind || accountMatchesHarness(account.provider, kind))
    .map((account) => ({
      id: account.id,
      title: `${harness(account.provider)} · ${account.provider} · ${account.name}`,
      models: catalog(account),
    }))
}

export function ModelPicker({
  value,
  change,
  scope,
  agentName,
  allowDefault = false,
  agentHarness,
  label,
}: {
  value: Selection
  change: (v: Selection) => void
  scope: 'agent' | 'space' | 'chat'
  agentName?: string
  allowDefault?: boolean
  agentHarness?: string
  label?: string
}) {
  const { accounts, defaultModel } = useContext(ModelContext)
  const [pending, setPending] = useState<Selection>()
  const routes = modelRoutes(accounts, agentHarness ?? (scope === 'space' ? 'crab' : undefined))
  const choices = routes.flatMap((route) =>
    route.models.map((model) => ({ account: route.id, model: model.id, useDefault: false })),
  )
  const selected = allowDefault && value.useDefault ? 'default' : routeId(value)
  const describe = (s: Selection) => sessionMode(s, accounts)
  const missing = !choices.some((choice) => routeId(choice) === routeId(value))
  const connected = routes.some((route) => route.id === value.account)
  const options: Choice<string>[] = routes.flatMap((route) =>
    route.models.map((model) => ({
      value: routeId({ account: route.id, model: model.id }),
      label: model.label,
      group: route.title,
      keywords: describe({ account: route.id, model: model.id }),
    })),
  )
  if (missing && !(allowDefault && value.useDefault))
    options.unshift({
      value: routeId(value),
      label: `${labelForModel(value.model)} · ${connected ? 'No longer offered' : 'Disconnected'}`,
      disabled: true,
    })
  if (allowDefault)
    options.unshift({
      value: 'default',
      label: `Use space default · ${labelForModel(defaultModel.model)} · ${describe(defaultModel)}`,
      disabled: describe(defaultModel) === 'Disconnected account',
    })
  const choose = (id: string) => {
    const next =
      id === 'default' ? { ...defaultModel, useDefault: true } : choices.find((choice) => routeId(choice) === id)!
    if (describe(value) !== describe(next)) setPending(next)
    else change(next)
  }
  const owner =
    scope === 'space'
      ? 'All conversations of agents using the space default'
      : scope === 'chat'
        ? 'This conversation'
        : `All conversations with ${agentName}`
  return (
    <>
      <SearchSelect
        label={label ?? (scope === 'chat' ? 'Model' : scope === 'space' ? 'Space default model' : 'Default model')}
        placeholder="Search models or accounts…"
        options={options}
        value={selected}
        change={choose}
        compact={scope === 'chat'}
      />
      {pending && (
        <SwitchHarnessSheet
          from={describe(value)}
          to={describe(pending)}
          owner={owner}
          cancel={() => setPending(undefined)}
          confirm={() => {
            change(pending)
            setPending(undefined)
          }}
        />
      )}
    </>
  )
}

function SwitchHarnessSheet({
  from,
  to,
  owner,
  cancel,
  confirm,
}: {
  from: string
  to: string
  owner: string
  cancel: () => void
  confirm: () => void
}) {
  return (
    <Sheet title="Switch harness?" close={cancel}>
      <div className="stack">
        <div className="pref-warning">
          <WarningIcon size={22} />
          <strong>
            {from} → {to}
          </strong>
        </div>
        <strong>{owner} will continue from a summary and may lose context.</strong>
        <p>
          Your visible chat history stays intact. On the next message, Polvo will try to transfer the full
          conversation, compressing it to fit the new harness. Details may be lost.
        </p>
        <Actions label="Switch harness" cancel={cancel} onSave={confirm} />
      </div>
    </Sheet>
  )
}
