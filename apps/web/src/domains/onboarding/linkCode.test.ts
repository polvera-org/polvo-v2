import { expect, it } from 'vitest'
import { codeFromHash } from './linkCode'

it('reads the pairing code after # and ignores other fragments', () => {
  expect(codeFromHash('#code=ABCD-EFGH-IJKL')).toBe('ABCD-EFGH-IJKL')
  expect(codeFromHash('#code=%20ABCD%20')).toBe('ABCD')
  expect(codeFromHash('#other=1')).toBe('')
  expect(codeFromHash('')).toBe('')
})
