import { describe, expect, it } from 'vitest'
import { FormsError } from './client'
import { failureOf } from './failure'

describe('failureOf', () => {
  it('treats an email that is already on the list as joined', () => {
    expect(failureOf(new FormsError('status 409', 409, 'already_joined'), false, 1)).toBe('joined')
  })

  it('carries on when the server already holds a later step', () => {
    expect(failureOf(new FormsError('status 409', 409), true, 3)).toBe('held')
    expect(failureOf(new FormsError('status 409', 409), false, 1)).toBe('refused')
  })

  it('starts over when the submission expired', () => {
    expect(failureOf(new FormsError('status 410', 410), true, 4)).toBe('expired')
  })

  it('points at the email only on the first step', () => {
    expect(failureOf(new FormsError('status 422', 422), false, 1)).toBe('email')
    expect(failureOf(new FormsError('status 422', 422), true, 2)).toBe('refused')
  })

  it('tells a slow-down from a refusal', () => {
    expect(failureOf(new FormsError('status 429', 429), false, 1)).toBe('tooMany')
    expect(failureOf(new FormsError('status 403', 403), false, 1)).toBe('refused')
  })

  it('calls a lost connection or a broken server worth another try', () => {
    expect(failureOf(new FormsError('network'), false, 1)).toBe('failed')
    expect(failureOf(new FormsError('status 502', 502), true, 2)).toBe('failed')
    expect(failureOf(new TypeError('x'), false, 1)).toBe('failed')
  })
})
