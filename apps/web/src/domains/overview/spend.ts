import type { SpaceUsageSummaryResponse } from '../../api'
import type { Account, Provider } from '../credentials/Models'
import { PROVIDER_NAMES } from '../credentials/modelAccounts'

/** The providers whose fee pays for every turn, by the name of what is paid for. */
const SUBSCRIPTIONS: Partial<Record<Provider, string>> = {
  Claude: 'Claude Code',
  Google: 'Antigravity',
  ChatGPT: 'ChatGPT',
  'OpenCode Go': 'OpenCode Go',
}

export type AccountRow = {
  account: Account
  name: string
  subscription: boolean
  turns: number
  /** In dollars. Missing if no reply said what it cost. */
  cost?: number
  turnsWithoutCost: number
}

export type Spend = {
  fees: number
  payPerUse: number
  /** The accounts billed to the space. */
  rows: AccountRow[]
  /** What the total leaves out: providers that never say a cost, and those that did not say it each time. */
  silent: Provider[]
  partly: { provider: Provider; turns: number }[]
}

const plain = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '')

/** The name of what is paid for, and the alias when it says more than the name again, as `opencode_go` does. */
function nameOf({ provider, name: alias }: Account) {
  const name = SUBSCRIPTIONS[provider] ?? provider
  return [name, provider].some((known) => plain(known) === plain(alias)) ? name : `${name} · ${alias}`
}

/** What the space costs this month: the fees that were typed, and what the replies said they cost. */
export function monthSpend(accounts: Account[], spaceId: string, usage: SpaceUsageSummaryResponse): Spend {
  const rows = new Map(
    accounts.map((account): [Account, AccountRow] => [
      account,
      {
        account,
        name: nameOf(account),
        subscription: !!SUBSCRIPTIONS[account.provider],
        turns: 0,
        turnsWithoutCost: 0,
      },
    ]),
  )
  let payPerUse = 0
  const paid = new Map<Provider, { reported: boolean; missing: number }>()
  for (const used of usage.accounts) {
    const provider = PROVIDER_NAMES[used.provider]
    const cost = used.cost_nanousd === undefined ? undefined : used.cost_nanousd / 1e9
    payPerUse += cost ?? 0
    // A login that no account was chosen for is under its own name.
    const own = accounts.filter((account) => account.provider === provider)
    const row = rows.get((own.find(({ id }) => id === used.alias) ?? own[0])!)
    if (row) {
      row.turns += used.turns
      row.turnsWithoutCost += used.turns_without_cost
      if (cost !== undefined) row.cost = (row.cost ?? 0) + cost
    }
    if (!provider || SUBSCRIPTIONS[provider]) continue
    const known = paid.get(provider)
    paid.set(provider, {
      reported: cost !== undefined || !!known?.reported,
      missing: used.turns_without_cost + (known?.missing ?? 0),
    })
  }
  const billed = [...rows.values()].filter(({ account }) => account.billingSpace === spaceId)
  const missing = [...paid].filter(([, { missing }]) => missing)
  return {
    fees: billed.reduce((sum, { account }) => sum + account.fee, 0),
    payPerUse,
    rows: billed.sort((a, b) => Number(b.subscription) - Number(a.subscription) || b.account.fee - a.account.fee),
    silent: missing.filter(([, { reported }]) => !reported).map(([provider]) => provider),
    partly: missing.filter(([, { reported }]) => reported).map(([provider, { missing: turns }]) => ({ provider, turns })),
  }
}
