import { FileIcon, WarningIcon } from '@phosphor-icons/react'
import type { FileSyncItem, FileSyncRecord } from '../../api/fileSyncTypes'

const LABELS: Record<string, string> = {
  added: 'Added',
  saved: 'Saved',
  deleted: 'Deleted',
  unassigned: 'Unassigned',
  not_saved: 'Not saved',
}

/** Items of one run to show. Proposals are left out: the proposal card shows them. */
export function fileItemsForRun(syncs: FileSyncRecord[], runId: string): FileSyncItem[] {
  return syncs
    .filter((s) => s.run_id === runId)
    .flatMap((s) => s.items)
    .filter((item) => item.action !== 'proposed')
}

/** What happened to the agent's own files in one run: one compact row each. */
export function FileRows({ files }: { files: FileSyncItem[] }) {
  if (!files.length) return null
  return (
    <div className="pv-files">
      {files.map((item, i) => {
        const notSaved = item.action === 'not_saved'
        return (
          <span
            className="pv-file"
            data-action={item.action}
            role={notSaved ? 'alert' : undefined}
            key={`${i}:${item.path}`}
          >
            {notSaved ? <WarningIcon size={12} /> : <FileIcon size={12} />}
            <strong>{LABELS[item.action] ?? item.action}</strong>
            <span>· {item.path}</span>
            {notSaved && (
              <span className="pv-file-detail">
                {item.reason}
                {item.draft && <> Your agent&apos;s version is in {item.draft}.</>}
              </span>
            )}
          </span>
        )
      })}
    </div>
  )
}
