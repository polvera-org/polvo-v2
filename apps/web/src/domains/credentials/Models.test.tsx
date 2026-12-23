import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import { ModelContext, ModelPicker, type Account } from './Models'

const google: Account = {
  id: 'google-1',
  name: 'agy',
  provider: 'Google',
  fee: 0,
  day: 1,
  billingSpace: '',
  models: [],
}

const picker = (accounts: Account[]) =>
  renderToStaticMarkup(
    <ModelContext.Provider value={{ accounts, defaultModel: { model: '' }, noModel: false, connect: () => {} }}>
      <ModelPicker value={{ account: 'google-1', model: 'gemini-3.8-flash' }} change={() => {}} scope="chat" />
    </ModelContext.Provider>,
  )

it('tells a model that its account dropped from an account that is gone', () => {
  expect(picker([google])).toContain('gemini-3.8-flash · No longer offered')
  expect(picker([])).toContain('gemini-3.8-flash · Disconnected')
})
