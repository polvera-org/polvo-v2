import { models } from '../../shared/model'
import type { Account, Provider, Selection } from './Models'

export type ModelOption = { id: string; label: string }

export const CLAUDE_DEFAULT_MODEL = 'claude-sonnet-5-5'
export const ANTIGRAVITY_DEFAULT_MODEL = 'gemini-4-neon'
export const ACCOUNTS_CHANGED = 'polvo:accounts-changed'

const CLAUDE_MODELS: ModelOption[] = [
  { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5' },
  { id: 'claude-opus-5-5', label: 'Claude Opus 5.5' },
  { id: 'claude-fable-5-2', label: 'Claude Fable 5.2' },
  { id: 'claude-haiku-5-5', label: 'Claude Haiku 5.5' },
]
const ANTIGRAVITY_MODELS: ModelOption[] = [
  { id: 'gemini-4-neon', label: 'Gemini 4 Neon' },
  { id: 'gemini-3.8-flash', label: 'Gemini 3.8 Flash' },
  { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5' },
  { id: 'claude-opus-5-5', label: 'Claude Opus 5.5' },
]

function named(ids: string[]): ModelOption[] {
  return ids.map((id) => ({ id, label: id }))
}

export function normalizeHarness(harness?: string) {
  const value = (harness ?? 'crab').trim().toLowerCase()
  if (value === 'claude' || value === 'claude-code' || value === 'claude_code') return 'claude'
  if (value === 'antigravity' || value === 'agy' || value === 'google') return 'antigravity'
  return 'crab'
}

export function accountMatchesHarness(provider: Provider, harness?: string) {
  const kind = normalizeHarness(harness)
  if (kind === 'claude') return provider === 'Claude'
  if (kind === 'antigravity') return provider === 'Google'
  return provider !== 'Claude' && provider !== 'Google'
}

export function catalog(provider: Provider, live = false): ModelOption[] {
  if (!live) return named(protoCatalog(provider))
  switch (provider) {
    case 'OpenAI':
    case 'ChatGPT':
      return [{ id: 'gpt-6.3-astra', label: 'GPT-6.3 Astra' }]
    case 'Claude':
    case 'Anthropic':
      return CLAUDE_MODELS
    case 'Google':
      return ANTIGRAVITY_MODELS
    case 'OpenCode Go':
      return named(['GLM-5', 'Kimi K2.5'])
    case 'SubQ':
      return [{ id: 'subq-savant-latest', label: 'SubQ Savant' }]
    case 'OpenRouter':
      return named(['openrouter/auto'])
    default:
      return named(models)
  }
}

function protoCatalog(provider: Provider) {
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

export function labelForModel(model: string, live = false) {
  const pools = live
    ? [
        ...CLAUDE_MODELS,
        ...ANTIGRAVITY_MODELS,
        { id: 'gpt-6.3-astra', label: 'GPT-6.3 Astra' },
        { id: 'subq-savant-latest', label: 'SubQ Savant' },
      ]
    : named(models)
  return pools.find((item) => item.id === model)?.label ?? model
}

export function defaultModelForHarness(harness?: string) {
  const kind = normalizeHarness(harness)
  if (kind === 'claude') return CLAUDE_DEFAULT_MODEL
  if (kind === 'antigravity') return ANTIGRAVITY_DEFAULT_MODEL
  return 'subq-savant-latest'
}

export function resolveDefaultModel(model: string, accounts: Account[]): Selection {
  const match =
    accounts.find(
      (account) =>
        accountMatchesHarness(account.provider, 'crab') &&
        catalog(account.provider, true).some((item) => item.id === model),
    ) ?? accounts.find((account) => accountMatchesHarness(account.provider, 'crab'))
  return { model, account: match?.id }
}

export function selectionForHarness(
  harness: string | undefined,
  accounts: Account[],
  fallback: Selection,
  live = false,
): Selection {
  const kind = normalizeHarness(harness)
  if (kind === 'crab') return { ...fallback, useDefault: true }
  const account = accounts.find((item) => accountMatchesHarness(item.provider, kind))
  return {
    account: account?.id,
    model: defaultModelForHarness(kind),
    useDefault: false,
  }
}

export function harnessForAccount(account?: Account) {
  if (!account) return 'crab'
  if (account.provider === 'Claude') return 'claude'
  if (account.provider === 'Google') return 'antigravity'
  return 'crab'
}

export function selectionForAgent(
  agent: { harness?: string; account?: string; model: string; useDefault?: boolean },
  _accounts: Account[],
  fallback: Selection,
  _live = false,
): Selection {
  if (agent.useDefault) return { ...fallback, useDefault: true }
  return { account: agent.account, model: agent.model, useDefault: false }
}

export function fallbackFromSelection(selection: Selection, accounts: Account[]) {
  const account = accounts.find((item) => item.id === selection.account)
  return {
    model: selection.model,
    account: selection.account,
    harness: harnessForAccount(account),
  }
}
