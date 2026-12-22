import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { ProviderAccountInfo, SpaceUsageSummaryResponse } from '../../api'
import { accountsFromProviders } from '../credentials/modelAccounts'
import { monthName, Overview } from './Overview'
import { usd } from './usd'

const usage: SpaceUsageSummaryResponse = {
  v: 1,
  space_id: 's1',
  month_start: '2026-12-01T00:00:00.000Z',
  month_new_input_tokens: 1_800_000,
  month_cache_tokens: 151_500_000,
  month_output_tokens: 700_000,
  month_reported_cost_nanousd: 3_250_000_000,
  providers_without_cost: [],
  active_runs: 0,
  active_agents: [],
  waiting_agents: [],
}

const account = (provider: string, alias: string, fee = 0): ProviderAccountInfo => ({
  id: `${provider}-${alias}`,
  provider,
  alias,
  billing_space_id: 's1',
  monthly_fee_cents: fee,
  currency: 'USD',
  models: [],
  created_at: '',
  updated_at: '',
})

/** The page as text, with one space between its parts. */
function show(accounts: ProviderAccountInfo[] | null, numbers: SpaceUsageSummaryResponse | null, failed = false) {
  const html = renderToStaticMarkup(
    <Overview
      agents={[]}
      accounts={accounts ? accountsFromProviders(accounts) : undefined}
      open={() => {}}
      space="Studio"
      usage={numbers}
      failed={failed}
    />,
  )
  return oneLine(html.replace(/<[^>]*>/g, ' '))
}

const oneLine = (text: string) => text.replace(/\s+/g, ' ')
/** As the page writes it, where the tests run. */
const money = (amount: number) => oneLine(usd(amount))

it('adds up the parts of the tokens and of the spend', () => {
  const page = show([account('claude', 'claude', 20_000), account('antigravity', 'antigravity', 2_000)], usage)
  expect(page).toContain(
    `Total tokens ${(154_000_000).toLocaleString()} New input ${(1_800_000).toLocaleString()} Cache ${(151_500_000).toLocaleString()} Output ${(700_000).toLocaleString()}`,
  )
  expect(page).toContain(
    `Monthly spend ${money(223.25)} API charges ${money(3.25)} Subscription fees ${money(220)}`,
  )
})

it('names the providers that left out a cost, only when there are any', () => {
  expect(show([], usage)).not.toContain('Not included')
  expect(show([], { ...usage, providers_without_cost: ['openai', 'subq'] })).toContain(
    'Not included: OpenAI and SubQ replies that came without a price.',
  )
})

it('shows each subscription by its name, with its fee, and an alias only if it adds something', () => {
  const page = show(
    [
      account('antigravity', 'antigravity', 2_000),
      account('chatgpt_siwc', 'chatgpt', 2_000),
      account('claude', 'claude', 20_000),
      account('claude', 'work'),
      account('opencode_go', 'opencode_go', 4_000),
      account('openrouter', 'router'),
      account('subq', 'subq', 500),
    ],
    usage,
  )
  expect(page.slice(page.indexOf('Billed to this space'), page.indexOf('Numbers reflect')).trim()).toBe(
    [
      'Billed to this space each month',
      `Antigravity ${money(20)} No usage reading yet`,
      `ChatGPT ${money(20)} ChatGPT does not share its usage with Polvo. See it in ChatGPT`,
      `Claude Code ${money(200)} No usage reading yet`,
      'Claude Code work No fee entered No usage reading yet',
      `OpenCode Go ${money(40)} No usage reading yet`,
      `SubQ ${money(5)} Pay per use, with a monthly fee`,
    ].join(' '),
  )
})

it('shows no number before the numbers are there', () => {
  expect(show([], null)).toContain('Loading the numbers…')
  expect(show([], null, true)).toContain('The numbers did not load')
  expect(show([], null)).not.toMatch(/\d/)
  // Accounts that did not load are not the same as no accounts.
  expect(show(null, usage, true)).toContain('The numbers did not load')
  expect(show(null, usage, true)).not.toMatch(/Total tokens|Monthly spend|None is billed/)
})

it('names the month of the server, also when the browser is behind it', () => {
  expect(monthName('2026-12-01T00:00:00.000Z')).toBe('December 2026')
  expect(monthName('2026-11-30T11:00:00.000Z')).toBe('December 2026')
  expect(monthName('2026-02-01T10:00:00.000Z')).toBe('February 2026')
})
