import { LinkIcon } from '@phosphor-icons/react'
import type { WikiLinksResponse } from '../../api'
import type { Doc, Open } from '../../shared/model'
import { WikiBacklinksBody } from './WikiBacklinksBody'

export function WikiBacklinksPanel({
  links,
  docPath,
  open,
  docs,
  createFile,
}: {
  links: WikiLinksResponse
  docPath: string
  open: Open
  docs?: Doc[]
  createFile?: (path: string, text?: string) => Promise<unknown>
}) {
  const related = links.related ?? []
  const total = links.backlinks.length + links.outgoing.length + links.unresolved.length + related.length
  return (
    <details
      className="pv-wiki-links"
      data-testid="wiki-backlinks"
      open={links.backlinks.length > 0 || links.unresolved.length > 0 || related.length > 0}
    >
      <summary>
        <LinkIcon size={14} />
        <span>
          Connections ({links.backlinks.length} backlinks · {links.outgoing.length} outgoing
          {links.unresolved.length > 0 ? ` · ${links.unresolved.length} unresolved` : ''}
          {related.length > 0 ? ` · ${related.length} related` : ''})
        </span>
      </summary>
      {total === 0 ? (
        <p className="pv-muted">No links or backlinks for this note yet.</p>
      ) : (
        <WikiBacklinksBody links={links} docPath={docPath} docs={docs} createFile={createFile} open={open} />
      )}
    </details>
  )
}
