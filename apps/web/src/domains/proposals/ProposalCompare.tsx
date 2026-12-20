import { useState } from 'react'
import { readSpaceFile, type ProposalFileRecord } from '../../api'
import { proposalFileApiRef } from './proposalPaths'
import { Button } from '../../ui/Button'

export function ProposalCompare({
  spaceId,
  agentId,
  files,
}: {
  spaceId: string
  agentId: string
  files: ProposalFileRecord[]
}) {
  const [open, setOpen] = useState(false)
  const [rows, setRows] = useState<{ path: string; current: string; proposed: string }[]>([])
  const [error, setError] = useState<string | null>(null)

  async function loadCompare() {
    if (open) {
      setOpen(false)
      return
    }
    try {
      const next = await Promise.all(files.map((file) => readCurrent(spaceId, agentId, file)))
      setRows(next)
      setError(null)
      setOpen(true)
    } catch (err) {
      setError(err instanceof Error ? err.message : 'Could not load the current file')
    }
  }

  return (
    <div>
      <Button className="pv-proposal-link" onClick={() => void loadCompare()}>
        {open ? 'Hide comparison' : 'Compare'}
      </Button>
      {error && <div className="pv-proposal-note">{error}</div>}
      {open &&
        rows.map((row) => (
          <div className="pv-proposal-compare" key={row.path}>
            <div>
              <strong>Current {row.path}</strong>
              <pre>
                <code>{row.current}</code>
              </pre>
            </div>
            <div>
              <strong>Proposed {row.path}</strong>
              <pre>
                <code>{row.proposed}</code>
              </pre>
            </div>
          </div>
        ))}
    </div>
  )
}

async function readCurrent(spaceId: string, agentId: string, file: ProposalFileRecord) {
  const ref = proposalFileApiRef(file.path, agentId)
  if (!ref) throw new Error(`Unsupported proposal path ${file.path}`)
  const current = await readSpaceFile(spaceId, ref.root, ref.path)
  return {
    path: file.path,
    current: current.is_binary ? '(binary file)' : (current.text ?? ''),
    proposed: file.proposed_text,
  }
}
