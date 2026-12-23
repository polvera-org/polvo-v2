import type { Account, Provider, Selection } from './Models'

export type ModelOption = { id: string; label: string }

export const CLAUDE_DEFAULT_MODEL = 'claude-sonnet-5-6'
export const ANTIGRAVITY_DEFAULT_MODEL = 'gemini-4-neon'
export const ACCOUNTS_CHANGED = 'polvo:accounts-changed'

const CLAUDE_MODELS: ModelOption[] = [
  { id: 'claude-sonnet-5-6', label: 'Claude Sonnet 5.6' },
  { id: 'claude-opus-5-6', label: 'Claude Opus 5.6' },
  { id: 'claude-fable-5-2', label: 'Claude Fable 5.2' },
  { id: 'claude-haiku-5-5', label: 'Claude Haiku 5.5' },
]
const ANTIGRAVITY_MODELS: ModelOption[] = [
  { id: 'gemini-4-neon', label: 'Gemini 4 Neon' },
  { id: 'gemini-4-carbon', label: 'Gemini 4 Carbon' },
  { id: 'gemini-helium', label: 'Gemini Helium' },
  { id: 'gemini-4-hydrogen', label: 'Gemini 4 Hydrogen' },
  { id: 'claude-sonnet-5-5', label: 'Claude Sonnet 5.5' },
  { id: 'claude-opus-5-5', label: 'Claude Opus 5.5' },
]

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

/** The models an account offers: a coding-agent login's own, an API account's pick. */
export function catalog(account: Account): ModelOption[] {
  if (account.provider === 'Claude') return CLAUDE_MODELS
  if (account.provider === 'Google') return ANTIGRAVITY_MODELS
  return account.models.map((id) => ({ id, label: labelForModel(id) }))
}

export function labelForModel(model: string) {
  const labelled = [
    ...CLAUDE_MODELS,
    ...ANTIGRAVITY_MODELS,
    { id: 'gpt-6.3-astra', label: 'GPT-6.3 Astra' },
    { id: 'gpt-6.2-sol', label: 'GPT-6.2 Sol' },
    { id: 'gpt-6-luna', label: 'GPT-6 Luna' },
    { id: 'subq-savant-latest', label: 'SubQ Savant' },
    { id: 'subq-snap-latest', label: 'SubQ Snap' },
  ]
  return labelled.find((item) => item.id === model)?.label ?? model
}

export function resolveDefaultModel(model: string, accounts: Account[]): Selection {
  const match =
    accounts.find(
      (account) =>
        accountMatchesHarness(account.provider, 'crab') &&
        catalog(account).some((item) => item.id === model),
    ) ?? accounts.find((account) => accountMatchesHarness(account.provider, 'crab'))
  return { model, account: match?.id }
}

export function harnessForAccount(account?: Account) {
  if (!account) return 'crab'
  if (account.provider === 'Claude') return 'claude'
  if (account.provider === 'Google') return 'antigravity'
  return 'crab'
}

export function selectionForAgent(
  agent: { harness?: string; account?: string; model: string; useDefault?: boolean },
  fallback: Selection,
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
