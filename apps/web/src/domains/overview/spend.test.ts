import { expect, it } from 'vitest'
import type { AccountUsage, ProviderAccountInfo } from '../../api'
import { accountsFromProviders } from '../credentials/modelAccounts'
import { monthSpend } from './spend'

const account = (provider: string, alias: string, fee = 0, billing_space_id = 's1') =>
  ({ provider, alias, billing_space_id, monthly_fee_cents: fee, models: [] }) as unknown as ProviderAccountInfo
const used = (provider: string, alias: string, turns: number, dollars?: number, turns_without_cost = 0): AccountUsage => ({
  provider,
  alias,
  turns,
  cost_nanousd: dollars === undefined ? undefined : dollars * 1e9,
  turns_without_cost,
})
const spend = (accounts: ProviderAccountInfo[], usage: AccountUsage[]) =>
  monthSpend(accountsFromProviders(accounts), 's1', {
    v: 1,
    space_id: 's1',
    month_start: '',
    accounts: usage,
    active_agents: [],
    waiting_agents: [],
  })

it('adds the fees of the space to what its replies cost, also on accounts that another space pays', () => {
  const accounts = [account('claude', 'claude', 20_000), account('openrouter', 'router', 500, 's2')]
  const month = spend(accounts, [used('openrouter', 'router', 3, 1.25), used('claude', 'claude', 41, undefined, 41)])
  expect(month).toMatchObject({ fees: 200, payPerUse: 1.25, silent: [], partly: [] })
  expect(month.rows.map(({ name, turns }) => [name, turns])).toEqual([['Claude Code', 41]])
})

it('names what the total leaves out', () => {
  const usage = [used('subq', 'subq', 5, undefined, 5), used('openai', 'key', 4, 2, 2)]
  expect(spend([], usage)).toMatchObject({ silent: ['SubQ'], partly: [{ provider: 'OpenAI', turns: 2 }] })
})

it('gives the turns of a login under its own name to the first account of the provider', () => {
  const [work] = spend([account('claude', 'work'), account('claude', 'home')], [used('claude', 'claude', 7)]).rows
  expect(work).toMatchObject({ name: 'Claude Code · work', turns: 7 })
})

it('puts the subscriptions first, and an alias only if it says more', () => {
  const accounts = [account('openrouter', 'openrouter'), account('opencode_go', 'opencode_go', 4_000)]
  expect(spend(accounts, []).rows.map(({ name }) => name)).toEqual(['OpenCode Go', 'OpenRouter'])
})
