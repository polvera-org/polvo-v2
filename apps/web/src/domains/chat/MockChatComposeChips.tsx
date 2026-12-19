import { FileTextIcon, XIcon } from '@phosphor-icons/react'
import type { MockSession } from './mockChatDemo'

export function MockChatComposeChips({
  files,
  setSession,
}: {
  files: string[]
  setSession: React.Dispatch<React.SetStateAction<MockSession>>
}) {
  if (!files.length) return null
  return (
    <div className="pv-content-file-chips">
      {files.map((file) => (
        <span key={file}>
          <FileTextIcon size={14} />
          {file}
          <button
            type="button"
            aria-label={`Remove ${file}`}
            onClick={() =>
              setSession((current) => ({
                ...current,
                files: current.files.filter((name) => name !== file),
              }))
            }
          >
            <XIcon size={12} />
          </button>
        </span>
      ))}
    </div>
  )
}