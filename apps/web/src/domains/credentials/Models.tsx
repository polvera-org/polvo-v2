import { createContext, useContext, useState } from 'react'
import { SearchSelect, type Choice } from '../../shared/SearchSelect'
import { WarningIcon } from '@phosphor-icons/react'
import { models, type Agent } from '../../shared/model'
import { Actions, Sheet } from '../../shared/Preferences'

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
export const ModelContext = createContext<{ accounts: Account[]; defaultModel: Selection }>({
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
function catalog(provider: Provider) {
  switch (provider) {
    case 'OpenAI':
    case 'ChatGPT':
      return [models[0], 'GPT-5.4 mini']
    case 'Claude':
    case 'Anthropic':
      return [models[1], 'Claude Opus 4.6']
    case 'Google':
      return [models[2], 'Gemini 3 Flash']
    case 'OpenCode Go':
      return ['GLM-5', 'Kimi K2.5']
    case 'SubQ':
      return ['SubQ']
    default:
      return models
  }
}
export const routeId = (s: Selection) => `${s.account ?? 'crab'}:${s.model}`
// This label drives the handoff warning, not native resume authorization. ChatGPT
// uses Crab too, but its subscription context is distinct from an API-key session.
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
export function ModelPicker({
  value,
  change,
  scope,
  agentName,
  allowDefault = false,
}: {
  value: Selection
  change: (v: Selection, switched: boolean) => void
  scope: 'agent' | 'space' | 'chat'
  agentName?: string
  allowDefault?: boolean
}) {
  const { accounts, defaultModel } = useContext(ModelContext)
  const [pending, setPending] = useState<Selection>()
  const routes = [
    { id: 'crab', title: 'Crab · Demo', models },
    ...accounts.map((a) => ({
      id: a.id,
      title: `${a.provider} · ${a.name}`,
      models: catalog(a.provider),
    })),
  ]
  const choices = routes.flatMap((r) =>
    r.models.map((model) => ({ account: r.id, model, useDefault: false })),
  )
  const selected = allowDefault && value.useDefault ? 'default' : routeId(value)
  const describe = (s: Selection) => sessionMode(s, accounts)
  const missing = !choices.some((c) => routeId(c) === routeId(value))
  const options: Choice<string>[] = routes.flatMap((r) =>
    r.models.map((model) => ({
      value: routeId({ account: r.id, model }),
      label: model,
      group: r.title,
      keywords: describe({ account: r.id, model }),
    })),
  )
  if (missing)
    options.unshift({ value: routeId(value), label: `${value.model} · Disconnected`, disabled: true })
  if (allowDefault)
    options.unshift({
      value: 'default',
      label: `Use space default · ${defaultModel.model} · ${describe(defaultModel)}`,
      disabled: describe(defaultModel) === 'Disconnected account',
    })
  const choose = (id: string) => {
    const next =
      id === 'default' ? { ...defaultModel, useDefault: true } : choices.find((c) => routeId(c) === id)!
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
        label={scope === 'chat' ? 'Model' : scope === 'space' ? 'Space default model' : 'Default model'}
        placeholder="Search models or accounts…"
        options={options}
        value={selected}
        change={choose}
        compact={scope === 'chat'}
      />
      {pending && (
        <Sheet title="Switch harness?" close={() => setPending(undefined)}>
          <div className="pref-stack">
            <div className="pref-warning">
              <WarningIcon size={22} />
              <strong>
                {describe(value)} → {describe(pending)}
              </strong>
            </div>
            <strong>{owner} will continue from a summary and may lose context.</strong>
            <p>
              Your visible chat history stays intact. On the next message, Polvo will try to transfer the
              full conversation, compressing it to fit the new harness. Details may be lost.
            </p>
            <p>This mockup simulates the switch. No messages are sent.</p>
            <Actions
              label="Switch harness"
              cancel={() => setPending(undefined)}
              onSave={() => {
                change(pending, true)
                setPending(undefined)
              }}
            />
          </div>
        </Sheet>
      )}
    </>
  )
}
