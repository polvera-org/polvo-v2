import { ArrowSquareOutIcon } from '@phosphor-icons/react'
import type { WikiLinksResponse } from '../../api'
import type { Doc, Open } from '../../shared/model'
import { WikiUnresolvedLink } from './WikiUnresolvedLink'
import { Button } from '../../ui/Button'

export function WikiBacklinksBody({
  links,
  docPath,
  docs,
  createFile,
  open,
  onLinkCreated,
}: {
  links: WikiLinksResponse
  docPath: string
  docs?: Doc[]
  createFile?: (path: string, text?: string) => Promise<unknown>
  open: Open
  onLinkCreated: () => void
}) {
  const related = links.related ?? []
  const total = links.backlinks.length + links.outgoing.length + links.unresolved.length + related.length
  if (total === 0) {
    return <p className="pv-muted">No links or backlinks for this note yet.</p>
  }
  return (
    <div className="pv-wiki-links-body">
      {links.backlinks.length > 0 && (
        <div>
          <strong>Backlinks</strong>
          {links.backlinks.map((l) => (
            <Button
              key={`${l.source_path}-${l.raw_target}`}
              onClick={(e) => open({ kind: 'file', id: l.source_path }, e.shiftKey)}
            >
              <ArrowSquareOutIcon size={13} />
              <span>{l.source_path}</span>
            </Button>
          ))}
        </div>
      )}
      {links.outgoing.length > 0 && (
        <div>
          <strong>Outgoing</strong>
          {links.outgoing.map((l) =>
            l.resolved_path ? (
              <Button
                key={`${l.raw_target}-${l.resolved_path}`}
                onClick={(e) => open({ kind: 'file', id: l.resolved_path! }, e.shiftKey)}
              >
                <ArrowSquareOutIcon size={13} />
                <span>{l.display_text || l.resolved_path}</span>
              </Button>
            ) : null,
          )}
        </div>
      )}
      {related.length > 0 && (
        <div>
          <strong>Related</strong>
          {related.map((path) => (
            <Button
              key={path}
              onClick={(e) => open({ kind: 'file', id: path.startsWith('wiki/') ? path : `wiki/${path}` }, e.shiftKey)}
            >
              <ArrowSquareOutIcon size={13} />
              <span>{path}</span>
            </Button>
          ))}
        </div>
      )}
      {links.unresolved.length > 0 && (
        <div>
          <strong>Unresolved</strong>
          {links.unresolved.map((l) => (
            <WikiUnresolvedLink
              key={l.raw_target}
              link={l}
              docPath={docPath}
              docs={docs}
              createFile={createFile}
              open={open}
              onCreated={onLinkCreated}
            />
          ))}
        </div>
      )}
    </div>
  )
}