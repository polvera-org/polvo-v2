import { renderToStaticMarkup } from 'react-dom/server'
import { expect, it, vi } from 'vitest'
import type { Arm, Workbench } from '../../api'
import type { Space } from '../../shared/model'
import { ArmRow } from './ArmRow'
import { CloneSpace } from './CloneSpace'
import { JoinArm } from './JoinArm'
import { WorkbenchList } from './Workbenches'
import { armAddress, joinCommand, newArm, onlyOnThisComputer } from './arms'

const studio: Arm = { id: 'a', name: 'studio', state: 'offline', joined_at: '2026-12-26T09:30:00.000Z' }

it('says the state of an arm in words, and what to do for an old one', () => {
  const row = (state: Arm['state'], update?: Arm['update']) =>
    renderToStaticMarkup(<ArmRow arm={{ ...studio, state, update }} spaceId="s" remove={() => {}} />)
  expect(row('online')).toContain('>Online</span>')
  expect(row('offline')).toContain('>Offline</span>')
  const old = row('needs_update', { arm_version: '0.2.1', hub_version: '0.2.2' })
  expect(old).toContain('>Needs an update</span>')
  expect(old).toContain('That computer runs Polvo 0.2.1 and the hub runs Polvo 0.2.2. Update the older one.')
  expect(row('needs_update', { hub_version: '0.2.2' })).toContain('runs an older Polvo and the hub runs Polvo 0.2.2.')
  expect(row('offline')).not.toContain('Install Polvo')
  expect(row('offline')).toContain('aria-label="Remove studio"')
})

it('says whether an online arm can run workbenches, or what is missing, as text', () => {
  const row = (workbenches?: Arm['workbenches']) =>
    renderToStaticMarkup(<ArmRow arm={{ ...studio, state: 'online', workbenches }} spaceId="s" remove={() => {}} />)
  expect(row('ready')).toContain('>Ready for workbenches</small>')
  const missing = row({ missing: 'This computer cannot run sandboxes: <a href="https://example.com">x</a>.' })
  expect(missing).toContain('This computer cannot run sandboxes: &lt;a href=')
  expect(missing).not.toContain('<a ')
  expect(missing).not.toContain('Ready for workbenches')
  // An arm that says nothing shows as before.
  expect(row()).not.toMatch(/workbench|sandbox/i)
})

it('shows whose each workbench is, and says so when there is none', () => {
  const list = (workbenches: Workbench[]) =>
    renderToStaticMarkup(<WorkbenchList workbenches={workbenches} remove={() => {}} />)
  const build = { id: 'x', name: 'build', space_id: 'h', space_name: 'Home', opened_by: 'Ada', opened_at: '2026-12-20T09:00:00.000Z' }
  expect(list([build])).toContain('Home · Opened by Ada, <time')
  expect(list([build])).toContain('aria-label="Remove workbench build of Home"')
  // Its agent was deleted since.
  expect(list([{ ...build, opened_by: undefined }])).toContain('Home · Opened <time')
  expect(list([])).toBe('<small>No workbenches now.</small>')
})

it('names each copy button after what it copies', () => {
  const hub = 'https://polvo.example.com'
  const code = { v: 1, code: '3F2A-9C1B-7D4E', expires_at: studio.joined_at }
  const panel = renderToStaticMarkup(<JoinArm hub={hub} code={code} renew={() => {}} done={() => {}} />)
  expect(panel).toContain('aria-label="Copy join command"')
  const space = { id: 's', name: 'Home' } as Space
  expect(renderToStaticMarkup(<CloneSpace hub={hub} space={space} />)).toContain('aria-label="Copy clone command"')
})

it('fills the address and the code into the command', () => {
  expect(joinCommand('https://polvo.example.com', '3F2A-9C1B-7D4E')).toBe(
    'polvo arm --hub https://polvo.example.com --code 3F2A-9C1B-7D4E',
  )
})

it.each([
  // The page's address, the hub's public one, and the one the commands carry.
  ['http://localhost:4141', undefined, 'http://localhost:4141'],
  ['http://localhost:4141', 'https://polvo.example.com', 'https://polvo.example.com'],
  ['https://polvo.example.com', 'https://polvo.example.com', 'https://polvo.example.com'],
  // No arm joins over http from another computer: the public address is then no use to one.
  ['http://localhost:4141', 'http://polvo.example.com', 'http://localhost:4141'],
  ['http://polvo.example.com', 'http://polvo.example.com', 'http://polvo.example.com'],
  ['http://localhost:4141', 'http://127.0.0.1:8080', 'http://127.0.0.1:8080'],
])('on the page at %s of a hub with the public address %s, the commands carry %s', (page, publicUrl, address) => {
  expect(armAddress(page, publicUrl)).toBe(address)
})

it('says where the command does not work, for the address that it carries', () => {
  const clone = (hub: string) => renderToStaticMarkup(<CloneSpace hub={hub} space={{ id: 's', name: 'Home' } as Space} />)
  expect(clone('https://polvo.example.com')).not.toContain('pref-warning')
  expect(clone('http://localhost:4141')).toContain('for an arm that joined at <code>http://localhost:4141</code>')
  expect(clone('http://polvo.example.com')).toContain('A computer cannot join over http://')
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
