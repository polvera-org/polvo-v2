import { useEffect, useState } from 'react'
import { LinkIcon } from '@phosphor-icons/react'
import { getWikiLinks, type WikiLinksResponse } from '../../api'
import type { Doc, Open } from '../../shared/model'
import { WikiBacklinksBody } from './WikiBacklinksBody'

export function WikiBacklinksPanel({
  spaceId,
  docPath,
  open,
  docs,
  createFile,
}: {
  spaceId: string
  docPath: string
  open: Open
  docs?: Doc[]
  createFile?: (path: string, text?: string) => Promise<unknown>
}) {
  const [links, setLinks] = useState<WikiLinksResponse | null>(null)
  const [linksRefresh, setLinksRefresh] = useState(0)

  useEffect(() => {
    if (!docPath.startsWith('wiki/')) {
      setLinks(null)
      return
    }
    let active = true
    const rel = docPath.slice('wiki/'.length)
    void getWikiLinks(spaceId, rel)
      .then((res) => {
        if (active) setLinks(res)
      })
      .catch(() => {
        if (active) setLinks(null)
      })
    return () => {
      active = false
    }
  }, [spaceId, docPath, linksRefresh])

  if (!links) return null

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
        <p className="pv-live-muted">No links or backlinks for this note yet.</p>
      ) : (
        <WikiBacklinksBody
          links={links}
          docPath={docPath}
          docs={docs}
          createFile={createFile}
          open={open}
          onLinkCreated={() => setLinksRefresh((n) => n + 1)}
        />
      )}
    </details>
  )
}