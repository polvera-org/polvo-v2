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
  { id: 'local-subq', name: 'local-subq', provider: 'SubQ', fee: 0, day: 1, billingSpace: '' },
  { id: 'claude', name: 'claude', provider: 'Claude', fee: 0, day: 1, billingSpace: '' },
  { id: 'antigravity', name: 'antigravity', provider: 'Google', fee: 0, day: 1, billingSpace: '' },
]

describe('model catalog', () => {
  it('keeps Claude models on the Claude harness', () => {
    expect(accountMatchesHarness('Claude', 'claude')).toBe(true)
    expect(accountMatchesHarness('SubQ', 'claude')).toBe(false)
    expect(catalog('Claude', true).map((item) => item.id)).toContain('claude-sonnet-5-5')
    expect(labelForModel('claude-sonnet-5-5', true)).toBe('Claude Sonnet 5.5')
  })

  it('keeps the saved agent model instead of forcing a harness default', () => {
    expect(
      selectionForAgent(
        { harness: 'claude', account: 'claude', model: 'claude-opus-5-5', useDefault: false },
        accounts,
        { model: 'subq-savant-latest' },
        true,
      ),
    ).toEqual({ account: 'claude', model: 'claude-opus-5-5', useDefault: false })
  })

  it('infers harness from the selected account', () => {
    expect(harnessForAccount(accounts[0])).toBe('crab')
    expect(harnessForAccount(accounts[1])).toBe('claude')
    expect(harnessForAccount(accounts[2])).toBe('antigravity')
    expect(fallbackFromSelection({ account: 'claude', model: 'claude-sonnet-5-5' }, accounts)).toEqual({
      model: 'claude-sonnet-5-5',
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
          created_at: '',
          updated_at: '',
        },
      ]),
    ).toEqual([{ id: 'claude', name: 'claude', provider: 'Claude', fee: 0, day: 1, billingSpace: '' }])
  })
})
