import type { ProviderAccountInfo } from '../../api'
import type { Account, Provider } from './Models'

export const PROVIDER_NAMES: Record<string, Provider> = {
  subq: 'SubQ',
  openrouter: 'OpenRouter',
  opencode_go: 'OpenCode Go',
  openai: 'OpenAI',
  anthropic: 'Anthropic',
  chatgpt_siwc: 'ChatGPT',
  claude: 'Claude',
  antigravity: 'Google',
}

export function accountsFromProviders(accounts: ProviderAccountInfo[]): Account[] {
  return accounts.flatMap((account) => {
    const provider = PROVIDER_NAMES[account.provider]
    if (!provider) return []
    return [
      {
        id: account.alias,
        name: account.alias,
        provider,
        fee: account.monthly_fee_cents / 100,
        day: 1,
        billingSpace: account.billing_space_id ?? '',
        models: account.models,
      },
    ]
  })
}
