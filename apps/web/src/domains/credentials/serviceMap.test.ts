import { expect, it } from 'vitest'
import { variableName } from './serviceMap'

it('names the environment variable of a credential as the server does', () => {
  expect(variableName('Linear')).toBe('LINEAR')
  expect(variableName('my-api.key')).toBe('MY_API_KEY')
  expect(variableName('2fa service')).toBe('_2FA_SERVICE')
  expect(variableName('josé')).toBe('JOS_')
})
