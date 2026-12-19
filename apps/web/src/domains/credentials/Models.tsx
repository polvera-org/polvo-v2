import { createContext, useContext, useState } from 'react'
import { SearchSelect, type Choice } from '../../shared/SearchSelect'
import { WarningIcon } from '@phosphor-icons/react'
import { models, type Agent } from '../../shared/model'
import { Actions, Sheet } from '../../shared/Preferences'
import {
  accountMatchesHarness,
  catalog,
  labelForModel,
  normalizeHarness,
} from './modelCatalog'

export const logins = ['ChatGPT', 'Claude', 'Google'] as const
export const apiProviders = ['OpenCode Go', 'SubQ', 'OpenRouter', 'OpenAI', 'Anthropic'] as const
export type Provider = (typeof logins)[number] | (typeof apiProviders)[number]
export type Account = {
  id: string
  name: string
  provider: Provider
  fee: number
  day: number
  billingSpace: string
}
export type Selection = { account?: string; model: string; useDefault?: boolean }
export const baseModel: Selection = { model: models[0], account: 'crab' }
export const initialAccounts: Account[] = [
  { id: 'chatgpt-demo', name: 'Personal', provider: 'ChatGPT', fee: 20, day: 1, billingSpace: 'atlas' },
]
export const ModelContext = createContext<{ accounts: Account[]; defaultModel: Selection; live?: boolean }>({
  accounts: [],
  defaultModel: baseModel,
})
export const subscription = (provider: Provider) => logins.some((p) => p === provider)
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
export function resolveAgent(a: Agent, defaultModel: Selection) {
  return a.useDefault ? { ...a, ...defaultModel, useDefault: true } : a
}

function modelRoutes(accounts: Account[], live: boolean, agentHarness?: string) {
  const kind = agentHarness ? normalizeHarness(agentHarness) : undefined
  const routes = accounts
    .filter((account) => !kind || accountMatchesHarness(account.provider, kind))
    .map((account) => ({
      id: account.id,
      title: `${harness(account.provider)} · ${account.provider} · ${account.name}`,
      models: catalog(account.provider, live),
    }))
  if (!live && (!kind || kind === 'crab')) {
    routes.unshift({
      id: 'crab',
      title: 'Crab · Demo',
      models: models.map((id) => ({ id, label: id })),
    })
  }
  return routes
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
  change: (v: Selection, switched: boolean) => void
  scope: 'agent' | 'space' | 'chat'
  agentName?: string
  allowDefault?: boolean
  agentHarness?: string
  label?: string
}) {
  const { accounts, defaultModel, live } = useContext(ModelContext)
  const [pending, setPending] = useState<Selection>()
  const routes = modelRoutes(
    accounts,
    !!live,
    agentHarness ?? (scope === 'space' ? 'crab' : undefined),
  )
  const choices = routes.flatMap((route) =>
    route.models.map((model) => ({ account: route.id, model: model.id, useDefault: false })),
  )
  const selected = allowDefault && value.useDefault ? 'default' : routeId(value)
  const describe = (s: Selection) => sessionMode(s, accounts)
  const missing = !choices.some((choice) => routeId(choice) === routeId(value))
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
      label: `${labelForModel(value.model, !!live)} · Disconnected`,
      disabled: true,
    })
  if (allowDefault)
    options.unshift({
      value: 'default',
      label: `Use space default · ${labelForModel(defaultModel.model, !!live)} · ${describe(defaultModel)}`,
      disabled: describe(defaultModel) === 'Disconnected account',
    })
  const choose = (id: string) => {
    const next =
      id === 'default' ? { ...defaultModel, useDefault: true } : choices.find((choice) => routeId(choice) === id)!
    if (describe(value) !== describe(next) || missing) setPending(next)
    else change(next, false)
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
          live={!!live}
          cancel={() => setPending(undefined)}
          confirm={() => {
            change(pending, true)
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
  live,
  cancel,
  confirm,
}: {
  from: string
  to: string
  owner: string
  live: boolean
  cancel: () => void
  confirm: () => void
}) {
  return (
    <Sheet title="Switch harness?" close={cancel}>
      <div className="pref-stack">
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
        {!live && <p>This mockup simulates the switch. No messages are sent.</p>}
        <Actions label="Switch harness" cancel={cancel} onSave={confirm} />
      </div>
    </Sheet>
  )
}
