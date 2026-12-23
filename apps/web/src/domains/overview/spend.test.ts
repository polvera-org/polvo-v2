import { expect, it } from 'vitest'
import type { AccountUsage, ProviderAccountInfo } from '../../api'
import { accountsFromProviders } from '../credentials/modelAccounts'
import { terms } from './MonthSpend'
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
    limits: [],
    active_agents: [],
    waiting_agents: [],
  })

it('adds the fees of the space to what its replies cost, also on accounts that another space pays', () => {
  const accounts = [account('claude', 'claude', 20_000), account('openrouter', 'router', 500, 's2')]
  const month = spend(accounts, [used('openrouter', 'router', 3, 1.25), used('claude', 'claude', 41, undefined, 41)])
  expect(month).toMatchObject({ fees: 200, payPerUse: 1.25, silent: [], partly: [] })
  // Every cost of the total is in a row.
  expect(month.rows.map(({ name, turns, billed, cost }) => [name, turns, billed, cost])).toEqual([
    ['Claude Code', 41, true, undefined],
    ['OpenRouter · router', 3, false, 1.25],
  ])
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

it('keeps the use of a removed account apart from the accounts that are left', () => {
  const usage = [used('openrouter', 'primary', 3, 2), used('openrouter', 'router', 1, 1)]
  const { rows, payPerUse } = spend([account('openrouter', 'router')], usage)
  expect(rows.map(({ name, turns, cost, account }) => [name, turns, cost, !!account])).toEqual([
    ['OpenRouter · router', 1, 1, true],
    ['OpenRouter · primary (removed)', 3, 2, false],
  ])
  expect(payPerUse).toBe(3)
  // The usual alias is the name of the provider, and names an account all the same.
  const gone = spend([account('openrouter', 'router')], [used('openrouter', 'openrouter', 3, 2)]).rows
  expect(gone.map(({ name, turns }) => [name, turns])).toEqual([
    ['OpenRouter · router', 0],
    ['OpenRouter (removed)', 3],
  ])
})

it('does not call the key of the server a removed account, and shows no row for the scripted server', () => {
  const usage = [used('subq', 'env:subq', 2, undefined, 2), used('scripted', 'scripted', 4, 0)]
  expect(spend([], usage).rows.map(({ name, turns }) => [name, turns])).toEqual([['SubQ', 2]])
})

it('says that another space pays only if one does', () => {
  const accounts = [account('claude', 'claude', 0, 's2'), account('openrouter', 'router', 0, '')]
  const { rows } = spend(accounts, [used('claude', 'claude', 2), used('openrouter', 'router', 1)])
  expect(rows.map((row) => terms(row))).toEqual(['Billed to another space · 2 turns', 'Pay per use · 1 turn'])
})

it('gives an account the limits that were read for it', () => {
  const window = { period: 'week' as const, used_percent: 29, read_at: '' }
  const { rows } = monthSpend(accountsFromProviders([account('claude', 'work'), account('claude', 'home')]), 's1', {
    v: 1,
    space_id: 's1',
    month_start: '',
    accounts: [],
    limits: [{ provider: 'claude', alias: 'home', windows: [window] }],
    active_agents: [],
    waiting_agents: [],
  })
  expect(rows.map(({ limits }) => limits)).toEqual([[], [window]])
})
