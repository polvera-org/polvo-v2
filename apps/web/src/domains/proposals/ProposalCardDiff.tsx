import type { ProposalFileRecord } from '../../api'

export function ProposalCardDiff({ files }: { files: ProposalFileRecord[] }) {
  if (!files.length) return null
  return (
    <div className="pv-proposal-files">
      {files.map((file) => (
        <div className="pv-proposal-file" key={file.path}>
          <details>
            <summary>{file.path}</summary>
            <pre>
              <code>{file.diff_text || file.proposed_text}</code>
            </pre>
          </details>
        </div>
      ))}
    </div>
  )
}
