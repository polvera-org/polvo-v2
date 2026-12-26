import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it } from 'vitest'
import type { Arm } from '../../api'
import { ArmRow } from './ArmRow'
import { newArm, joinCommand, onlyOnThisComputer } from './arms'

const studio: Arm = { id: 'a', name: 'studio', state: 'offline', joined_at: '2026-12-26T09:30:00.000Z' }

it('says the state of an arm in words, and what to do for an old one', () => {
  const row = (state: Arm['state']) => renderToStaticMarkup(<ArmRow arm={{ ...studio, state }} remove={() => {}} />)
  expect(row('online')).toContain('>Online</span>')
  expect(row('offline')).toContain('>Offline</span>')
  expect(row('needs_update')).toContain('>Needs an update</span>')
  expect(row('needs_update')).toContain('Update Polvo on that computer.')
  expect(row('offline')).not.toContain('Update Polvo')
  expect(row('offline')).toContain('aria-label="Remove studio"')
})

it('fills the address and the code into the command', () => {
  expect(joinCommand('https://polvo.example.com', '3F2A-9C1B-7D4E')).toBe(
    'polvo arm --hub https://polvo.example.com --code 3F2A-9C1B-7D4E',
  )
})

it('knows an address that another computer cannot reach', () => {
  for (const host of ['localhost', '127.0.0.1', '[::1]']) expect(onlyOnThisComputer(host)).toBe(true)
  for (const host of ['polvo.example.com', '192.168.1.5', '127.example.com']) {
    expect(onlyOnThisComputer(host)).toBe(false)
  }
})

it('sees that an arm joined or joined again, and not that one was removed or came online', () => {
  const before = new Set([studio.joined_at, '2026-12-25T08:00:00.000Z'])
  expect(newArm([studio], new Set())).toBe(studio)
  const again = { ...studio, joined_at: '2026-12-26T10:00:00.000Z' }
  expect(newArm([again], before)).toBe(again)
  expect(newArm([{ ...studio, state: 'online' }], before)).toBeUndefined()
})
