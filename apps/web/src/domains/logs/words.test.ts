import { expect, it } from 'vitest'
import { costWords, firstPart, leftOutWords, money, sinceStart, stateOf, tokens, usageWords } from './words'

const used = { input: 0, output: 0, estimated: false, withoutCost: 0 }

it('writes numbers that a person can read', () => {
  expect([950, 12_345, 1_234_567].map(tokens)).toEqual(['950', '12.3K', '1.2M'])
  expect([0, 4_200_000, 1_240_000_000, 20_000].map(money)).toEqual(['$0.00', '$0.0042', '$1.24', 'under $0.0001'])
  expect([-5, 7_900, 134_000, 3_727_000].map(sinceStart)).toEqual(['0:00', '0:07', '2:14', '1:02:07'])
})

it('says what is not sure about a cost', () => {
  expect(costWords({ ...used, withoutCost: 1 })).toBe('Not reported')
  expect(costWords({ ...used, nanousd: 42_000_000 })).toBe('$0.04')
  expect(costWords({ ...used, nanousd: 42_000_000, estimated: true })).toBe('about $0.04, estimated')
  expect(costWords({ ...used, nanousd: 0, withoutCost: 2 })).toBe('$0.00, without 2 answers that came with no price')
})

it('names the cache only when it was used', () => {
  const usage = { input_tokens: 1800, output_tokens: 210, cache_read_tokens: 0, cache_write_tokens: 0 } as never
  expect(usageWords(usage)).toBe('1.8K tokens in, 210 out')
  expect(usageWords({ ...(usage as object), cache_read_tokens: 1200 } as never)).toBe(
    '1.8K tokens in (1.2K from cache), 210 out',
  )
})

it('says how a turn stands, and what a trace left out', () => {
  expect(stateOf({}).word).toBe('Waiting')
  expect(stateOf({ started_at: 'then' }).word).toBe('Working')
  expect(stateOf({ outcome: 'interrupted' })).toEqual({ word: 'Cut off', tone: 'failed' })
  expect(leftOutWords({ messages: 1, tools: 120, usage: 0, teammate_turns: 0 })).toBe('120 tool calls and 1 message')
  expect(leftOutWords({ messages: 0, tools: 0, usage: 0, teammate_turns: 0 })).toBe('')
})

it('folds a text only when that hides something', () => {
  const lines = (n: number) => Array.from({ length: n }, (_, line) => `line ${line}`).join('\n')
  expect(firstPart('short')).toBeNull()
  expect(firstPart(lines(14))).toBeNull()
  expect(firstPart(lines(40))).toBe(lines(12))
  expect(firstPart('x'.repeat(5000))).toHaveLength(900)
  expect(firstPart(`${'x'.repeat(899)}${'🦀'.repeat(100)}`)).toBe('x'.repeat(899))
})
