export const PROVIDERS = [
  { id: 'subq', label: 'SubQ', hint: 'API key', secretLabel: 'API key' },
  { id: 'openrouter', label: 'OpenRouter', hint: 'API key', secretLabel: 'API key' },
  { id: 'opencode_go', label: 'OpenCode Go', hint: 'API key', secretLabel: 'API key' },
  { id: 'anthropic', label: 'Anthropic', hint: 'API key', secretLabel: 'API key' },
  { id: 'chatgpt', label: 'ChatGPT', hint: 'Account or API key', secretLabel: 'API key' },
] as const

export const CODING_AGENTS = [
  { id: 'claude', label: 'Claude Code', hint: 'Claude account', secretLabel: 'Login' },
  { id: 'antigravity', label: 'Antigravity', hint: 'Google account', secretLabel: 'Login' },
] as const

export type ProviderId = (typeof PROVIDERS)[number]['id']
export type CodingAgentId = (typeof CODING_AGENTS)[number]['id']

export function providerById(id: string) {
  return PROVIDERS.find((provider) => provider.id === id)
}

export function codingAgent(id: string) {
  return CODING_AGENTS.find((agent) => agent.id === id)
}

export function providerLabel(id: string) {
  return providerById(id)?.label ?? codingAgent(id)?.label ?? id
}

export function chatgptAccounts<T extends { provider: string }>(accounts: T[]) {
  return accounts.filter((account) => account.provider === 'openai' || account.provider === 'chatgpt_siwc')
}
