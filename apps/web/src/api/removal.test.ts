import { afterEach, expect, it, vi } from 'vitest'
import { disconnectExtension, removeArm, removeSchedule, removeWorkbench } from '.'

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

const workbench = { id: 'x', name: 'build', space_id: 's', space_name: 'Home', opened_at: '2026-12-26T09:30:00.000Z' }
const removals: [string, () => Promise<unknown>][] = [
  ['an arm', () => removeArm('a')],
  ['a workbench', () => removeWorkbench('a', workbench)],
  ['a schedule', () => removeSchedule('s', 1)],
  ['a connection', () => disconnectExtension('s', 'slack')],
]

/** The time limit passes when the test says so. */
function limit() {
  const passes = new AbortController()
  const timeout = vi.spyOn(AbortSignal, 'timeout').mockReturnValue(passes.signal)
  return { pass: () => passes.abort(new DOMException('', 'TimeoutError')), timeout }
}

it.each(removals)('says that it does not know when the removal of %s gets no answer', async (_, remove) => {
  const { pass, timeout } = limit()
  vi.stubGlobal(
    'fetch',
    (_: string, { signal }: RequestInit) =>
      new Promise((_, reject) => signal?.addEventListener('abort', () => reject(signal.reason as Error))),
  )
  const removing = expect(remove()).rejects.toThrow('Polvo does not know whether it was removed')
  // The server itself waits 20 seconds for an arm, and then says more than this.
  expect(timeout.mock.lastCall?.[0]).toBeGreaterThan(20_000)
  pass()
  await removing
})

it('says so too when the answer stops halfway', async () => {
  const { pass } = limit()
  vi.stubGlobal('fetch', async (_: string, { signal }: RequestInit) => {
    const body = new ReadableStream({
      start: (stream) => signal?.addEventListener('abort', () => stream.error(signal.reason)),
    })
    return new Response(body, { headers: { 'content-type': 'application/json' } })
  })
  const removing = expect(removeSchedule('s', 1)).rejects.toThrow('Polvo does not know whether it was removed')
  pass()
  await removing
})

it('keeps the reason of the server when it answers in time', async () => {
  const error = { code: 'arm_failed', message: 'The arm is asleep.', retry: 'safe' }
  vi.stubGlobal('fetch', async () => Response.json({ v: 1, error }, { status: 502 }))
  await expect(removeArm('a')).rejects.toThrow('The arm is asleep.')
})
