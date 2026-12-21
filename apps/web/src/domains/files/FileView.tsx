import { useCallback, useContext, useEffect, useMemo } from 'react'
import { getWikiLinks, useSpaceData } from '../../api'
import type { Doc } from '../../shared/model'
import { MarkdownDocument } from '../plans/PlanDocument'
import { BackendContext } from '../backend/BackendProvider'
import { WikiNotePanels } from '../wiki/WikiNotePanels'
import type { ContentProps } from '../../app/Content'
import { useFileViewState } from './useFileViewState'
import { FileViewTools } from './FileViewTools'
import { FileConflictBanner } from './FileConflictBanner'
import { Textarea } from '../../ui/Input'

const changes = ['files.changed']

export function FileView({
  doc,
  save,
  agents,
  docs,
  open,
  loadFile,
  createFile,
}: Omit<ContentProps, 'item' | 'paneKey' | 'previewPlan'> & { doc: Doc }) {
  const backend = useContext(BackendContext)
  const liveSpaceId = backend.status === 'authed' ? (backend.space?.id ?? null) : null
  const view = useFileViewState(doc, save)
  useEffect(() => {
    if (liveSpaceId && doc.loaded === false) void loadFile(doc.path)
  }, [doc.loaded, doc.path, liveSpaceId, loadFile])
  const isNote = doc.path.startsWith('wiki/')
  const loadLinks = useCallback(
    (spaceId: string) => getWikiLinks(spaceId, doc.path.slice('wiki/'.length)),
    [doc.path],
  )
  const [links] = useSpaceData(isNote ? liveSpaceId : null, changes, loadLinks)
  const noteLinks = useMemo(
    () => (isNote ? { path: doc.path, list: links && [...links.outgoing, ...links.unresolved] } : undefined),
    [isNote, doc.path, links],
  )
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
      <div className="pv-file-bar">
        <span title={doc.path}>{doc.path}</span>
        <FileViewTools
          dirty={view.dirty}
          canSave={view.dirty && !view.conflict}
          editing={view.editing}
          mode={view.mode}
          setMode={view.setMode}
          setEditing={view.setEditing}
          cancelEdit={view.discard}
          saveFile={() => void view.saveFile()}
        />
      </div>
      {view.conflict && (
        <FileConflictBanner
          deleted={!doc.revision}
          currentText={doc.text}
          comparing={view.comparing}
          onCompare={() => view.setComparing(!view.comparing)}
          onSaveMine={() => void view.saveMine()}
          onDiscard={view.discard}
        />
      )}
      {view.saveError && (
        <div className="pv-error" role="alert">
          {view.saveError}
        </div>
      )}
      {liveSpaceId && doc.loaded === false && !view.dirty ? (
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
              <MarkdownDocument doc={doc} agents={agents} docs={docs} open={open} links={noteLinks} />
            ) : (
              <pre>
                <code>{view.text}</code>
              </pre>
            )}
          </article>
          {liveSpaceId && isNote && (
            <WikiNotePanels
              spaceId={liveSpaceId}
              docPath={doc.path}
              links={links}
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
