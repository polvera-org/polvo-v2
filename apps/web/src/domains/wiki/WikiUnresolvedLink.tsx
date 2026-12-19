import type { WikiLinkItem } from '../../api'
import type { Doc, Open } from '../../shared/model'
import {
  isCreatableUnresolvedStatus,
  wikiStarterMarkdown,
  wikiUiPathFromLinkTarget,
} from './wikiLinkCreatePath'

export function WikiUnresolvedLink({
  link,
  docPath,
  docs,
  createFile,
  open,
  onCreated,
}: {
  link: WikiLinkItem
  docPath: string
  docs?: Doc[]
  createFile?: (path: string, text?: string) => Promise<unknown>
  open: Open
  onCreated: () => void
}) {
  const uiPath = wikiUiPathFromLinkTarget(link.raw_target, docPath)
  const creatable = createFile && uiPath && isCreatableUnresolvedStatus(link.status)
  if (!creatable) {
    return (
      <span className="pv-wiki-unresolved">
        [[{link.raw_target}]] ({link.status})
      </span>
    )
  }
  return (
    <span className="pv-wiki-unresolved">
      <button
        type="button"
        onClick={(e) => {
          void (async () => {
            try {
              const exists = docs?.some((d) => d.path === uiPath)
              if (!exists) {
                await createFile(uiPath, wikiStarterMarkdown(uiPath, link.display_text))
              }
              open({ kind: 'file', id: uiPath }, e.shiftKey)
              onCreated()
            } catch {
              // Keep the unresolved marker if create fails.
            }
          })()
        }}
      >
        Create [[{link.raw_target}]]
      </button>
    </span>
  )
}