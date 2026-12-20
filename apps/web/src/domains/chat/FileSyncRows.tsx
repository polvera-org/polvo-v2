import { FileIcon, WarningIcon, WrenchIcon } from '@phosphor-icons/react'
import type { FileSyncItem, FileSyncRecord } from '../../api/fileSyncTypes'
import type { ToolRecord } from '../../api/types'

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

/** The tool rows and file result rows of one run: one compact row each. */
export function RunRows({ tools, files }: { tools: ToolRecord[]; files: FileSyncItem[] }) {
  if (!tools.length && !files.length) return null
  return (
    <div className="pv-tools">
      {tools.map((tool) => (
        <span className="pv-tool" key={tool.tool_call_id}>
          <WrenchIcon size={12} />
          <strong>{tool.name}</strong>
          <span>· {tool.summary}</span>
        </span>
      ))}
      {files.map((item, i) => {
        const notSaved = item.action === 'not_saved'
        return (
          <span
            className="pv-tool pv-file"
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
