import { useContext, useEffect } from 'react'
import type { Doc } from '../../shared/model'
import { MarkdownDocument } from '../plans/PlanDocument'
import { BackendContext } from '../backend/BackendProvider'
import { WikiNotePanels } from '../wiki/WikiNotePanels'
import type { ContentProps } from '../../app/Content'
import { useFileViewState } from './useFileViewState'
import { FileViewHeaderTools } from './FileViewHeaderTools'
import { FileConflictBanner } from './FileConflictBanner'
import { Textarea } from '../../ui/Input'

export function FileView({
  doc,
  save,
  header,
  agents,
  docs,
  open,
  loadFile,
  reloadFile,
  createFile,
}: Omit<ContentProps, 'item' | 'paneKey' | 'previewPlan'> & { doc: Doc }) {
  const backend = useContext(BackendContext)
  const liveSpaceId = backend.status === 'authed' ? backend.space?.id ?? null : null
  const view = useFileViewState(doc, save)
  useEffect(() => {
    if (liveSpaceId && (doc.loaded === false || !doc.revision)) void loadFile(doc.path)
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
            void reloadFile(doc.path).then(() => view.acceptReload())
          }}
        />
      )}
      {view.saveError && (
        <div className="pv-error" role="alert">
          {view.saveError}
        </div>
      )}
      {liveSpaceId && doc.loaded === false ? (
        <div className="pv-content-empty">
          <strong>Loading file…</strong>
        </div>
      ) : view.editing ? (
        <div className="pv-content-editor">
          <Textarea
            bare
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
            <WikiNotePanels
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
