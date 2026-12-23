import { describe, expect, it } from 'vitest'
import { accountsFromProviders } from './modelAccounts'
import {
  accountMatchesHarness,
  catalog,
  fallbackFromSelection,
  harnessForAccount,
  labelForModel,
  selectionForAgent,
} from './modelCatalog'
import type { Account } from './Models'

const accounts: Account[] = [
  { id: 'local-subq', name: 'local-subq', provider: 'SubQ', fee: 0, day: 1, billingSpace: '', models: ['subq-savant-latest', 'my-model'] },
  { id: 'claude', name: 'claude', provider: 'Claude', fee: 0, day: 1, billingSpace: '', models: [] },
  { id: 'antigravity', name: 'antigravity', provider: 'Google', fee: 0, day: 1, billingSpace: '', models: [] },
]

describe('model catalog', () => {
  it('keeps Claude models on the Claude harness', () => {
    expect(accountMatchesHarness('Claude', 'claude')).toBe(true)
    expect(accountMatchesHarness('SubQ', 'claude')).toBe(false)
    expect(catalog(accounts[1]).map((item) => item.id)).toContain('claude-sonnet-5-6')
    expect(labelForModel('claude-sonnet-5-6')).toBe('Claude Sonnet 5.6')
  })

  it('offers the 5.6 models and still names the 5.5 ones of an older agent', () => {
    const offered = catalog(accounts[1]).map((item) => item.label)
    for (const name of ['Opus', 'Sonnet']) {
      expect(offered).toContain(`Claude ${name} 5.6`)
      expect(offered).not.toContain(`Claude ${name} 5.5`)
      expect(labelForModel(`claude-${name.toLowerCase()}-5-5`)).toBe(`Claude ${name} 5.5`)
    }
  })

  it("offers an API account's own models", () => {
    expect(catalog(accounts[0])).toEqual([
      { id: 'subq-savant-latest', label: 'SubQ Savant' },
      { id: 'my-model', label: 'my-model' },
    ])
  })

  it('keeps the saved agent model instead of forcing a harness default', () => {
    expect(
      selectionForAgent(
        { harness: 'claude', account: 'claude', model: 'claude-opus-5-5', useDefault: false },
        { model: 'subq-savant-latest' },
      ),
    ).toEqual({ account: 'claude', model: 'claude-opus-5-5', useDefault: false })
  })

  it('infers harness from the selected account', () => {
    expect(harnessForAccount(accounts[0])).toBe('crab')
    expect(harnessForAccount(accounts[1])).toBe('claude')
    expect(harnessForAccount(accounts[2])).toBe('antigravity')
    expect(fallbackFromSelection({ account: 'claude', model: 'claude-sonnet-5-6' }, accounts)).toEqual({
      model: 'claude-sonnet-5-6',
      account: 'claude',
      harness: 'claude',
    })
  })

  it('maps live provider accounts onto picker accounts', () => {
    expect(
      accountsFromProviders([
        {
          id: 'acct_1',
          provider: 'claude',
          alias: 'claude',
          monthly_fee_cents: 0,
          currency: 'USD',
          models: [],
          created_at: '',
          updated_at: '',
        },
      ]),
    ).toEqual([{ id: 'claude', name: 'claude', provider: 'Claude', fee: 0, day: 1, billingSpace: '', models: [] }])
  })
})
