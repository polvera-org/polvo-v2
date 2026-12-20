import { readFileSync } from 'node:fs'
import { describe, expect, it } from 'vitest'
import { applyThreadEvent, createInitialThreadState, threadReducer } from './reducer'
import type { EventEnvelope, ThreadSnapshot } from './types'

function example<T>(name: string): T {
  return JSON.parse(readFileSync(`contracts/v1/examples/${name}`, 'utf8')) as T
}

const snapshot = example<ThreadSnapshot>('snapshot.json')
const event = example<EventEnvelope>('event.agent_files.synced.json')

function loaded(file: ThreadSnapshot) {
  return threadReducer(createInitialThreadState(file.space_id, file.thread.id), {
    type: 'snapshot.loaded',
    snapshot: file,
  })
}

describe('file results in the thread state', () => {
  it('keeps the file results of the snapshot', () => {
    const state = loaded(snapshot)
    expect(state.fileSyncs).toEqual(snapshot.file_syncs)
    expect(state.fileSyncs[0].items.at(-1)?.draft).toBe(
      'agents/agent_demo_polvo/drafts/skills/reports',
    )
  })

  it('has no file results when the snapshot has no file_syncs field', () => {
    const { file_syncs: _unused, ...older } = snapshot
    expect(loaded(older).fileSyncs).toEqual([])
  })

  it('adds an agent_files.synced event to its run, once', () => {
    const state = loaded({ ...snapshot, cursor: event.cursor - 1, file_syncs: [] })
    const next = applyThreadEvent(state, event)
    expect(next.fileSyncs).toEqual([
      { run_id: 'run_01', agent_id: 'agent_demo_polvo', items: (event.data as { items: [] }).items },
    ])
    expect(applyThreadEvent(next, event)).toBe(next)
  })

  it('gives a reloaded snapshot the same results as the live event', () => {
    const live = applyThreadEvent(
      loaded({ ...snapshot, cursor: event.cursor - 1, file_syncs: [] }),
      event,
    )
    expect(loaded(snapshot).fileSyncs).toEqual(live.fileSyncs)
  })
})
