import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { eventsUrl, listenToSpace, openSpaceStream } from './stream'

class FakeEventSource {
  static all: FakeEventSource[] = []
  onopen = () => {}
  onerror = () => {}
  onmessage = (_message: { data: string }) => {}
  closed = false
  constructor(readonly url: string) {
    FakeEventSource.all.push(this)
  }
  close() {
    this.closed = true
  }
}

const last = () => FakeEventSource.all.at(-1)!
const event = { v: 1, space_id: 's', cursor: 7, thread_id: 't', kind: 'run.started', data: null }
let stop = () => {}

beforeEach(() => {
  vi.useFakeTimers()
  FakeEventSource.all = []
  vi.stubGlobal('EventSource', FakeEventSource)
})

afterEach(() => {
  stop()
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

it('tells each listener when the stream opens, also one that comes later', () => {
  const early = vi.fn()
  const late = vi.fn()
  const otherSpace = vi.fn()
  const unlisten = listenToSpace('s', { open: early })
  stop = openSpaceStream('s')
  expect(early).not.toHaveBeenCalled()
  last().onopen()
  const unlistenLate = listenToSpace('s', { open: late })
  const unlistenOther = listenToSpace('other', { open: otherSpace })
  expect(early).toHaveBeenCalledTimes(1)
  expect(late).toHaveBeenCalledTimes(1)
  expect(otherSpace).not.toHaveBeenCalled()
  expect(FakeEventSource.all).toHaveLength(1)
  for (const end of [unlisten, unlistenLate, unlistenOther]) end()
})

it('passes on events and skips what it cannot read', () => {
  const on = vi.fn()
  const unlisten = listenToSpace('s', { event: on })
  stop = openSpaceStream('s')
  last().onmessage({ data: '{broken' })
  last().onmessage({ data: 'null' })
  last().onmessage({ data: JSON.stringify(event) })
  expect(on.mock.calls).toEqual([[event]])
  unlisten()
})

it('opens a new stream a moment after a failure, until it is stopped', () => {
  const lost = vi.fn()
  const open = vi.fn()
  const unlisten = listenToSpace('s', { open, lost })
  stop = openSpaceStream('s')
  last().onopen()
  last().onerror()
  expect(last().closed).toBe(true)
  expect(lost).toHaveBeenCalledTimes(1)
  expect(FakeEventSource.all).toHaveLength(1)

  vi.advanceTimersByTime(1_000)
  expect(FakeEventSource.all).toHaveLength(2)
  last().onopen()
  expect(open).toHaveBeenCalledTimes(2)

  last().onerror()
  stop()
  vi.advanceTimersByTime(10_000)
  expect(FakeEventSource.all).toHaveLength(2)
  unlisten()
})

it('has no secret in the address', () => {
  expect(eventsUrl('space demo')).toBe('/api/v1/spaces/space%20demo/events')
})
