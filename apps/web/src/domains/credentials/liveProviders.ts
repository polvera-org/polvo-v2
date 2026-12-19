export const LIVE_PROVIDERS = [
  { id: 'subq', label: 'SubQ', hint: 'API key', secretLabel: 'API key' },
  { id: 'openrouter', label: 'OpenRouter', hint: 'API key', secretLabel: 'API key' },
  { id: 'opencode_go', label: 'OpenCode Go', hint: 'API key', secretLabel: 'API key' },
  { id: 'openai', label: 'OpenAI', hint: 'API key', secretLabel: 'API key' },
  { id: 'anthropic', label: 'Anthropic', hint: 'API key', secretLabel: 'API key' },
  {
    id: 'chatgpt_siwc',
    label: 'ChatGPT',
    hint: 'Token file',
    secretLabel: 'Token file path',
  },
] as const

export type LiveProviderId = (typeof LIVE_PROVIDERS)[number]['id']

export function liveProvider(id: string) {
  return LIVE_PROVIDERS.find((provider) => provider.id === id)
}

export function liveProviderLabel(id: string) {
  return liveProvider(id)?.label ?? id
}
