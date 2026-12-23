import type { AccountUsage, LimitWindow, SpaceUsageSummaryResponse } from '../../api'
import type { Account, Provider } from '../credentials/Models'
import { PROVIDER_NAMES } from '../credentials/modelAccounts'
import { codingAgent } from '../credentials/providers'

/** The providers whose fee pays for every turn, by the name of what is paid for. */
const SUBSCRIPTIONS: Partial<Record<Provider, string>> = {
  Claude: 'Claude Code',
  Google: 'Antigravity',
  ChatGPT: 'ChatGPT',
  'OpenCode Go': 'OpenCode Go',
}

export type AccountRow = {
  key: string
  name: string
  provider?: Provider
  /** Missing if the account was removed. */
  account?: Account
  /** Whether the space pays its fee. */
  billed: boolean
  subscription: boolean
  turns: number
  /** In dollars. Missing if no reply said what it cost. */
  cost?: number
  turnsWithoutCost: number
  /** What the provider last said about its limits. */
  limits: LimitWindow[]
}

export type Spend = {
  fees: number
  payPerUse: number
  /** The accounts billed to the space, then the others that it used. Together they are the total. */
  rows: AccountRow[]
  /** What the total leaves out: providers that never say a cost, and those that did not say it each time. */
  silent: Provider[]
  partly: { provider: Provider; turns: number }[]
}

const plain = (text: string) => text.toLowerCase().replace(/[^a-z0-9]/g, '')

/** The name of what is paid for, and the alias when it says more than the name again, as `opencode_go` does. */
function nameOf(provider: Provider, alias: string) {
  const name = SUBSCRIPTIONS[provider] ?? provider
  return [name, provider].some((known) => plain(known) === plain(alias)) ? name : `${name} · ${alias}`
}

/** The two ways in which a turn names no account: a coding agent that uses its own login, and a key of the server. */
const namesNoAccount = ({ provider, alias }: AccountUsage) =>
  (alias === provider && !!codingAgent(provider)) || alias.startsWith('env:')

/** What the space costs this month: the fees that were typed, and what the replies said they cost. */
export function monthSpend(accounts: Account[], spaceId: string, usage: SpaceUsageSummaryResponse): Spend {
  const rowOf = (provider: Provider | undefined, name: string, key: string, account?: Account): AccountRow => ({
    key,
    name,
    provider,
    account,
    billed: account?.billingSpace === spaceId,
    subscription: !!provider && !!SUBSCRIPTIONS[provider],
    turns: 0,
    turnsWithoutCost: 0,
    limits:
      usage.limits.find(({ provider: of, alias }) => PROVIDER_NAMES[of] === provider && alias === account?.id)
        ?.windows ?? [],
  })
  const rows = accounts.map((account) =>
    rowOf(account.provider, nameOf(account.provider, account.name), `${account.provider}/${account.id}`, account),
  )
  /** The row of the account that a record names. One that is gone gets its own. */
  const rowFor = (used: AccountUsage, provider: Provider | undefined) => {
    const own = rows.filter((row) => row.account && row.provider === provider)
    const unnamed = namesNoAccount(used)
    const known = own.find(({ account }) => account?.id === used.alias) ?? (unnamed ? own[0] : undefined)
    if (known) return known
    const name = provider ? nameOf(provider, unnamed ? provider : used.alias) : used.provider
    const row = rowOf(provider, unnamed ? name : `${name} (removed)`, `gone/${used.provider}/${used.alias}`)
    rows.push(row)
    return row
  }
  let payPerUse = 0
  const paid = new Map<Provider, { reported: boolean; missing: number }>()
  for (const used of usage.accounts) {
    const provider = PROVIDER_NAMES[used.provider]
    const cost = used.cost_nanousd === undefined ? undefined : used.cost_nanousd / 1e9
    // The scripted server answers for nobody and for nothing.
    if (!provider && !cost) continue
    payPerUse += cost ?? 0
    const row = rowFor(used, provider)
    row.turns += used.turns
    row.turnsWithoutCost += used.turns_without_cost
    if (cost !== undefined) row.cost = (row.cost ?? 0) + cost
    if (!provider || SUBSCRIPTIONS[provider]) continue
    const known = paid.get(provider)
    paid.set(provider, {
      reported: cost !== undefined || !!known?.reported,
      missing: used.turns_without_cost + (known?.missing ?? 0),
    })
  }
  const missing = [...paid].filter(([, { missing }]) => missing)
  const fee = ({ billed, account }: AccountRow) => (billed && account ? account.fee : 0)
  return {
    fees: rows.reduce((sum, row) => sum + fee(row), 0),
    payPerUse,
    rows: rows
      .filter(({ billed, turns }) => billed || turns)
      .sort(
        (a, b) =>
          Number(b.billed) - Number(a.billed) ||
          Number(b.subscription) - Number(a.subscription) ||
          fee(b) - fee(a) ||
          Number(!!b.account) - Number(!!a.account),
      ),
    silent: missing.filter(([, { reported }]) => !reported).map(([provider]) => provider),
    partly: missing.filter(([, { reported }]) => reported).map(([provider, { missing: turns }]) => ({ provider, turns })),
  }
}
