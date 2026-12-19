import { useContext, useEffect } from 'react'
import type { Agent, Doc, SaveFile } from '../../shared/model'
import { MarkdownDocument } from '../plans/PlanDocument'
import { LiveBackendContext } from './LiveChatPane'
import { WikiBacklinksPanel } from '../wiki/LiveWorkspacePanels'
import type { ContentProps } from './Content'
import { useFileViewState } from './useFileViewState'
import { FileViewHeaderTools } from './FileViewHeaderTools'
import { FileConflictBanner } from './FileConflictBanner'

export function FileViewForm({
  doc,
  save,
  header,
  agents,
  docs,
  open,
  loadFile,
  onReloadFile,
  createFile,
}: Pick<ContentProps, 'agents' | 'docs' | 'open' | 'save' | 'header' | 'createFile'> & {
  doc: Doc
  loadFile?: (path: string) => Promise<void>
  onReloadFile?: (path: string) => Promise<void>
}) {
  const backend = useContext(LiveBackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  const view = useFileViewState(doc, docs, save as SaveFile)
  useEffect(() => {
    if (liveSpaceId && (doc.loaded === false || !doc.revision)) void loadFile?.(doc.path)
  }, [doc.loaded, doc.path, doc.revision, liveSpaceId, loadFile])
  return (
    <section
      className="pv-content"
      aria-label={view.name}
      onKeyDown={(event) => {
        if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 's') {
          event.preventDefault()
          void view.saveFile()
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
          saveFile={() => void view.saveFile()}
        />,
      )}
      {view.conflictInfo && (
        <FileConflictBanner
          message={view.conflictInfo.message}
          currentText={view.conflictInfo.current_text}
          comparing={view.comparing}
          onCompare={() => view.setComparing(!view.comparing)}
          onReload={() => {
            void Promise.resolve(onReloadFile?.(doc.path)).then(() => view.acceptReload())
          }}
        />
      )}
      {view.saveError && (
        <div className="pv-live-error" role="alert">
          {view.saveError}
        </div>
      )}
      {liveSpaceId && doc.loaded === false ? (
        <div className="pv-content-empty">
          <strong>Loading file…</strong>
        </div>
      ) : view.editing ? (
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
            <WikiBacklinksPanel
              spaceId={liveSpaceId}
              docPath={doc.path}
              open={open}
              docs={docs}
              createFile={createFile}
            />
          )}
        </div>
      )}
    </section>
  )
}
