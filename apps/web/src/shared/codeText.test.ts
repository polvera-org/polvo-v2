import { expect, test } from 'vitest'
import { fileLanguage } from './codeText'

test.each([
  ['agent.yaml', 'yaml'],
  ['x.TS', 'ts'],
  ['login.test.tsx', 'tsx'],
  ['Dockerfile', 'dockerfile'],
  ['Makefile', 'makefile'],
  ['plan.plan', 'markdown'],
  ['.eslintrc.json', 'json'],
  ['notes', undefined],
  ['.env', undefined],
])('%s is %s', (name, language) => {
  expect(fileLanguage(name)).toBe(language)
})
