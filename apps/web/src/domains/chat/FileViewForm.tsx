import { useContext } from 'react'
import type { Agent, Doc } from '../../shared/model'
import { MarkdownDocument } from '../plans/PlanDocument'
import { LiveBackendContext } from './LiveChatPane'
import { WikiBacklinksPanel } from '../wiki/LiveWorkspacePanels'
import type { ContentProps } from './Content'
import { useFileViewState } from './useFileViewState'
import { FileViewHeaderTools } from './FileViewHeaderTools'

export function FileViewForm({
  doc,
  save,
  header,
  agents,
  docs,
  open,
}: Pick<ContentProps, 'agents' | 'docs' | 'open' | 'save' | 'header'> & { doc: Doc }) {
  const backend = useContext(LiveBackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  const view = useFileViewState(doc, docs, save)
  return (
    <section
      className="pv-content"
      aria-label={view.name}
      onKeyDown={(event) => {
        if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
          event.preventDefault()
          view.saveFile()
        }
      }}
    >
      {header(
        <FileViewHeaderTools
          dirty={view.dirty}
          editing={view.editing}
          mode={view.mode}
          setMode={view.setMode}
          setEditing={view.setEditing}
          cancelEdit={view.cancelEdit}
          saveFile={view.saveFile}
        />,
      )}
      {view.editing ? (
        <div className="pv-content-editor">
          <textarea
            aria-label={`Edit ${view.name}`}
            spellCheck={false}
            value={view.text}
            onChange={(event) => view.onTextChange(event.target.value)}
          />
        </div>
      ) : (
        <div className="pv-content-scroll">
          <article className="pv-content-markdown">
            {!view.text.trim() ? (
              <p className="pv-content-md-empty">This file is empty. Choose Edit to start writing.</p>
            ) : view.mode === 'preview' && /\.(?:md|markdown|plan)$/i.test(doc.path) ? (
              <MarkdownDocument doc={doc} agents={agents} docs={docs} open={open} />
            ) : (
              <pre>
                <code>{view.text}</code>
              </pre>
            )}
          </article>
          {liveSpaceId && doc.path.startsWith('wiki/') && (
            <WikiBacklinksPanel spaceId={liveSpaceId} docPath={doc.path} open={open} />
          )}
        </div>
      )}
    </section>
  )
}