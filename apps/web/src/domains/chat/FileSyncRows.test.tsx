import { renderToStaticMarkup } from 'react-dom/server'
import { describe, expect, it } from 'vitest'
import type { FileSyncRecord } from '../../api/fileSyncTypes'
import { RunRows, fileItemsForRun } from './FileSyncRows'

const syncs: FileSyncRecord[] = [
  {
    run_id: 'run_01',
    agent_id: 'ada',
    items: [
      { kind: 'memory', action: 'saved', path: 'memory/clients.md' },
      { kind: 'identity', action: 'proposed', path: 'SOUL.md' },
      {
        kind: 'skill',
        action: 'not_saved',
        path: 'skills/reports',
        reason: 'Another skill already has this name.',
        draft: 'agents/ada/drafts/skills/reports',
      },
    ],
  },
  { run_id: 'run_02', agent_id: 'ada', items: [{ kind: 'skill', action: 'added', path: 'skills/x' }] },
]

describe('fileItemsForRun', () => {
  it('returns the items of one run and leaves out proposals', () => {
    expect(fileItemsForRun(syncs, 'run_01').map((i) => i.path)).toEqual([
      'memory/clients.md',
      'skills/reports',
    ])
    expect(fileItemsForRun(syncs, 'run_03')).toEqual([])
  })
})

describe('RunRows', () => {
  const html = renderToStaticMarkup(<RunRows tools={[]} files={fileItemsForRun(syncs, 'run_01')} />)

  it('shows one row per item with its action and path', () => {
    expect(html.match(/class="pv-tool pv-file"/g)).toHaveLength(2)
    expect(html).toContain('<strong>Saved</strong>')
    expect(html).toContain('memory/clients.md')
    expect(html).not.toContain('SOUL.md')
  })

  it('makes not_saved stand out with its reason and draft path', () => {
    const row = html.split('data-action="not_saved"')[1]
    expect(html).toContain('role="alert"')
    expect(row).toContain('Not saved')
    expect(row).toContain('Another skill already has this name.')
    expect(row).toContain('agents/ada/drafts/skills/reports')
    expect(html.split('data-action="not_saved"')[0]).not.toContain('role="alert"')
  })
})
